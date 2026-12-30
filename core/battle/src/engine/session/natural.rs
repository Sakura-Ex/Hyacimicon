//! 自然回合的开始、选招与收尾。独立行动由各自的机制处理排期。
use super::*;

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 行动轴已由时间线选定。开始阶段只结算一次，插入动作结束后从选招处继续。
    pub(super) fn start_axis(
        &mut self,
        deployment: axis::Deployment,
        automatic: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let axis = deployment.slot();
        if matches!(self.state.axes[axis].kind(), AxisKind::Independent(_)) {
            return self.start_action(ResumeAction::Independent(axis), automatic);
        }
        let turn = self.state.begin_natural_turn(deployment)?;
        let actor = turn.actor();
        let summon = turn.summon();
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "normal_turn_start",
            axis,
            Some(self.state.axes[axis].remaining()),
        );
        if summon.is_none() {
            self.state.tick_shields(actor)?;
            self.state.opening_turn = Some(actor);
        }
        self.state.dispatch_turn(BattleEvent::TurnStart, turn)?;
        let end = BattleEvent::NormalTurnStartEnd;
        let mut frozen = false;
        if summon.is_none() {
            self.state.control_turn_start(actor)?;
            if self.state.listeners.observes(end) {
                self.state.tick_healing(actor)?;
                self.state
                    .resolve_dots(actor, combat::DotTrigger::TurnStart)?;
                frozen = self.state.tick_breaks(actor)?;
            }
        }
        self.state.opening_turn = None;
        if self.state.listeners.observes(end) {
            self.state.dispatch_turn(end, turn)?;
        }

        if !self.settle_turn_start(actor, cancel)?
            || !turn.current(&self.state)
            || frozen
            || !self.state.can_act(actor)
        {
            return Ok(());
        }
        if let Some(cast) = turn.summon_cast() {
            return self.start_action(ResumeAction::Summon(cast), automatic);
        }
        self.state.recover_toughness(actor)?;
        self.state.normal_tier = 0;
        self.state.timeline.select_natural_action();
        self.phase = Phase::AfterInsert(InsertWindow::Open);
        Ok(())
    }

    /// 插入动作可能改变存活单位、资源和队列。恢复选招时保留已完成的开始阶段。
    pub(super) fn resume_natural_selection(&mut self) -> bool {
        let Some(turn) = self
            .state
            .timeline
            .natural_turn()
            .filter(|turn| turn.selecting())
        else {
            return false;
        };
        if turn.current(&self.state) && self.state.can_act(turn.actor()) {
            return true;
        }
        self.state.timeline.resolve_natural_turn();
        false
    }

    /// 分派普通回合结束事件并重置距离、应用下次提前。
    pub(super) fn end_normal_turn(&mut self) -> Result<(), String> {
        let _turn = self.state.finish_natural_turn()?;
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "normal_turn_end",
            _turn.axis(),
            _turn
                .current(&self.state)
                .then(|| self.state.axes[_turn.axis()].remaining()),
        );
        Ok(())
    }
}
