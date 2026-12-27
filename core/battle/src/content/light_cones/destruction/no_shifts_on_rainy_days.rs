//! 雨天请勿排班。
use crate::light_cones::support::*;

/// @cone 23066
pub(in crate::light_cones) fn combine_snacks_and_drinks(
    [_, attack_ratio, defense_ignore, extra_ignore, _]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let drink = move |event, condition| {
        timed(
            event,
            condition,
            "drink",
            SelfUnit,
            3,
            vec![
                pierce(HitFilter::BasicOrUltimate, defense_ignore),
                hit_change(
                    HitFilter::BasicOrUltimate,
                    HitCondition::AttackerGroup(group(LightConeId::NO_SHIFTS_ON_RAINY_DAYS)),
                    HitStat::DefenseIgnore,
                    extra_ignore,
                ),
            ],
        )
    };
    Some(vec![
        drink(E::BattleStart, None),
        drink(E::BeforeSkillUse, kind(Act::Ultimate)),
        on(E::BeforeSkillUse, move |register| {
            let id = mode_status(
                register,
                "snack",
                unique(LightConeId::NO_SHIFTS_ON_RAINY_DAYS),
                turns(2),
                vec![constant(P::AttackAddedRatio, attack_ratio)],
            )?;
            Ok(vec![when(cast(Act::Basic), vec![activate(id, SelfUnit)])])
        }),
    ])
}
