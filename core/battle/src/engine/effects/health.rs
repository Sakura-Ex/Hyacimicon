//! 主动耗血绕过护盾。普通治疗与表达式治疗共用加成和溢出计算。
use crate::engine::*;

fn nonnegative(value: f64, name: &str) -> Result<f64, String> {
    if finite(value, name)? < 0.0 {
        return Err(format!("negative {name}"));
    }
    Ok(value)
}

impl<F: DamageFormula> State<'_, F> {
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
        for recipient in self.targets(actor, action, target)? {
            let unit = &mut self.units[recipient];
            if !unit.alive() {
                continue;
            }
            let basis = match cost {
                HpCost::Current { .. } => unit.hp,
                HpCost::Max { .. } => unit.health.max_hp,
                HpCost::Amount { .. } => 1.0,
            };
            let requested = finite(basis * factor, "HP cost")?;
            self.pay_hp(actor, action, recipient, requested, minimum_hp)?;
        }
        Ok(())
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

    pub(super) fn heal_targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
        base: f64,
    ) -> Result<(), String> {
        nonnegative(base, "base healing")?;
        let outgoing = self.total(actor, Attribute::HealingBonus)?;
        for recipient in self.targets(actor, action, target)? {
            if !self.units[recipient].alive() {
                continue;
            }
            let incoming = self.total(recipient, Attribute::IncomingHealingBonus)?;
            let raw = math::heal(base, outgoing, incoming)?;
            if self.convert_support(recipient, action, raw)? {
                continue;
            }
            let unit = &mut self.units[recipient];
            let actual = raw.min((unit.health.recoverable_hp_cap - unit.hp).max(0.0));
            unit.hp += actual;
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
        }
        Ok(())
    }
}
