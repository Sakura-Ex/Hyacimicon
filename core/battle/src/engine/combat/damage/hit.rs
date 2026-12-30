//! 逐目标计算命中属性。持续伤害保留施加时的攻击面板，击破只取无视防御。
use crate::engine::*;
use crate::modifiers::{HitFilter, HitStat, PropertyBinding};

#[derive(Default)]
pub(super) struct HitBonuses {
    pub damage: f64,
    pub crit_rate: f64,
    pub crit_damage: f64,
    pub defense_ignore: f64,
}

/// 当前一笔伤害匹配逐击加成时使用的类别和面板。
#[derive(Clone, Copy)]
pub(super) struct HitRuleInput {
    pub kind: HitKind,
    pub action: Option<ActionKind>,
    pub alias: Option<AttackType>,
    pub element: Option<Element>,
    pub base_break_effect: f64,
}

impl HitRuleInput {
    pub(super) fn is(self, ty: AttackType) -> bool {
        matches!(self.kind, HitKind::Attack(original) if original.matches_attack_type(self.alias,ty))
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 仅对原目标结算一次攻击方加成，分摊目标沿用结果。弱点揭示限于相关规则。
    pub(super) fn apply_attack_bonuses(
        &mut self,
        source: super::DamageSource,
        victim: UnitId,
        rule: HitRuleInput,
        can_crit: bool,
        attacker: &mut Stats,
    ) -> Result<(), String> {
        use Property::*;
        let panel = source.panel();
        if can_crit {
            attacker.crit_rate = self.total(panel, Attribute::CritRate)?;
        }
        attacker.crit_damage = self.total(panel, Attribute::CritDamage)?;
        let modifiers = &self.units[panel].modifiers;
        if self.modifier_index.has_slow_crit
            && can_crit
            && matches!(rule.action, Some(ActionKind::Skill | ActionKind::Ultimate))
            && self.units[victim].modifiers.slowed()
        {
            attacker.crit_rate += modifiers.delta(SkillOrUltimateCritRateAgainstSlowed)?;
            attacker.crit_damage += modifiers.delta(SkillOrUltimateCritDamageAgainstSlowed)?;
        }
        if rule.action == Some(ActionKind::Skill) {
            attacker.crit_damage += modifiers.delta(SkillCritDamage)?;
        }
        let bonus = self.with_hit_weakness(victim, rule.element, |state| {
            let modifiers = &state.units[panel].modifiers;
            attacker.damage_bonus +=
                modifiers.conditional_damage_bonus(|property| match property {
                    DamageBonusAgainstDot(element) => {
                        state.units[victim].modifiers.has_dot(element)
                    }
                    DamageBonusAtWeaknessCount { minimum } => {
                        state.weakness_count(victim) >= u32::from(minimum)
                    }
                    DamageBonusAgainstWeakness(element) => {
                        let natural = state.natural_weaknesses(victim).unwrap_or_default();
                        state.weakness_override(victim).is_some()
                            || state.matches_weakness(victim, element, natural)
                    }
                    _ => false,
                })?;
            let ignore = modifiers.delta(DefenseIgnorePerWeakness)?;
            if ignore != 0. {
                attacker.defense_ignore += ignore * f64::from(state.weakness_count(victim));
            }
            state.hit_bonuses(source, victim, rule)
        })?;
        let modifiers = &self.units[panel].modifiers;
        if can_crit {
            let bonus = modifiers.delta(CritRateAgainstDebuffed)?;
            if bonus != 0. && self.debuff_count(victim) > 0 {
                attacker.crit_rate += bonus;
            }
        }
        if rule.is(AttackType::Ultimate) {
            attacker.resistance_penetration += modifiers.delta(UltimateResistancePenetration)?;
            attacker.damage_bonus += modifiers.delta(UltimateDamageBonus)?;
        }
        if rule.is(AttackType::Insert) {
            attacker.damage_bonus += modifiers.delta(InsertDamageBonus)?;
            attacker.crit_damage += modifiers.delta(InsertCritDamage)?;
        }
        attacker.defense_ignore += bonus.defense_ignore;
        attacker.damage_bonus += bonus.damage;
        if can_crit {
            attacker.crit_rate += bonus.crit_rate;
            attacker.crit_damage += bonus.crit_damage;
        }
        if matches!(rule.kind, HitKind::Attack(AttackType::Elation)) {
            self.elation_hit_stats(attacker);
        }
        Ok(())
    }

    pub(super) fn hit_bonuses(
        &self,
        source: super::DamageSource,
        victim: UnitId,
        input: HitRuleInput,
    ) -> Result<HitBonuses, String> {
        let modifiers = &self.units[source.panel()].modifiers;
        let mut result = HitBonuses::default();
        if !modifiers.tracks_hit_bonus {
            return Ok(result);
        }
        let attack = matches!(input.kind, HitKind::Attack(_));
        for instance in &modifiers.instances {
            for change in &instance.definition.properties {
                let PropertyBinding::Hit {
                    filter,
                    stat,
                    value,
                } = change.binding()
                else {
                    continue;
                };
                if !attack && stat != HitStat::DefenseIgnore {
                    continue;
                }
                let matches = match filter {
                    HitFilter::Attacks {
                        basic,
                        skill,
                        ultimate,
                        insert,
                    } => {
                        (ultimate && input.is(AttackType::Ultimate))
                            || (insert && input.is(AttackType::Insert))
                            || (matches!(input.kind, HitKind::Attack(AttackType::Direct))
                                && ((basic && input.action == Some(ActionKind::Basic))
                                    || (skill && input.action == Some(ActionKind::Skill))))
                    }
                    HitFilter::Break => !attack,
                    HitFilter::SuperBreak => matches!(input.kind, HitKind::SuperBreak),
                    HitFilter::Dot => {
                        matches!(input.kind, HitKind::BreakDot) || input.is(AttackType::Dot)
                    }
                    HitFilter::Elation => input.is(AttackType::Elation),
                    HitFilter::Element(required) => input.element == Some(required),
                    HitFilter::Assist => input.action.is_some() && self.casting_assist(),
                    HitFilter::Any => true,
                };
                if !matches {
                    continue;
                }
                let stacks = instance.state.stacks;
                let hit = operations::HitValues {
                    source,
                    victim,
                    stacks,
                    base_break_effect: input.base_break_effect,
                };
                let value = value.read(|expr| {
                    operations::ValueContext::Hit(self, hit).evaluate(source.actor(), expr)
                })? * f64::from(stacks);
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
}
