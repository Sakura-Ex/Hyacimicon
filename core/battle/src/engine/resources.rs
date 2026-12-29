//! 行动费用在付款时检查，效果按余额截断。回能溢出单独通知。
use super::*;
use crate::variables::ValueKey;
use state::{BalanceStorage, UltimateBalance};
use ResourceOrigin::FixedEffect;

/// 动作自带收益已有动作回放，显式效果单独记录。
#[derive(Clone, Copy, PartialEq, Eq)]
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

    fn apply(energy: &mut f64, maximum: f64, requested: f64, tag: Option<u32>) -> Self {
        let before = *energy;
        let overflow = (requested - (maximum - before)).max(0.);
        *energy = (before + requested).clamp(0., maximum);
        Self {
            requested,
            actual: *energy - before,
            overflow,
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

    pub(super) fn change_energy(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        base: f64,
        origin: ResourceOrigin,
    ) -> Result<(), String> {
        let (amount, tag) = match origin {
            FixedEffect => (base, None),
            ResourceOrigin::TaggedFixedEffect(tag) => (base, Some(tag)),
            ResourceOrigin::Action | ResourceOrigin::RegularEffect => {
                let rate = self.total(recipient, Attribute::EnergyRegenRate)?;
                if rate < 0.0 {
                    return Err("negative regeneration rate".into());
                }
                (base * rate, None)
            }
        };
        finite(amount, "energy change")?;
        let unit = &mut self.units[recipient];
        if unit.spec.max_energy == 0. && unit.ultimate_resource.is_some() {
            // 专属资源由监听器按自身规则转换，普通能量没有入账或溢出。
            let change = EnergyChange {
                requested: amount,
                actual: 0.,
                overflow: 0.,
                tag,
            };
            return self.notify_energy(actor, recipient, action, change);
        }
        let change = EnergyChange::apply(&mut unit.energy, unit.spec.max_energy, amount, tag);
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
        self.notify_energy(actor, recipient, action, change)?;
        if amount > 0. {
            self.unit_event(
                None,
                super::performers::Energy {
                    amount,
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
            let threshold = if fill {
                balance.current_maximum(unit, || self.elation_promoted(recipient))
            } else {
                balance.threshold(unit)
            };
            if balance.amount(unit) < threshold {
                self.write_ultimate_resource(actor, recipient, action, balance, threshold)?;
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

    /// 激活和增减共用写入入口。动态余额沿用变量事件，嵌套效果可立即读取新值。
    fn write_ultimate_resource(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        _action: EffectOrigin<'_>,
        mut balance: UltimateBalance<'a>,
        value: f64,
    ) -> Result<(), String> {
        let unit = &self.units[recipient];
        let _before = match balance.storage {
            BalanceStorage::Bound(id) => return self.write_resource(actor, recipient, id, value),
            BalanceStorage::Dynamic(slot) => {
                return self.write_slot(actor, recipient, slot, value);
            }
            BalanceStorage::Direct(amount) => amount,
        };
        let next = balance.clamp(unit, value, || self.elation_promoted(recipient));
        balance.storage = BalanceStorage::Direct(next);
        self.units[recipient].ultimate_resource = Some(balance);
        trace!(
            self,
            "ultimate_resource",
            actor,
            recipient,
            _action.label(),
            next - _before
        );
        Ok(())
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
            let next = balance.amount(unit) + amount;
            self.write_ultimate_resource(actor, recipient, action, balance, next)?;
        }
        Ok(())
    }

    /// 按本场最终上限计算缺口，拒绝余额超限的场景输入。
    fn skill_point_gap(&self, side: usize) -> Result<u8, String> {
        self.sp_max(side)
            .checked_sub(self.sp[side])
            .ok_or_else(|| "skill points exceed maximum".into())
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

    /// 用恢复前的缺口计算溢出，避免获得战技点的回调改变本次记录量。
    pub(super) fn recover_skill_points(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        amount: u8,
        reserve: &ValueKey,
        cap: u8,
    ) -> Result<(), String> {
        let side = self.side(actor);
        let overflow = amount.saturating_sub(self.skill_point_gap(side)?);
        self.change_points(
            actor,
            action,
            f64::from(amount),
            TargetSide::Friendly,
            FixedEffect,
        )?;
        if overflow > 0 {
            let saved = self.reserved_points(actor, reserve)?;
            let total = saved.saturating_add(overflow).min(cap);
            self.write_dynamic_value(actor, actor, reserve, f64::from(total))?;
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
        let count = self
            .reserved_points(actor, reserve)?
            .min(self.skill_point_gap(side)?);
        for _ in 0..count {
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
        _origin: ResourceOrigin,
    ) -> Result<(), String> {
        if points == 0.0 {
            return Ok(());
        }
        if !points.is_finite() || points.fract() != 0.0 {
            return Err("skill point change must be an integer".into());
        }
        let side = match team {
            TargetSide::Friendly => self.side(actor),
            TargetSide::Opposing => self.side(actor) ^ 1,
        };
        let before = self.sp[side];
        self.sp[side] = (f64::from(before) + points).clamp(0.0, f64::from(self.sp_max(side))) as u8;
        let actual = f64::from(self.sp[side]) - f64::from(before);
        #[cfg(feature = "diagnostics")]
        if _origin != ResourceOrigin::Action {
            trace!(self, "skill_points", actor, actor, action.label(), actual);
        }
        let event = if actual > 0.0 {
            BattleEvent::SkillPointsGained
        } else {
            BattleEvent::SkillPointsSpent
        };
        if actual < 0. && matches!(team, TargetSide::Friendly) {
            self.record_spent(actor, (-actual) as u32);
        }
        self.notify_points(event, actor, action, actual.abs(), side)?;
        if points > 0. {
            self.notify_points(
                BattleEvent::SkillPointsRestored,
                actor,
                action,
                points,
                side,
            )?;
        }
        Ok(())
    }
}
