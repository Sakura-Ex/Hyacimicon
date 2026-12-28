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
                if self.pause_before_action(ResumeAction::Independent(axis), automatic)? {
                    return Ok(());
                }
                return self.resume_action(ResumeAction::Independent(axis));
            }
            AxisKind::Timer { .. } | AxisKind::Countdown => {
                unreachable!("time boundary cannot take a turn")
            }
        };
        self.state.ready_group.retain(|&i| i != axis);
        self.state.turn = Some(NaturalTurn::Resolving(axis));
        self.state.natural_roster_spent = 0;
        self.state.natural_preparations.clear();
        trace!(
            self.state,
            "normal_turn_start",
            TraceAxis(axis),
            None,
            None,
            Some(self.state.axes[axis].remaining),
            None,
        );
        if summon.is_none() {
            self.state.tick_shields(actor)?;
            self.state.opening_turn = Some(actor);
        }
        self.state.dispatch_turn(BattleEvent::TurnStart, axis)?;
        if summon.is_none() {
            self.state.control_turn_start(actor)?;
        }
        let frozen = if summon.is_none() && self.state.has_normal_turn_start_end {
            self.state.tick_healing(actor)?;
            self.state.resolve_dots(actor, None)?;
            self.state.tick_breaks(actor)?
        } else {
            false
        };
        self.state.opening_turn = None;
        if self.state.has_normal_turn_start_end {
            self.state
                .dispatch_turn(BattleEvent::NormalTurnStartEnd, axis)?;
        }

        if !self.settle_turn_start(actor, cancel)? {
            return Ok(());
        }
        if frozen || !self.state.can_act(actor) {
            return Ok(());
        }
        if let Some(i) = summon {
            if self.pause_before_action(ResumeAction::Summon(i), automatic)? {
                return Ok(());
            }
            return self.state.act_summon(i);
        }
        self.state.recover_toughness(actor)?;
        self.state.normal_tier = 0;
        self.state.turn = Some(NaturalTurn::Selecting(axis));
        self.phase = Phase::AfterInsert(InsertWindow::Open);
        Ok(())
    }

    /// 分派普通回合结束事件并重置距离、应用下次提前。
    pub(super) fn end_normal_turn(&mut self, axis: usize) -> Result<(), String> {
        self.state.dispatch_turn(BattleEvent::TurnEnd, axis)?;
        let unit = &self.state.axes[axis];
        // 已经开始的召唤物回合照常收尾，主人暂离时保留下次行动距离。
        if unit.summon().is_none()
            || unit.active(&self.state.units)
            || (!unit.dormant && self.state.units[unit.unit().index()].absent)
        {
            let distance = (DISTANCE - unit.next_shift).max(0.0);
            self.state
                .check_enemy_spawn_axis(unit.unit(), distance, unit.speed)?;
            self.state.axes[axis].remaining = distance;
        }
        self.state.axes[axis].next_shift = 0.0;
        self.state.turn = None;
        trace!(
            self.state,
            "normal_turn_end",
            TraceAxis(axis),
            None,
            None,
            Some(self.state.axes[axis].remaining),
            None,
        );
        Ok(())
    }
}
