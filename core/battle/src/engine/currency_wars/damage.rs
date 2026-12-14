//! 开战时计算专属倍率，增幅变动后在下一次命中前重算来源角色。
use crate::engine::*;

#[derive(Clone)]
struct Factors {
    revision: u64,
    direct: f64,
    basic: f64,
    dot: f64,
    break_damage: f64,
    retention: f64,
    lucky_rate: f64,
    lucky_multiplier: f64,
}

impl Factors {
    fn refresh(&mut self, base: &CurrencyWarsPanel, book: &ModifierBook<'_>) -> Result<(), String> {
        use crate::modifiers::CurrencyWarsProperty as CW;
        // 减伤独立结算，保留开战时的乘积，避免复制减伤列表。
        let mut panel = CurrencyWarsPanel {
            reductions: Vec::new(),
            ..*base
        };
        for instance in &book.instances {
            for &(property, value) in &instance.values {
                let Property::CurrencyWars(kind) = property else {
                    continue;
                };
                let bonus = value * f64::from(instance.state.stacks);
                match kind {
                    CW::FrontStrengthPerTenSpeed => panel.front.bonus += bonus * book.speed_steps,
                    CW::BackStrengthPerTenSpeed => panel.back.bonus += bonus * book.speed_steps,
                    CW::FrontStrengthBonus => panel.front.bonus += bonus,
                    CW::BackStrengthBonus => panel.back.bonus += bonus,
                    CW::DamageBonus => panel.damage_bonus += bonus,
                    CW::BasicBonus => panel.basic_bonus += bonus,
                    CW::DotBonus => panel.dot_bonus += bonus,
                    CW::BreakBonus => panel.break_bonus += bonus,
                    CW::LuckyHitRate => panel.lucky_hit_rate += bonus,
                    CW::LuckyHitDamage => panel.lucky_hit_damage += bonus,
                    CW::IndependentBonus => {
                        if bonus < -1.0 {
                            return Err("negative currency_wars independent multiplier".into());
                        }
                        panel.independent_multiplier *= 1.0 + bonus;
                    }
                }
            }
        }
        *self = Self {
            revision: book.currency_wars_revision,
            retention: self.retention,
            ..Self::new(&panel)?
        };
        Ok(())
    }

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
            revision: 0,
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

/// 按运行时下标缓存专属乘区。模板基准值在入场时复制，活动状态各自更新。
pub(in crate::engine) struct CurrencyWarsDamage<'a> {
    factors: Vec<Option<(&'a CurrencyWarsPanel, Factors)>>,
    sprites: Vec<(&'a CurrencyWarsPanel, Factors)>,
}

impl<'a> CurrencyWarsDamage<'a> {
    pub(in crate::engine) fn new(input: &'a Scenario) -> Result<Self, String> {
        let panels = &input.mechanics.currency_wars;
        if panels.len() != input.allies.len() {
            return Err("currency_wars must be empty or match allies".into());
        }
        let factors = panels
            .iter()
            .map(|p| Factors::new(p).map(|f| Some((p, f))))
            .collect::<Result<_, _>>()?;
        let sprites = input
            .mechanics
            .memosprites
            .iter()
            .map(|s| {
                let p = s
                    .currency_wars
                    .as_ref()
                    .ok_or("missing memosprite currency_wars panel")?;
                Ok::<_, String>((p, Factors::new(p)?))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { factors, sprites })
    }
}

impl CurrencyWarsDamage<'_> {
    fn source_factors(
        &mut self,
        actor: usize,
        modifiers: &ModifierBook<'_>,
    ) -> Result<Option<&Factors>, String> {
        let Some(Some((base, panel))) = self.factors.get_mut(actor) else {
            return Ok(None);
        };
        if panel.revision != modifiers.currency_wars_revision {
            panel.refresh(base, modifiers)?;
        }
        Ok(Some(panel))
    }
}

impl DamageFormula for CurrencyWarsDamage<'_> {
    fn register_memosprite(&mut self, actor: usize, template: usize) {
        self.factors.resize_with(actor, || None);
        self.factors.push(Some(self.sprites[template].clone()));
    }

    fn retention(&self, actor: usize) -> f64 {
        match self.factors.get(actor) {
            Some(Some((_, f))) => f.retention,
            _ => 1.0,
        }
    }

    fn snapshot_break_factor(
        &mut self,
        actor: usize,
        source: &ModifierBook<'_>,
    ) -> Result<f64, String> {
        Ok(self
            .source_factors(actor, source)?
            .map_or(1., |p| p.break_damage))
    }

    fn calculate(
        &mut self,
        hit: &HitContext<'_>,
        rng: &mut rng::HitRng<'_>,
        modifiers: &ModifierBook<'_>,
    ) -> Result<DamageResult, String> {
        // 严格回放依次消费暴击和幸运判定，两条随机流相互独立。
        let mut result = StandardDamage.calculate(hit, rng, modifiers)?;
        // 超击破的来源倍率已在本段开始时写入 hit.factor，目标减伤仍逐次计算。
        let source = match hit.kind {
            HitKind::SuperBreak => None,
            _ => self.source_factors(hit.actor, modifiers)?,
        };
        if let Some(panel) = source {
            if hit.crit_rate.is_some()
                && rng.roll_lucky_hit(hit.actor, hit.action, hit.victim, panel.lucky_rate)?
            {
                result.amount = finite(result.amount * panel.lucky_multiplier, "mode damage")?;
                result.lucky_multiplier = Some(panel.lucky_multiplier);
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
        result.amount *= self.retention(hit.victim);
        finite(result.amount, "currency wars damage")?;
        Ok(result)
    }
}
