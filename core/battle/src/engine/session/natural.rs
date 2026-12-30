//! 自然回合的开始、选招与收尾。独立行动由各自的机制处理排期。
use super::*;

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 行动轴已由时间线选定。开始阶段只结算一次，插入动作结束后从选招处继续。
    pub(super) fn start_axis(
        &mut self,
        due: axis::DueAxis,
        automatic: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let turn = match self.state.begin_axis_turn(due)? {
            Some(timeline::AxisStart::Natural(turn)) => turn,
            Some(timeline::AxisStart::Independent(turn)) => {
                return self.start_action(ResumeAction::Independent(turn), automatic);
            }
            None => return Ok(()),
        };
        let actor = turn.actor();
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "normal_turn_start",
            turn.axis(),
            Some(self.state.axes[turn.axis()].remaining()),
        );
        let frozen = self.state.open_natural_effects(turn)?;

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
        self.state.turns.select_natural_action();
        self.phase = Phase::AfterInsert(InsertWindow::Open);
        Ok(())
    }

    /// 插入动作可能改变存活单位、资源和队列。恢复选招时保留已完成的开始阶段。
    pub(super) fn resume_natural_selection(&mut self) -> bool {
        let Some(turn) = self
            .state
            .turns
            .natural_turn()
            .filter(|turn| turn.selecting())
        else {
            return false;
        };
        if turn.current(&self.state) && self.state.can_act(turn.actor()) {
            return true;
        }
        self.state.turns.resolve_natural_turn();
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
