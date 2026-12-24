//! 主动耗血绕过护盾。普通治疗与表达式治疗共用加成和溢出计算。
use crate::engine::*;

fn nonnegative(value: f64, name: &str) -> Result<f64, String> {
    if finite(value, name)? < 0.0 {
        return Err(format!("negative {name}"));
    }
    Ok(value)
}

impl<F: DamageFormula> State<'_, F> {
    /// 直接设置生命与治疗共用变化通知。不会把锁血、复活或过量治疗计成新的有效治疗。
    pub(super) fn notify_hp_change(
        &mut self,
        recipient: usize,
        source: Option<Source>,
        action: &str,
    ) -> Result<(), String> {
        if !self.listeners.observes(BattleEvent::HpChanged) {
            return Ok(());
        }
        self.dispatch_event(
            BattleEvent::HpChanged,
            Some(recipient.into()),
            Some(action),
            None,
            EventContext {
                source,
                target: Some(recipient),
                change: EventResult::None,
            },
        )
    }

    /// 恢复生命可能重新激活队伍加速，也会改变按当前生命实时转化的速度。
    /// 与扣血时一样，更新行动速度并保留已经前进的距离。
    pub(super) fn sync_restored_hp(&mut self, recipient: usize) -> Result<(), String> {
        self.sync_sprite_hp(recipient);
        self.refresh_ordered()?;
        self.sync_speeds()
    }

    pub(super) fn set_hp_fraction(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
        fraction: f64,
    ) -> Result<(), String> {
        if !(0.0..=1.0).contains(&fraction) {
            return Err("invalid HP fraction".into());
        }
        for recipient in self.state_targets(actor, action, target)? {
            let unit = &mut self.units[recipient];
            let hp = (unit.health.max_hp * fraction).min(unit.health.recoverable_hp_cap);
            if hp < unit.hp {
                let loss = unit.hp - hp;
                self.pay_hp(actor, action, recipient, loss, hp)?;
            } else if hp > unit.hp {
                let _restored = hp - unit.hp;
                unit.hp = hp;
                unit.pending_zero = false;
                self.sync_restored_hp(recipient)?;
                trace!(
                    self,
                    "restore_hp",
                    actor,
                    Some(recipient),
                    Some(action),
                    Some(_restored),
                    None
                );
                self.notify_hp_change(recipient, Some(actor.into()), action)?;
            }
        }
        Ok(())
    }

    pub(super) fn consume_hp(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
        cost: &HpCost,
        minimum_hp: f64,
    ) -> Result<(), String> {
        nonnegative(minimum_hp, "minimum HP")?;
        let factor = match cost {
            HpCost::Current { ratio } | HpCost::Max { ratio } => *ratio,
            HpCost::Amount { value } => self.evaluate(actor, value)?,
        };
        nonnegative(factor, "HP cost")?;
        self.for_each_effect_target(actor, action, target, |state, recipient| {
            let unit = &state.units[recipient];
            let basis = match cost {
                HpCost::Current { .. } => unit.hp,
                HpCost::Max { .. } => unit.health.max_hp,
                HpCost::Amount { .. } => 1.0,
            };
            let requested = finite(basis * factor, "HP cost")?;
            state.pay_hp(actor, action, recipient, requested, minimum_hp)
        })
    }

    pub(in crate::engine) fn convert_support(
        &mut self,
        recipient: usize,
        action: &str,
        amount: f64,
    ) -> Result<bool, String> {
        let spec = &self.units[recipient].spec;
        let Some(cost) = self.input.mechanics.support_costs.get(spec.id) else {
            return Ok(false);
        };
        let ratio = cost.ratio + cost.extra(self.units[recipient].health.max_hp);
        let requested = finite(amount * ratio, "converted HP cost")?
            .min(self.units[recipient].health.max_hp * cost.max_hp_fraction);
        self.pay_hp(recipient, action, recipient, requested, 0.0)?;
        Ok(true)
    }

    fn pay_hp(
        &mut self,
        actor: usize,
        action: &str,
        recipient: usize,
        requested: f64,
        minimum_hp: f64,
    ) -> Result<(), String> {
        let unit = &mut self.units[recipient];
        let minimum_hp =
            if requested >= unit.hp && self.protected_allies.contains(&(recipient, None)) {
                minimum_hp.max(1.)
            } else {
                minimum_hp
            };
        let remaining = (unit.hp - requested).max(minimum_hp).min(unit.hp);
        let actual = unit.hp - remaining;
        if actual == 0.0 {
            return Ok(());
        }
        unit.hp = remaining;
        trace!(
            self,
            "hp_consumed",
            actor,
            Some(recipient),
            Some(action),
            Some(actual),
            None
        );
        let context = EventContext {
            source: Some(actor.into()),
            target: Some(recipient),
            change: EventResult::Consumption { requested, actual },
        };
        self.settle_hp_loss(recipient, context, action, &[])
    }

    /// 保命提高事件目标的生命下限，跳过治疗加成和治疗事件。
    pub(super) fn restore_event_hp(
        &mut self,
        _actor: usize,
        _action: &str,
        floor: impl FnOnce(f64) -> Result<f64, String>,
    ) -> Result<(), String> {
        let Some(Reaction::HpLoss { recipient } | Reaction::Prevention { recipient, .. }) =
            self.reaction
        else {
            return Err("restore_event_hp requires HP loss or prevention event".into());
        };
        let unit = &mut self.units[recipient];
        let requested = floor(unit.health.max_hp)?;
        if !unit.alive() && !unit.pending_zero {
            return Ok(());
        }
        let hp = requested.min(unit.health.recoverable_hp_cap).max(unit.hp);
        let _restored = hp - unit.hp;
        unit.hp = hp;
        unit.pending_zero = false;
        self.sync_restored_hp(recipient)?;
        trace!(
            self,
            "restore_hp",
            _actor,
            Some(recipient),
            Some(_action),
            Some(_restored),
            None
        );
        if _restored > 0. {
            self.notify_hp_change(recipient, Some(_actor.into()), _action)?;
        }
        Ok(())
    }

    pub(super) fn heal_targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
        base: f64,
    ) -> Result<(), String> {
        nonnegative(base, "base healing")?;
        self.for_each_effect_target(actor, action, target, |state, recipient| {
            state.heal_one(actor, action, recipient, base)
        })
    }

    pub(super) fn prevent_death_heal(
        &mut self,
        action: &str,
        fraction: f64,
        heal_first: bool,
    ) -> Result<(), String> {
        let Some(Reaction::Prevention { recipient, .. }) = self.reaction else {
            return Err("prevent_death_heal requires before_incapacitation".into());
        };
        if !(fraction > 0. && fraction <= 1.) {
            return Err("invalid prevention heal fraction".into());
        }
        if !self.units[recipient].pending_zero {
            return Ok(());
        }
        self.revive_with_heal(recipient, action, fraction, heal_first)
    }

    pub(super) fn revive_with_heal(
        &mut self,
        recipient: usize,
        action: &str,
        fraction: f64,
        heal_first: bool,
    ) -> Result<(), String> {
        // StageAbility_61255101_Camera 先治疗，Avatar_FuXuan_00_Rank02_Insert 先驱散。
        if !heal_first {
            self.dispel_on_revival(recipient)?;
        }
        let base = self.units[recipient].health.max_hp * fraction;
        self.heal_one(recipient, action, recipient, base)?;
        if heal_first {
            self.dispel_on_revival(recipient)?;
        }
        Ok(())
    }

    fn dispel_on_revival(&mut self, recipient: usize) -> Result<(), String> {
        // 濒死者不在普通选人名单内，直接对本实例解除负面。
        self.dispel(
            recipient,
            recipient,
            Target::EventTarget,
            StatusKind::Debuff,
            super::control::DispelOrder::Oldest(None),
        )
    }

    fn heal_one(
        &mut self,
        actor: usize,
        action: &str,
        recipient: usize,
        base: f64,
    ) -> Result<(), String> {
        let modifiers = &self.units[actor].modifiers;
        let low_hp_bonus = modifiers.delta(Property::HealingBonusBelowHalf)?;
        let missing = 1. - self.units[recipient].hp / self.units[recipient].health.max_hp;
        let outgoing = self.total(actor, Attribute::HealingBonus)?
            + missing * modifiers.delta(Property::HealingBonusPerMissingHpRatio)?;
        let incoming = self.total(recipient, Attribute::IncomingHealingBonus)?;
        let unit = &self.units[recipient];
        let outgoing = if unit.hp <= unit.health.max_hp * 0.5 {
            outgoing + low_hp_bonus
        } else {
            outgoing
        };
        let raw = math::heal(base, outgoing, incoming)?;
        if self.convert_support(recipient, action, raw)? {
            return Ok(());
        }
        let unit = &mut self.units[recipient];
        let actual = raw.min((unit.health.recoverable_hp_cap - unit.hp).max(0.0));
        unit.hp += actual;
        if actual > 0. {
            unit.pending_zero = false;
            self.sync_restored_hp(recipient)?;
        }
        trace!(
            self,
            "heal",
            actor,
            Some(recipient),
            Some(action),
            Some(actual),
            None
        );
        let context = EventContext {
            source: Some(actor.into()),
            target: Some(recipient),
            change: EventResult::Healing { raw, actual },
        };
        self.dispatch_event(
            BattleEvent::Heal,
            context.source,
            Some(action),
            None,
            context,
        )?;
        if actual > 0. {
            self.notify_hp_change(recipient, context.source, action)?;
        }
        Ok(())
    }
}
