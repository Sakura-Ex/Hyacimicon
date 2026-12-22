//! 行动费用在付款时检查，效果按余额截断。回能溢出单独通知。
use super::*;

/// 动作自带收益已有动作回放，显式效果单独记录。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ResourceOrigin {
    Action,
    FixedEffect,
    RegularEffect,
}

impl<F: DamageFormula> State<'_, F> {
    fn observes_resource(&self, event: BattleEvent) -> bool {
        let hooks = self.by_event[event as usize];
        hooks.first < self.hooks.len() || hooks.expiry < self.hooks.len() || hooks.ticks_modifiers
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

    pub(super) fn resource_event(
        &mut self,
        event: BattleEvent,
        actor: usize,
        recipient: usize,
        action: &str,
        amount: f64,
    ) -> Result<(), String> {
        if amount == 0.0 || !self.observes_resource(event) {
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
                change: EventResult::Resource(amount),
            },
        )
    }

    pub(super) fn energy_targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
        amount: f64,
        origin: ResourceOrigin,
    ) -> Result<(), String> {
        self.for_each_effect_target(actor, action, target, |state, i| {
            state.change_energy(actor, i, action, amount, origin)
        })
    }

    pub(super) fn change_energy(
        &mut self,
        actor: usize,
        recipient: usize,
        action: &str,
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
        let unit = &mut self.units[recipient];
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
                Some(action),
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
        )
    }

    pub(super) fn activate_ultimate(
        &mut self,
        actor: usize,
        recipient: usize,
        action: &str,
    ) -> Result<(), String> {
        let unit = &mut self.units[recipient];
        if let Some(mut balance) = unit.ultimate_resource {
            // 补到释放门槛，保留已有的超额余额。
            let threshold = balance.threshold(unit);
            if balance.amount < threshold {
                #[cfg(feature = "diagnostics")]
                let actual = threshold - balance.amount;
                balance.amount = threshold;
                unit.ultimate_resource = Some(balance);
                trace!(
                    self,
                    "ultimate_resource",
                    actor,
                    Some(recipient),
                    Some(action),
                    Some(actual),
                    None
                );
            }
            return Ok(());
        }
        #[expect(deprecated, reason = "激活银狼终结技时补足隐藏分")]
        if let Some((key, threshold)) = self
            .input
            .mechanics
            .dynamic_ultimate_thresholds
            .get(unit.spec.id)
        {
            if unit.dynamic_values.get(key).copied().unwrap_or_default() < *threshold {
                self.write_dynamic_value(actor, recipient, key, *threshold)?;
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

    /// 专属资源按表达式给定的点数直接增减，不参与普通回能倍率和能量事件。
    pub(super) fn change_ultimate_resource(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
        amount: f64,
    ) -> Result<(), String> {
        for recipient in self.targets(actor, action, target)? {
            let unit = &mut self.units[recipient];
            if !unit.alive() {
                continue;
            }
            let Some(balance) = &mut unit.ultimate_resource else {
                return Err(format!("missing ultimate resource for {:?}", unit.spec.id));
            };
            let before = balance.amount;
            balance.amount = (before + amount).clamp(0.0, balance.rule.maximum);
            #[cfg(feature = "diagnostics")]
            let actual = balance.amount - before;
            trace!(
                self,
                "ultimate_resource",
                actor,
                Some(recipient),
                Some(action),
                Some(actual),
                None
            );
        }
        Ok(())
    }

    pub(super) fn change_points(
        &mut self,
        actor: usize,
        action: &str,
        points: f64,
        origin: ResourceOrigin,
    ) -> Result<(), String> {
        if points == 0.0 {
            return Ok(());
        }
        if !points.is_finite() || points.fract() != 0.0 {
            return Err("skill point change must be an integer".into());
        }
        let side = self.side(actor);
        let before = self.sp[side];
        self.sp[side] = (f64::from(before) + points).clamp(0.0, f64::from(self.sp_max(side))) as u8;
        let actual = f64::from(self.sp[side]) - f64::from(before);
        if origin != ResourceOrigin::Action {
            trace!(
                self,
                "skill_points",
                actor,
                Some(actor),
                Some(action),
                Some(actual),
                None
            );
        }
        let event = if actual > 0.0 {
            BattleEvent::SkillPointsGained
        } else {
            BattleEvent::SkillPointsSpent
        };
        self.resource_event(event, actor, actor, action, actual.abs())
    }
}
