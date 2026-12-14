//! 每个属性削韧段独立判断，按本段开始时的转化来源顺序结算。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn try_super_break(
        &mut self,
        actor: usize,
        victim: usize,
        action: &str,
        amount: f64,
        mode: Reduction,
    ) -> Result<bool, String> {
        let Reduction::Elemental {
            element,
            efficiency,
            super_break,
            profile,
            ..
        } = mode
        else {
            return Ok(false);
        };
        // 回调可增删状态，先固定本段的来源。同一状态的层数合成一次转化。
        let grants = self.units[actor].modifiers.super_break_grants()?;
        let super_break = super_break.filter(|&v| v > 0.);
        if super_break.is_none() && grants.is_empty() {
            return Ok(false);
        }
        // 破韧后使用技能削韧量和效率，跨属性折损只用于实际扣韧。
        let reduction = self.adjusted_reduction(actor, amount, efficiency)?;
        if reduction == 0. {
            return Ok(true);
        }
        let effect = self.break_effect(actor, profile)?;
        let bonus = self.units[actor]
            .modifiers
            .delta(Property::SuperBreakBonus)?;
        let base = finite(
            profile.level_multiplier
                * (reduction / profile.stance_unit)
                * (1. + effect)
                * (1. + bonus).max(0.),
            "super break base",
        )?;
        let factor = self
            .formula
            .snapshot_break_factor(actor, &self.units[actor].modifiers)?;
        let lives = self.units[victim].revivals_left;
        for ratio in super_break.into_iter().chain(grants) {
            let unit = &self.units[victim];
            if !unit.alive() || unit.revivals_left != lives || !unit.toughness_broken {
                break;
            }
            let amount = self.break_amount(
                actor,
                victim,
                action,
                element,
                finite(base * ratio, "super break damage")?,
                BreakPhase::Super(factor),
            )?;
            let (report, broken) = self.apply_damage(
                HitKind::SuperBreak,
                actor.into(),
                victim,
                action,
                DamageResult::plain(amount),
            )?;
            let context = EventContext {
                source: Some(actor.into()),
                target: Some(victim),
                change: EventResult::Damage(report),
            };
            self.settle_hp_loss(victim, context, action, &broken)?;
        }
        Ok(true)
    }
}
