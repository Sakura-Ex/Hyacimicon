//! 行动费用在付款时检查，效果按余额截断。先写入余额，再按本次结算快照通知。
//! 普通能量、专属余额和战技点共用 [ValueChange]，各自决定事件、追踪与回调时点。
mod change;
#[cfg(test)]
mod tests;
pub(super) use change::{ChangeReason, ValueChange};

use super::*;
use crate::variables::ValueKey;
use state::{BalanceStorage, UltimateBalance};
use ResourceOrigin::FixedEffect;

/// 动作自带收益已有动作回放，显式效果单独记录。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResourceOrigin {
    Action,
    FixedEffect,
    TaggedFixedEffect(u32),
    RegularEffect,
}

/// 一笔普通能量结算的快照。各次通知共享原始请求，监听器改变余额时仍使用本次实际值和溢出值。
#[derive(Clone, Copy)]
pub(super) struct EnergyChange {
    pub(super) requested: f64,
    pub(super) actual: f64,
    pub(super) overflow: f64,
    pub(super) tag: Option<u32>,
}

impl EnergyChange {
    /// 动作费用已在施放或预付时扣除。
    pub(super) fn payment(cost: f64) -> Self {
        Self {
            requested: -cost,
            actual: -cost,
            overflow: 0.,
            tag: None,
        }
    }

    /// 事件只保留监听器能读取的字段。预付动作沿用付款时确认的费用。
    fn from_change(change: ValueChange) -> Self {
        let tag = match change.reason {
            ChangeReason::Energy(ResourceOrigin::TaggedFixedEffect(tag))
            | ChangeReason::ConversionOnly(ResourceOrigin::TaggedFixedEffect(tag)) => Some(tag),
            _ => None,
        };
        Self {
            requested: change.requested,
            actual: change.actual,
            overflow: change.overflow,
            tag,
        }
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 时间回调可能改变行动条或排入终结技，返回调度边界重新选取。
    pub(super) fn notify_elapsed(&mut self, delta: f64) -> Result<bool, String> {
        if delta <= 0.0 || !self.listeners.observes(BattleEvent::TimeAdvanced) {
            return Ok(false);
        }
        self.dispatch_event(
            BattleEvent::TimeAdvanced,
            None,
            None,
            None,
            EventContext {
                change: EventResult::Elapsed(delta),
                ..Default::default()
            },
        )?;
        Ok(true)
    }

    /// 代付和预备输入免耗时，回合累计只记录实付点数。
    pub(super) fn record_spent(&mut self, actor: UnitId, spent: u32) {
        if spent == 0 || !self.is_participating_character(actor) {
            return;
        }
        if let Some(turn) = self.extra_turns.last_mut() {
            turn.roster_spent += spent;
        } else if self.turn.is_some() {
            self.natural_roster_spent += spent;
        }
    }

    /// 战技点的事件主体是操作方，余额所属队伍可以是对方。
    pub(super) fn notify_points(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        action: EffectOrigin<'_>,
        amount: f64,
        side: usize,
    ) -> Result<(), String> {
        if amount != 0. && self.listeners.observes(event) {
            let change = EventResult::Resource {
                amount,
                side,
                energy: None,
            };
            self.dispatch_unit_change(event, actor, actor, Some(action), change)?;
        }
        Ok(())
    }

    pub(super) fn notify_energy(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        energy: EnergyChange,
    ) -> Result<(), String> {
        if energy.requested == 0. && energy.tag.is_none() {
            return Ok(());
        }
        let event = if energy.actual > 0. {
            BattleEvent::EnergyGained
        } else {
            BattleEvent::EnergySpent
        };
        for (event, amount) in [
            (BattleEvent::EnergyChanged, energy.actual.abs()),
            (event, energy.actual.abs()),
            (BattleEvent::EnergyOverflow, energy.overflow),
        ] {
            if (amount != 0. || event == BattleEvent::EnergyChanged)
                && self.listeners.observes(event)
            {
                let change = EventResult::Resource {
                    amount,
                    side: self.side(recipient),
                    energy: Some(energy),
                };
                self.dispatch_unit_change(event, actor, recipient, Some(action), change)?;
            }
        }
        Ok(())
    }

    pub(super) fn energy_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        amount: f64,
        origin: ResourceOrigin,
    ) -> Result<(), String> {
        if target == Target::SelfUnit && self.away_during_form(actor) {
            return self.change_energy(actor, actor, action, amount, origin);
        }
        self.for_each_effect_target(actor, action, target, |state, i| {
            state.change_energy(actor, i, action, amount, origin)
        })
    }

    // 动作扣费和回能都可能跨过速度门槛。按实际余额变化结算，先于本次通知。
    pub(super) fn sync_energy_panel(&mut self, change: ValueChange) -> Result<(), String> {
        if change.before != change.after && !self.speed_targets.is_empty() {
            self.sync_speeds()?;
        }
        Ok(())
    }

    pub(super) fn change_energy(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        base: f64,
        origin: ResourceOrigin,
    ) -> Result<(), String> {
        let amount = match origin {
            FixedEffect | ResourceOrigin::TaggedFixedEffect(_) => base,
            ResourceOrigin::Action | ResourceOrigin::RegularEffect => {
                let rate = self.total(recipient, Attribute::EnergyRegenRate)?;
                if rate < 0.0 {
                    return Err("negative regeneration rate".into());
                }
                base * rate
            }
        };
        finite(amount, "energy change")?;
        let unit = &mut self.units[recipient];
        let change = if unit.spec.max_energy == 0. && unit.ultimate_resource.is_some() {
            ValueChange::conversion_only(unit.energy, amount, origin)
        } else {
            ValueChange::delta(
                unit.energy,
                amount,
                unit.spec.max_energy,
                ChangeReason::Energy(origin),
            )
        };
        let event = EnergyChange::from_change(change);
        if matches!(change.reason, ChangeReason::ConversionOnly(_)) {
            return self.notify_energy(actor, recipient, action, event);
        }
        unit.energy = change.after;
        self.sync_energy_panel(change)?;
        #[cfg(feature = "diagnostics")]
        if origin != ResourceOrigin::Action {
            trace!(
                self,
                "energy",
                actor,
                recipient,
                action.label(),
                change.actual
            );
        }
        self.notify_energy(actor, recipient, action, event)?;
        if change.requested > 0. {
            self.unit_event(
                None,
                super::performers::Energy {
                    amount: change.requested,
                    overflow: change.overflow,
                },
                Some(recipient),
            )?;
        }
        Ok(())
    }

    /// 补到当前形态的施放门槛。已达门槛时保留余额和已有奖励。
    pub(super) fn activate_ultimate(
        &mut self,
        fill: bool,
        actor: UnitId,
        recipient: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        let unit = &self.units[recipient];
        if let Some(balance) = unit.ultimate_resource {
            let maximum = balance.current_maximum(unit, || self.elation_promoted(recipient));
            let threshold = if fill {
                maximum
            } else {
                balance.threshold(unit)
            };
            let before = balance.amount(unit);
            if before < threshold {
                let change =
                    ValueChange::assign(before, threshold, Some(maximum), ChangeReason::Assign);
                self.write_ultimate_resource(actor, recipient, action, balance, change)?;
            }
            return Ok(());
        }
        let missing = unit.spec.max_energy - unit.energy;
        let actions = &unit.spec.actions;
        if missing > 0. && actions.iter().any(|a| a.kind == ActionKind::Ultimate) {
            self.change_energy(actor, recipient, action, missing, FixedEffect)?;
        }
        Ok(())
    }

    /// 三种存储使用相同的余额和上限。槽位及计数器按已算出的结果派发事件或奖励。
    fn write_ultimate_resource(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        _action: EffectOrigin<'_>,
        mut balance: UltimateBalance<'a>,
        change: ValueChange,
    ) -> Result<(), String> {
        match balance.storage {
            BalanceStorage::Field(field) => self.commit_field(actor, recipient, field, change),
            BalanceStorage::Direct(_) => {
                balance.storage = BalanceStorage::Direct(change.after);
                self.units[recipient].ultimate_resource = Some(balance);
                trace!(
                    self,
                    "ultimate_resource",
                    actor,
                    recipient,
                    _action.label(),
                    change.actual
                );
                Ok(())
            }
        }
    }

    /// 专属资源按表达式给定的点数直接增减，不参与普通回能倍率和能量事件。
    pub(super) fn change_ultimate_resource(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        amount: f64,
    ) -> Result<(), String> {
        for recipient in self.targets(actor, action, target)? {
            let unit = &self.units[recipient];
            if !unit.alive() {
                continue;
            }
            let Some(balance) = unit.ultimate_resource else {
                return Err(format!(
                    "missing ultimate resource for {:?}",
                    unit.spec.rule_id
                ));
            };
            let maximum = balance.current_maximum(unit, || self.elation_promoted(recipient));
            let change = ValueChange::delta(
                balance.amount(unit),
                amount,
                maximum,
                ChangeReason::Ultimate,
            );
            self.write_ultimate_resource(actor, recipient, action, balance, change)?;
        }
        Ok(())
    }

    /// 读取已登记的战技点储备。储备和共享余额都以整数点计量。
    fn reserved_points(&self, actor: UnitId, key: &ValueKey) -> Result<u8, String> {
        let value = self.units[actor]
            .dynamic_values
            .get(key)
            .copied()
            .ok_or_else(|| format!("missing skill point reserve {key:?}"))?;
        if !(0.0..=f64::from(u8::MAX)).contains(&value) || value.fract() != 0.0 {
            return Err(format!("invalid skill point reserve {key:?}: {value}"));
        }
        Ok(value as u8)
    }

    /// 储备存入和补回用同一次试算确定缺口，回调可以改变后续余额。
    fn point_recovery(&self, side: usize, amount: u8) -> Result<ValueChange<u8>, String> {
        ValueChange::points(
            self.sp[side],
            f64::from(amount),
            self.sp_max(side),
            ChangeReason::Recovery,
        )
    }

    /// 先派发本次恢复，再按原溢出量写入回调结束时的储备。
    pub(super) fn recover_skill_points(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        amount: u8,
        reserve: &ValueKey,
        cap: u8,
    ) -> Result<(), String> {
        let side = self.side(actor);
        let change = self.point_recovery(side, amount)?;
        self.commit_points(actor, action, side, change)?;
        if change.overflow > 0. {
            let saved = self.reserved_points(actor, reserve)?;
            let stored = ValueChange::points(saved, change.overflow, cap, ChangeReason::Reserve)?;
            self.write_dynamic_value(actor, actor, reserve, f64::from(stored.after))?;
        }
        Ok(())
    }

    /// 逐点派发恢复事件。每次先扣除储备，再让监听者读取最新余额。
    pub(super) fn refill_skill_points(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        reserve: &ValueKey,
    ) -> Result<(), String> {
        let side = self.side(actor);
        // 先按原储备试算次数。回调消费战技点时，本轮仍只补最初的缺口。
        let refill = self.point_recovery(side, self.reserved_points(actor, reserve)?)?;
        for _ in refill.before..refill.after {
            let saved = self.reserved_points(actor, reserve)?;
            if saved == 0 || self.sp[side] >= self.sp_max(side) {
                break;
            }
            self.write_dynamic_value(actor, actor, reserve, f64::from(saved - 1))?;
            self.change_points(actor, action, 1., TargetSide::Friendly, FixedEffect)?;
        }
        Ok(())
    }

    /// 跨阵营效果将余额侧与事件主体分开。扣除对手余额不属于角色付款。
    pub(super) fn change_points(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        points: f64,
        team: TargetSide,
        origin: ResourceOrigin,
    ) -> Result<(), String> {
        let side = match team {
            TargetSide::Friendly => self.side(actor),
            TargetSide::Opposing => self.side(actor) ^ 1,
        };
        let change = ValueChange::points(
            self.sp[side],
            points,
            self.sp_max(side),
            ChangeReason::SkillPoints(origin),
        )?;
        self.commit_points(actor, action, side, change)
    }

    /// 先通知实得或实付，再按含溢出的请求量通知恢复。
    fn commit_points(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        side: usize,
        change: ValueChange<u8>,
    ) -> Result<(), String> {
        if change.requested == 0. {
            return Ok(());
        }
        self.sp[side] = change.after;
        #[cfg(feature = "diagnostics")]
        if change.reason != ChangeReason::SkillPoints(ResourceOrigin::Action) {
            trace!(
                self,
                "skill_points",
                actor,
                actor,
                action.label(),
                change.actual
            );
        }
        let event = if change.actual > 0. {
            BattleEvent::SkillPointsGained
        } else {
            BattleEvent::SkillPointsSpent
        };
        if change.actual < 0. && side == self.side(actor) {
            self.record_spent(actor, u32::from(change.before - change.after));
        }
        self.notify_points(event, actor, action, change.actual.abs(), side)?;
        if change.requested > 0. {
            self.notify_points(
                BattleEvent::SkillPointsRestored,
                actor,
                action,
                change.requested,
                side,
            )?;
        }
        Ok(())
    }
}
