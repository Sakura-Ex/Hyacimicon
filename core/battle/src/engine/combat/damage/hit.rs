//! 逐目标计算命中属性。定时持续伤害和引爆只取增伤，保留施加时的攻击面板。
use crate::engine::*;
use crate::modifiers::{HitCondition, HitFilter, HitStat};

#[derive(Default)]
pub(super) struct HitBonuses {
    pub damage: f64,
    pub crit_rate: f64,
    pub crit_damage: f64,
    pub defense_ignore: f64,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn hit_bonuses(
        &self,
        actor: UnitId,
        victim: UnitId,
        kind: AttackType,
        action: Option<ActionKind>,
        alias: Option<AttackType>,
        element: Option<Element>,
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
                let is = |ty| kind == ty || alias == Some(ty);
                let matches = match filter {
                    HitFilter::BasicOrUltimate => {
                        is(AttackType::Ultimate)
                            || (kind == AttackType::Direct && action == Some(ActionKind::Basic))
                    }
                    HitFilter::UltimateOrInsert => {
                        is(AttackType::Ultimate) || is(AttackType::Insert)
                    }
                    HitFilter::Dot => is(AttackType::Dot),
                    HitFilter::Elation => is(AttackType::Elation),
                    HitFilter::Element(required) => element == Some(required),
                    HitFilter::Assist => action.is_some() && self.casting_assist(),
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
                    * self.hit_steps(actor, victim, condition, instance.state.stacks)?;
                match stat {
                    HitStat::DefenseIgnore => result.defense_ignore += value,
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
        stacks: u32,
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
            SlowedOrDefenseDown => statuses.slowed() || statuses.defense_down(),
            EitherDot(a, b) => statuses.has_dot(a) || statuses.has_dot(b),
            StacksAtLeast(minimum) => stacks >= minimum,
            DebuffsAtLeast(minimum) => self.debuff_count(victim) >= usize::from(minimum),
            AttackerGroup(key) => source.modifiers.group(key).is_some(),
            MarkedByAttacker(key) => statuses.group(key).is_some_and(|m| m.state.source == actor),
            WeaknessByAttacker => statuses.instances.iter().any(|m| {
                m.state.source == actor && !self.modifier_index[m.state.id].weaknesses.is_empty()
            }),
            CritDamageSteps { base, step, cap } => {
                let percent = self.total(actor, Attribute::CritDamage)? * 100.;
                return Ok(
                    (((percent - f64::from(base)) / f64::from(step.get())) + 1e-10)
                        .floor()
                        .clamp(0., f64::from(cap)),
                );
            }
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
