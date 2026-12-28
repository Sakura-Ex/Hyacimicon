//! 行动费用在付款时检查，效果按余额截断。回能溢出单独通知。
use super::*;
use state::BalanceStorage;

/// 动作自带收益已有动作回放，显式效果单独记录。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ResourceOrigin {
    Action,
    FixedEffect,
    RegularEffect,
}

impl<F: DamageFormula> State<'_, F> {
    fn observes_resource(&self, event: BattleEvent) -> bool {
        self.listeners.observes(event)
    }

    /// 时间回调可能改变行动条或排入终结技，返回调度边界重新选取。
    pub(super) fn notify_elapsed(&mut self, delta: f64) -> Result<bool, String> {
        if delta <= 0.0 || !self.observes_resource(BattleEvent::TimeAdvanced) {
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

    /// 动作费用传入代付后的实付量，效果扣点传入余额实际减少的点数。
    /// 每次扣点先计入最内层回合，再通知监听器。仅监听回合结束时也能读到累计值。
    pub(super) fn resource_event(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        recipient: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        self.resource_event_on(
            event,
            actor,
            recipient,
            action,
            amount,
            self.side(recipient),
        )
    }

    /// 跨阵营效果将余额侧与事件主体分开。扣除对手余额不属于角色付款。
    fn resource_event_on(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        recipient: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
        side: usize,
    ) -> Result<(), String> {
        if amount == 0.0 {
            return Ok(());
        }
        if event == BattleEvent::SkillPointsSpent
            && side == self.side(actor)
            && self.is_participating_character(actor)
        {
            // 两种扣点入口均从 u8 余额取得实付整数。
            let spent = amount as u32;
            if let Some(turn) = self.extra_turns.last_mut() {
                turn.roster_spent += spent;
            } else if self.turn.is_some() {
                self.natural_roster_spent += spent;
            }
        }
        self.notify_resource(event, actor, recipient, action, amount, side)
    }

    /// 预备输入免耗时可以单独通知名义费用，回合累计只记录实际扣款。
    pub(super) fn notify_resource(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        recipient: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
        side: usize,
    ) -> Result<(), String> {
        if !self.observes_resource(event) {
            return Ok(());
        }
        self.dispatch_event(
            event,
            Some(recipient.into()),
            Some(action),
            None,
            EventContext {
                source: Some(actor.into()),
                target: Some(recipient),
                change: EventResult::Resource { amount, side },
            },
        )
    }

    pub(super) fn energy_targets(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
        action: crate::engine::EffectOrigin<'_>,
        base: f64,
        origin: ResourceOrigin,
    ) -> Result<(), String> {
        let amount = if origin != ResourceOrigin::FixedEffect {
            let rate = self.total(recipient, Attribute::EnergyRegenRate)?;
            if rate < 0.0 {
                return Err("negative regeneration rate".into());
            }
            base * rate
        } else {
            base
        };
        finite(amount, "energy change")?;
        let unit = &mut self.units[recipient.index()];
        if unit.spec.max_energy == 0. && unit.ultimate_resource.is_some() {
            return Ok(());
        }
        let before = unit.energy;
        let overflow = (amount - (unit.spec.max_energy - before)).max(0.0);
        unit.energy = (before + amount).clamp(0.0, unit.spec.max_energy);
        let actual = unit.energy - before;
        if origin != ResourceOrigin::Action {
            trace!(
                self,
                "energy",
                actor,
                Some(recipient),
                Some(action.label()),
                Some(actual),
                None
            );
        }
        let event = if actual > 0.0 {
            BattleEvent::EnergyGained
        } else {
            BattleEvent::EnergySpent
        };
        self.resource_event(event, actor, recipient, action, actual.abs())?;
        self.resource_event(
            BattleEvent::EnergyOverflow,
            actor,
            recipient,
            action,
            overflow,
        )?;
        if amount > 0. {
            self.unit_event(
                None,
                super::performers::Energy { amount, overflow },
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
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        let unit = &self.units[recipient.index()];
        if let Some(balance) = unit.ultimate_resource {
            let threshold = if fill {
                balance.current_maximum(unit, || self.elation_promoted(recipient))
            } else {
                balance.threshold(unit)
            };
            if balance.amount(unit) < threshold {
                self.write_ultimate_resource(actor, recipient, action, threshold)?;
            }
            return Ok(());
        }
        let missing = unit.spec.max_energy - unit.energy;
        if missing > 0.
            && unit
                .spec
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Ultimate)
        {
            self.change_energy(
                actor,
                recipient,
                action,
                missing,
                ResourceOrigin::FixedEffect,
            )?;
        }
        Ok(())
    }

    /// 激活和增减共用写入入口。动态余额沿用变量事件，嵌套效果可立即读取新值。
    fn write_ultimate_resource(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        value: f64,
    ) -> Result<(), String> {
        let unit = &self.units[recipient.index()];
        let Some(mut balance) = unit.ultimate_resource else {
            return Err(format!(
                "missing ultimate resource for {:?}",
                unit.spec.rule_id
            ));
        };
        let _before = match balance.storage {
            BalanceStorage::Bound(id) => return self.write_resource(actor, recipient, id, value),
            BalanceStorage::Dynamic(slot) => {
                return self.write_slot(actor, recipient, slot, value);
            }
            BalanceStorage::Direct(amount) => amount,
        };
        let next = balance.clamp(unit, value, || self.elation_promoted(recipient));
        balance.storage = BalanceStorage::Direct(next);
        self.units[recipient.index()].ultimate_resource = Some(balance);
        trace!(
            self,
            "ultimate_resource",
            actor,
            Some(recipient),
            Some(_action.label()),
            Some(next - _before),
            None
        );
        Ok(())
    }

    /// 专属资源按表达式给定的点数直接增减，不参与普通回能倍率和能量事件。
    pub(super) fn change_ultimate_resource(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        amount: f64,
    ) -> Result<(), String> {
        for recipient in self.targets(actor, action, target)? {
            let unit = &self.units[recipient.index()];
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
            self.write_ultimate_resource(actor, recipient, action, next)?;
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
    fn reserved_points(
        &self,
        actor: UnitId,
        key: &crate::variables::ValueKey,
    ) -> Result<u8, String> {
        let value = self.units[actor.index()]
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
        action: crate::engine::EffectOrigin<'_>,
        amount: u8,
        reserve: &crate::variables::ValueKey,
        cap: u8,
    ) -> Result<(), String> {
        let side = self.side(actor);
        let overflow = amount.saturating_sub(self.skill_point_gap(side)?);
        self.change_points(
            actor,
            action,
            f64::from(amount),
            TargetSide::Friendly,
            ResourceOrigin::FixedEffect,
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
        action: crate::engine::EffectOrigin<'_>,
        reserve: &crate::variables::ValueKey,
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
            self.change_points(
                actor,
                action,
                1.,
                TargetSide::Friendly,
                ResourceOrigin::FixedEffect,
            )?;
        }
        Ok(())
    }

    pub(super) fn change_points(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        points: f64,
        team: TargetSide,
        origin: ResourceOrigin,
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
        if origin != ResourceOrigin::Action {
            trace!(
                self,
                "skill_points",
                actor,
                Some(actor),
                Some(action.label()),
                Some(actual),
                None
            );
        }
        let event = if actual > 0.0 {
            BattleEvent::SkillPointsGained
        } else {
            BattleEvent::SkillPointsSpent
        };
        self.resource_event_on(event, actor, actor, action, actual.abs(), side)?;
        if points > 0. {
            self.resource_event_on(
                BattleEvent::SkillPointsRestored,
                actor,
                actor,
                action,
                points,
                side,
            )?;
        }
        Ok(())
    }
}
