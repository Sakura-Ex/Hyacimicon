//! 自然回合的开始、选招与收尾。独立行动由各自的机制处理排期。
use super::*;

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 行动轴已由时间线选定。开始阶段只结算一次，插入动作结束后从选招处继续。
    pub(super) fn start_axis(
        &mut self,
        axis: usize,
        automatic: bool,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let (actor, summon) = match self.state.axes[axis].kind {
            AxisKind::Normal(unit) => (unit, None),
            AxisKind::Summon { owner, summon } => (owner, Some(summon)),
            AxisKind::Independent(_) => {
                return self.start_action(ResumeAction::Independent(axis), automatic);
            }
            AxisKind::Timer { .. } | AxisKind::Countdown => {
                unreachable!("time boundary cannot take a turn")
            }
        };
        self.state.ready_group.retain(|&i| i != axis);
        self.state.turn = Some(NaturalTurn::Resolving(axis));
        self.state.natural_roster_spent = 0;
        self.state.natural_preparations.clear();
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "normal_turn_start",
            axis,
            Some(self.state.axes[axis].remaining),
        );
        if summon.is_none() {
            self.state.tick_shields(actor)?;
            self.state.opening_turn = Some(actor);
        }
        self.state.dispatch_turn(BattleEvent::TurnStart, axis)?;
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
            self.state.dispatch_turn(end, axis)?;
        }

        if !self.settle_turn_start(actor, cancel)? || frozen || !self.state.can_act(actor) {
            return Ok(());
        }
        if let Some(i) = summon {
            return self.start_action(ResumeAction::Summon(i), automatic);
        }
        self.state.recover_toughness(actor)?;
        self.state.normal_tier = 0;
        self.state.turn = Some(NaturalTurn::Selecting(axis));
        self.phase = Phase::AfterInsert(InsertWindow::Open);
        Ok(())
    }

    /// 插入动作可能改变存活单位、资源和队列。恢复选招时保留已完成的开始阶段。
    pub(super) fn resume_natural_selection(&mut self) -> bool {
        let Some(NaturalTurn::Selecting(axis)) = self.state.turn else {
            return false;
        };
        if self.state.can_act(self.state.axes[axis].unit()) {
            return true;
        }
        self.state.turn = Some(NaturalTurn::Resolving(axis));
        false
    }

    /// 分派普通回合结束事件并重置距离、应用下次提前。
    pub(super) fn end_normal_turn(&mut self, axis: usize) -> Result<(), String> {
        self.state.dispatch_turn(BattleEvent::TurnEnd, axis)?;
        let unit = &self.state.axes[axis];
        // 已经开始的召唤物回合照常收尾，主人暂离时保留下次行动距离。
        if unit.summon().is_none()
            || unit.active(&self.state.units)
            || (!unit.dormant && self.state.units[unit.unit()].absent)
        {
            let distance = (DISTANCE - unit.next_shift).max(0.0);
            self.state
                .check_enemy_spawn_axis(unit.unit(), distance, unit.speed)?;
            self.state.axes[axis].remaining = distance;
        }
        self.state.axes[axis].next_shift = 0.0;
        self.state.turn = None;
        #[cfg(feature = "diagnostics")]
        self.record_axis(
            "normal_turn_end",
            axis,
            Some(self.state.axes[axis].remaining),
        );
        Ok(())
    }
}
