//! 开战时合并静态乘区，命中时只选取伤害类别和判定幸运一击。
use super::*;

pub(super) struct Factors {
    direct: f64,
    basic: f64,
    dot: f64,
    break_damage: f64,
    pub(super) retention: f64,
    lucky_rate: f64,
    lucky_multiplier: f64,
}

impl Factors {
    pub(super) fn new(panel: &CurrencyWarsPanel) -> Result<Self, String> {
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

#[derive(Clone, Copy)]
pub(super) enum HitKind {
    Attack(AttackType),
    Break,
}

impl State<'_> {
    /// 轴位快照和由传统召唤物发起的效果共用主人的专属倍率。
    pub(super) fn mode_factors(&self, unit: usize) -> Option<&Factors> {
        self.factors.get(self.combat_source(unit))
    }

    pub(super) fn lucky_multiplier(
        &mut self,
        actor: usize,
        action: &str,
        victim: usize,
    ) -> Result<f64, String> {
        let Some(source) = self.mode_factors(actor) else {
            return Ok(1.0);
        };
        let rate = source.lucky_rate;
        let multiplier = source.lucky_multiplier;
        if self.roll_lucky_hit(actor, action, victim, rate)? {
            trace!(
                self,
                "lucky_hit",
                actor,
                Some(victim),
                Some(action),
                Some(multiplier),
                None
            );
            Ok(multiplier)
        } else {
            Ok(1.0)
        }
    }

    pub(super) fn mode_damage(
        &self,
        kind: HitKind,
        actor: usize,
        victim: usize,
        mut amount: f64,
    ) -> Result<f64, String> {
        if matches!(kind, HitKind::Attack(AttackType::TrueDamage)) {
            return Ok(amount);
        }
        if let Some(source) = self.mode_factors(actor) {
            amount *= match kind {
                HitKind::Break => source.break_damage,
                HitKind::Attack(AttackType::Dot) => source.dot,
                HitKind::Attack(AttackType::Direct)
                    if self.event_depth == 0
                        && self.attack_owner == Some(actor)
                        && self.current_action_kind == Some(ActionKind::Basic) =>
                {
                    source.basic
                }
                _ => source.direct,
            };
        }
        if let Some(target) = self.mode_factors(victim) {
            amount *= target.retention;
        }
        finite(amount, "currency wars damage")
    }
}
