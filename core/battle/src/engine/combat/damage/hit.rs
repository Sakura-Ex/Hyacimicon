//! 逐目标计算命中属性。定时持续伤害和引爆只取增伤，保留施加时的攻击面板。
use crate::engine::*;
use crate::modifiers::{HitCondition, HitFilter, HitStat};

#[derive(Default)]
pub(super) struct HitBonuses {
    pub damage: f64,
    pub crit_rate: f64,
    pub crit_damage: f64,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn hit_bonuses(
        &self,
        actor: UnitId,
        victim: UnitId,
        kind: AttackType,
        action: Option<ActionKind>,
        alias: Option<AttackType>,
    ) -> Result<HitBonuses, String> {
        let source = &self.units[actor.index()];
        let mut result = HitBonuses::default();
        if !source.modifiers.tracks_hit_bonus {
            return Ok(result);
        }
        for instance in &source.modifiers.instances {
            for &(property, amount) in &instance.values {
                let Property::HitBonus {
                    filter,
                    condition,
                    stat,
                } = property
                else {
                    continue;
                };
                let matches = match filter {
                    HitFilter::Any => true,
                    HitFilter::BasicOrSkill => {
                        kind == AttackType::Direct
                            && matches!(action, Some(ActionKind::Basic | ActionKind::Skill))
                    }
                    HitFilter::Ultimate => {
                        kind == AttackType::Ultimate || alias == Some(AttackType::Ultimate)
                    }
                    HitFilter::Insert => {
                        kind == AttackType::Insert || alias == Some(AttackType::Insert)
                    }
                };
                if !matches {
                    continue;
                }
                let value = amount
                    * f64::from(instance.state.stacks)
                    * self.hit_steps(actor, victim, condition)?;
                match stat {
                    HitStat::Damage => result.damage += value,
                    HitStat::CritRate => result.crit_rate += value,
                    HitStat::CritDamage => result.crit_damage += value,
                }
            }
        }
        Ok(result)
    }

    fn hit_steps(
        &self,
        actor: UnitId,
        victim: UnitId,
        condition: HitCondition,
    ) -> Result<f64, String> {
        use HitCondition::*;
        let source = &self.units[actor.index()];
        let target = &self.units[victim.index()];
        let statuses = &target.modifiers;
        let active = match condition {
            Always => true,
            HpAbove(p) => target.hp > target.health.max_hp * (f64::from(p) / 100.),
            HpAtMost(p) => target.hp <= target.health.max_hp * (f64::from(p) / 100.),
            HpAtLeastAttacker => {
                target.hp / target.health.max_hp >= source.hp / source.health.max_hp
            }
            FullEnergy => source.spec.max_energy > 0. && source.energy >= source.spec.max_energy,
            Slowed => statuses.slowed(),
            SlowedOrDefenseDown => {
                statuses.slowed()
                    || statuses.instances.iter().any(|m| {
                        m.values
                            .iter()
                            .any(|&(p, v)| p == Property::DefenseReductionTaken && v > 0.)
                    })
            }
            EitherDot(a, b) => statuses.has_dot(a) || statuses.has_dot(b),
            Debuffs(cap) => return Ok(self.debuff_count(victim).min(usize::from(cap)) as f64),
            Weaknesses(cap) => {
                return Ok(f64::from(self.weakness_count(victim).min(u32::from(cap))))
            }
            SpeedSteps { base, step, cap } => {
                let speed = self.total(actor, Attribute::Speed)?;
                return Ok(((speed - f64::from(base)) / f64::from(step.get()))
                    .floor()
                    .clamp(0., f64::from(cap)));
            }
        };
        Ok(if active { 1. } else { 0. })
    }
}
