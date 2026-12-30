//! 部署的存续、自然回合的阶段和同刻行动权由时间线一起维护。
use super::axis::{AxisRef, DueAxis};
use super::IndependentTurn;
use super::TurnStack;
use crate::engine::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Opening,
    Selecting,
    Resolving,
}

pub(in crate::engine) enum AxisStart {
    Natural(NaturalTurn),
    Independent(IndependentTurn),
}

/// 回合事件保留开始时的主体，写回时校验本次部署及其排期。
#[derive(Clone, Copy)]
pub(in crate::engine) struct NaturalTurn {
    schedule: AxisRef,
    actor: UnitId,
    summon: Option<SummonId>,
    phase: Phase,
}

impl NaturalTurn {
    pub(in crate::engine) fn axis(self) -> usize {
        self.schedule.slot()
    }
    pub(super) fn schedule(self) -> AxisRef {
        self.schedule
    }

    pub(in crate::engine) fn actor(self) -> UnitId {
        self.actor
    }
    pub(in crate::engine) fn summon(self) -> Option<SummonId> {
        self.summon
    }
    pub(in crate::engine) fn selecting(self) -> bool {
        self.phase == Phase::Selecting
    }
    pub(in crate::engine) fn resolving(self) -> bool {
        self.phase == Phase::Resolving
    }
    pub(in crate::engine) fn current<F>(self, state: &State<'_, F>) -> bool {
        self.schedule.is_current(state)
    }
}

impl TurnStack<'_> {
    pub(in crate::engine) fn opening_actor(&self) -> Option<UnitId> {
        self.natural
            .filter(|turn| turn.phase == Phase::Opening)
            .map(NaturalTurn::actor)
    }

    pub(in crate::engine) fn natural_turn(&self) -> Option<NaturalTurn> {
        self.natural
    }

    /// 变身、受控选招和恢复选招都只改变原回合的阶段。
    pub(in crate::engine) fn resolve_natural_turn(&mut self) {
        if let Some(turn) = &mut self.natural {
            turn.phase = Phase::Resolving;
        }
    }

    pub(in crate::engine) fn select_natural_action(&mut self) {
        if let Some(turn) = &mut self.natural {
            turn.phase = Phase::Selecting;
        }
    }
}

impl Timeline {
    pub(in crate::engine) fn remove_departed_axes(&mut self, field: &[usize]) {
        self.ready.retain(|entry| field.contains(&entry.slot()));
    }

    pub(super) fn forget_ready(&mut self, index: usize) {
        self.ready.retain(|entry| entry.slot() != index);
    }

    pub(super) fn prepend_ready(&mut self, entries: impl Iterator<Item = AxisRef> + Clone) {
        self.ready
            .retain(|old| !entries.clone().any(|entry| old.slot() == entry.slot()));
        self.ready.splice(..0, entries);
    }
}

impl<F> State<'_, F> {
    pub(super) fn holds_turn(&self, schedule: AxisRef) -> bool {
        self.turns
            .natural
            .is_some_and(|turn| turn.schedule == schedule && turn.current(self))
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn is_turn_axis(&self, index: usize) -> bool {
        self.holds_turn(self.axis_ref(index))
    }

    /// 只在取得行动权时消费原排期。独立事件保留排期直到分段施放完毕或主动改期。
    pub(in crate::engine) fn begin_axis_turn(
        &mut self,
        due: DueAxis,
    ) -> Result<Option<AxisStart>, String> {
        let Some(index) = due.resolve(self) else {
            return Ok(None);
        };
        let axis = &self.axes[index];
        if let AxisKind::Independent(id) = axis.kind {
            return Ok(Some(AxisStart::Independent(IndependentTurn::new(due, id))));
        }
        if self.turns.natural.is_some() {
            return Err("natural turn already started".into());
        }
        let actor = axis.combatant().ok_or("expected combatant axis")?;
        let summon = axis.summon();
        self.axes[index].invalidate_ready_position()?;
        self.timeline.forget_ready(index);
        let turn = NaturalTurn {
            schedule: self.axis_ref(index),
            actor,
            summon,
            phase: Phase::Resolving,
        };
        self.turns.start_natural(turn);
        Ok(Some(AxisStart::Natural(turn)))
    }

    /// 回合开场只执行一次。报告员从扣盾后到周期结算完成前识别开场阶段。
    pub(in crate::engine) fn open_natural_effects(
        &mut self,
        turn: NaturalTurn,
    ) -> Result<bool, String> {
        let actor = turn.actor();
        if turn.summon().is_none() {
            self.tick_shields(actor)?;
            self.turns
                .natural
                .as_mut()
                .ok_or("missing natural turn")?
                .phase = Phase::Opening;
        }
        self.dispatch_turn(BattleEvent::TurnStart, turn)?;
        let end = BattleEvent::NormalTurnStartEnd;
        let mut frozen = false;
        if turn.summon().is_none() {
            self.control_turn_start(actor)?;
            if self.listeners.observes(end) {
                self.tick_healing(actor)?;
                self.resolve_dots(actor, combat::DotTrigger::TurnStart)?;
                frozen = self.tick_breaks(actor)?;
            }
        }
        self.turns.resolve_natural_turn();
        if self.listeners.observes(end) {
            self.dispatch_turn(end, turn)?;
        }
        Ok(frozen)
    }

    /// TurnEnd 中可以撤下并重召。先派发原回合，再决定是否消费它的下回合位移。
    pub(in crate::engine) fn finish_natural_turn(&mut self) -> Result<NaturalTurn, String> {
        let turn = self.turns.natural.ok_or("missing natural turn")?;
        self.dispatch_turn(BattleEvent::TurnEnd, turn)?;
        if turn.current(self) {
            let index = turn.axis();
            let axis = &self.axes[index];
            // 召唤物的主人暂离时仍为它准备下次距离。永久退场保留最后一帧。
            if turn.summon.is_none() || axis.active(&self.units) || self.units[axis.unit()].absent {
                let distance = (DISTANCE - axis.next_shift).max(0.);
                self.check_enemy_spawn_axis(axis.unit(), distance, axis.speed)?;
                self.axes[index].remaining = distance;
            }
            self.axes[index].next_shift = 0.;
        }
        self.turns.natural = None;
        Ok(turn)
    }

    /// 变身移交可控召唤物时保留原部署及其排期。
    pub(in crate::engine) fn transfer_controlled_summons(&mut self, from: UnitId, to: UnitId) {
        for summon in self.summons.iter().filter(|s| s.controlled) {
            if let AxisKind::Summon { owner, summon: id } = &mut self.axes[summon.axis].kind {
                if *owner == from {
                    *owner = to;
                    self.pending.transfer_summon(*id, to);
                }
            }
        }
    }

    /// 永久退场后保留最后一帧的距离供快照读取。
    pub(in crate::engine) fn dismiss_summons(&mut self, owner: UnitId) {
        for i in 0..self.summons.len() {
            let axis = self.summons[i].axis;
            if self.axes[axis].unit() == owner && !self.axes[axis].dormant {
                self.retire_summon(i, owner);
            }
        }
        self.pending.remove_summons(owner);
    }

    /// 无效的重复开关保持部署和排期，真正重新出场才创建新身份。
    pub(super) fn set_summon_active(
        &mut self,
        index: usize,
        owner: UnitId,
        active: bool,
    ) -> Result<(), String> {
        let axis = self.summons[index].axis;
        if self.axes[axis].dormant != active {
            return Ok(());
        }
        self.axes[axis].remaining = DISTANCE;
        self.axes[axis].next_shift = 0.;
        if active {
            self.axes[axis].redeploy()?;
            trace!(self, "summon_spawn", TraceAxis(axis), owner);
        } else {
            self.dismiss_summon(index, owner);
        }
        Ok(())
    }

    /// 休眠模板只清除本次召唤获得的加速和同刻排期。自然退场保留行动条的结算进度。
    pub(super) fn dismiss_summon(&mut self, index: usize, _owner: UnitId) {
        let summon = &mut self.summons[index];
        summon.speed_links.clear();
        self.axes[summon.axis].speed = summon.base_speed;
        self.retire_summon(index, _owner);
    }

    fn retire_summon(&mut self, index: usize, _owner: UnitId) {
        let axis = self.summons[index].axis;
        self.pending
            .cancel_deployment(self.axes[axis].deployment(axis));
        self.axes[axis].dormant = true;
        self.timeline.forget_ready(axis);
        trace!(self, "summon_despawn", TraceAxis(axis), _owner);
    }

    pub(super) fn delay_ready_axis(&mut self, index: usize) -> Result<(), String> {
        if self.axes[index].remaining == 0. {
            self.axes[index].invalidate_ready_position()?;
        }
        self.timeline.forget_ready(index);
        Ok(())
    }
}
