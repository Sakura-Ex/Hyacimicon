//! 自然回合的开始、选招与收尾。独立行动只重置自己的行动轴。
use super::*;

impl<F: DamageFormula> SessionCore<'_, F> {
    /// 行动轴已由时间线选定。开始阶段只结算一次，插入动作结束后从选招处继续。
    pub(super) fn start_axis(
        &mut self,
        axis: usize,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(), String> {
        let (actor, summon) = match self.state.axes[axis].kind {
            AxisKind::Normal(unit) => (unit.0, None),
            AxisKind::Summon { owner, summon } => (owner.0, Some(summon)),
            AxisKind::Independent(id) => {
                self.state.act_independent(id, axis)?;
                self.state.axes[axis].remaining = DISTANCE;
                return Ok(());
            }
            AxisKind::Countdown => unreachable!("countdown returns Next::Boundary"),
        };
        self.state.turn = Some(NaturalTurn::Resolving(axis));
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

        self.state.settle_enemy_phases()?;

        // 开始阶段的亡语先于全灭检查。回合主人阵亡时，补位和收尾留给公共边界。
        let had_rattles = !self.state.death_rattles.is_empty();
        if had_rattles && self.drain_death_rattles(cancel)? {
            return Ok(());
        }
        // 回合开始的持续伤害可能清空血条，新阶段可能清除控制。选招前重新检查。
        self.state.refresh_control()?;
        if self.settle_elimination() != FieldStatus::Active {
            return Ok(());
        }
        if had_rattles && self.state.units[actor].alive() {
            if self.stop_before_action(cancel) {
                return Ok(());
            }
            self.state.refill_queue()?;
        }
        if frozen || !self.state.can_act(actor) {
            return Ok(());
        }
        if let Some(i) = summon {
            return self.state.act_summon(i);
        }
        self.state.recover_toughness(actor)?;
        self.state.normal_tier = 0;
        self.state.turn = Some(NaturalTurn::Selecting(axis));
        self.phase = Phase::AfterInsert;
        Ok(())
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
