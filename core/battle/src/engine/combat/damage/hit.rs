//! 逐目标计算命中属性。持续伤害保留施加时的攻击面板，击破只取无视防御。
use crate::engine::*;
use crate::modifiers::{HitFilter, HitStat};

#[derive(Default)]
pub(super) struct HitBonuses {
    pub damage: f64,
    pub crit_rate: f64,
    pub crit_damage: f64,
    pub defense_ignore: f64,
}

/// 当前一笔伤害匹配逐击加成时使用的类别和面板。
pub(super) struct HitRuleInput {
    pub kind: HitKind,
    pub action: Option<ActionKind>,
    pub alias: Option<AttackType>,
    pub element: Option<Element>,
    pub base_break_effect: f64,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn hit_bonuses(
        &self,
        source: super::DamageSource,
        victim: UnitId,
        input: HitRuleInput,
    ) -> Result<HitBonuses, String> {
        let modifiers = &self.units[source.panel].modifiers;
        let mut result = HitBonuses::default();
        if !modifiers.tracks_hit_bonus {
            return Ok(result);
        }
        let attack = match input.kind {
            HitKind::Attack(ty) => Some(ty),
            _ => None,
        };
        for instance in &modifiers.instances {
            for change in &instance.definition.properties {
                let Property::HitBonus { filter, stat } = change.property else {
                    continue;
                };
                if attack.is_none() && stat != HitStat::DefenseIgnore {
                    continue;
                }
                let is = |ty| attack.is_some_and(|a| a.matches_attack_type(input.alias, ty));
                let matches = match filter {
                    HitFilter::Attacks {
                        basic,
                        skill,
                        ultimate,
                        insert,
                    } => {
                        (ultimate && is(AttackType::Ultimate))
                            || (insert && is(AttackType::Insert))
                            || (attack == Some(AttackType::Direct)
                                && ((basic && input.action == Some(ActionKind::Basic))
                                    || (skill && input.action == Some(ActionKind::Skill))))
                    }
                    HitFilter::Break => attack.is_none(),
                    HitFilter::SuperBreak => matches!(input.kind, HitKind::SuperBreak),
                    HitFilter::Dot => {
                        matches!(input.kind, HitKind::BreakDot) || is(AttackType::Dot)
                    }
                    HitFilter::Elation => is(AttackType::Elation),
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
                let value = operations::ValueContext::Hit(self, hit)
                    .evaluate(source.actor, &change.value)?
                    * f64::from(stacks);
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
