//! 逐目标计算命中属性。定时持续伤害和引爆只取增伤，保留施加时的攻击面板。
use crate::engine::*;
use crate::modifiers::{HitFilter, HitStat};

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
            for change in &instance.definition.properties {
                let Property::HitBonus { filter, stat } = change.property else {
                    continue;
                };
                let is = |ty| kind.matches_attack_type(alias, ty);
                let matches = match filter {
                    HitFilter::Attacks {
                        basic,
                        skill,
                        ultimate,
                        insert,
                    } => {
                        (ultimate && is(AttackType::Ultimate))
                            || (insert && is(AttackType::Insert))
                            || (kind == AttackType::Direct
                                && ((basic && action == Some(ActionKind::Basic))
                                    || (skill && action == Some(ActionKind::Skill))))
                    }
                    HitFilter::Dot => is(AttackType::Dot),
                    HitFilter::Elation => is(AttackType::Elation),
                    HitFilter::Element(required) => element == Some(required),
                    HitFilter::Assist => action.is_some() && self.casting_assist(),
                    HitFilter::Any => true,
                };
                if !matches {
                    continue;
                }
                let stacks = instance.state.stacks;
                let value =
                    self.hit_value(actor, victim, stacks, &change.value)? * f64::from(stacks);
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
