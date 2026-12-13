//! 开战时合并静态乘区，命中时只选取伤害类别和判定幸运一击。
use crate::engine::*;

struct Factors {
    direct: f64,
    basic: f64,
    dot: f64,
    break_damage: f64,
    retention: f64,
    lucky_rate: f64,
    lucky_multiplier: f64,
}

impl Factors {
    fn new(panel: &CurrencyWarsPanel) -> Result<Self, String> {
        let correction =
            1.0 + panel.base_correction + f64::from(panel.eidolons) * panel.correction_per_eidolon;
        let strength = panel.strength() / 100.0;
        let bonus = 1.0 + panel.damage_bonus;
        let direct = correction * strength * bonus * panel.independent_multiplier;
        let basic = direct * (1.0 + panel.basic_bonus);
        let dot = direct * (1.0 + panel.dot_bonus);
        let break_damage = direct * (1.0 + panel.break_bonus);
        let lucky_multiplier = 1.0 + panel.lucky_hit_damage;
        if [
            correction,
            strength,
            bonus,
            1.0 + panel.basic_bonus,
            1.0 + panel.dot_bonus,
            1.0 + panel.break_bonus,
            panel.independent_multiplier,
            direct,
            basic,
            dot,
            break_damage,
            panel.lucky_hit_damage,
            panel.lucky_hit_rate,
        ]
        .into_iter()
        .any(|v| !v.is_finite() || v < 0.0)
            || panel.reductions.iter().any(|r| !(0.0..=1.0).contains(r))
        {
            return Err("invalid currency_wars multiplier, lucky hit or reduction".into());
        }
        Ok(Self {
            direct,
            basic,
            dot,
            break_damage,
            retention: panel.retention(),
            lucky_rate: panel.lucky_hit_rate,
            lucky_multiplier,
        })
    }
}

/// 按我方初始槽位缓存专属乘区。传统召唤物的来源已归到主人。
pub(in crate::engine) struct CurrencyWarsDamage {
    factors: Vec<Factors>,
}

impl CurrencyWarsDamage {
    pub(in crate::engine) fn new(input: &Scenario) -> Result<Self, String> {
        let panels = &input.mechanics.currency_wars;
        if panels.len() != input.allies.len() {
            return Err("currency_wars must be empty or match allies".into());
        }
        let factors = panels.iter().map(Factors::new).collect::<Result<_, _>>()?;
        Ok(Self { factors })
    }
}

impl DamageFormula for CurrencyWarsDamage {
    fn calculate(
        &self,
        hit: &HitContext<'_>,
        rng: &mut rng::HitRng<'_>,
    ) -> Result<DamageResult, String> {
        // 严格回放依次消费暴击和幸运判定，两条随机流相互独立。
        let mut result = StandardDamage.calculate(hit, rng)?;
        let source = self.factors.get(hit.actor);
        if let Some(panel) = source {
            if hit.crit_rate.is_some()
                && rng.roll_lucky_hit(hit.actor, hit.action, hit.victim, panel.lucky_rate)?
            {
                result.amount = finite(result.amount * panel.lucky_multiplier, "mode damage")?;
                #[cfg(feature = "diagnostics")]
                {
                    result.lucky_multiplier = Some(panel.lucky_multiplier);
                }
            }
        }
        if matches!(hit.kind, HitKind::Attack(AttackType::TrueDamage)) {
            return Ok(result);
        }
        if let Some(panel) = source {
            result.amount *= match hit.kind {
                HitKind::Break => panel.break_damage,
                HitKind::Attack(AttackType::Dot) => panel.dot,
                HitKind::Attack(AttackType::Direct) if hit.basic => panel.basic,
                _ => panel.direct,
            };
        }
        if let Some(target) = self.factors.get(hit.victim) {
            result.amount *= target.retention;
        }
        finite(result.amount, "currency wars damage")?;
        Ok(result)
    }
}
