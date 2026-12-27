//! 于夜色中。
use crate::light_cones::support::*;

/// @cone 23001
pub(in crate::light_cones) fn speed_bonuses(
    [_, speed_per_stack, basic_and_skill_damage, ultimate_crit_damage, stack_limit]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let step = speed_per_stack;
    let steps = HitCondition::SpeedSteps {
        base: 100,
        step: std::num::NonZeroU16::new(u16::try_from(ticks(step)?).ok()?)?,
        cap: count(stack_limit)?,
    };
    Some(vec![listen(
        E::BattleStart,
        None,
        status_group(
            "hit_bonus",
            SelfUnit,
            None,
            vec![
                hit_change(
                    HitFilter::BasicOrSkill,
                    steps,
                    HitStat::Damage,
                    basic_and_skill_damage,
                ),
                hit_change(
                    HitFilter::Ultimate,
                    steps,
                    HitStat::CritDamage,
                    ultimate_crit_damage,
                ),
            ],
        ),
    )])
}
