//! 生命当付之一炬。
use crate::light_cones::support::*;

/// @cone 23041
pub(in crate::light_cones) fn reward_skill_and_ultimate(
    [_, defense_reduction, damage_bonus, duration_turns, restored_energy]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    Some(vec![
        passive(vec![hit_change(
            HitFilter::Any,
            Expression::Hit {
                field: HitValue::WeaknessByAttacker,
            },
            HitStat::Damage,
            damage_bonus,
        )]),
        effect(E::TurnStart, None, energy(restored_energy)),
        on(E::BeforeAttackHit, move |register| {
            let id = debuff(
                register,
                "sear",
                unique(LightConeId::LIFE_SHOULD_BE_CAST_TO_FLAMES),
                duration_turns,
                None,
                vec![defense_down(defense_reduction)],
            )?;
            Ok(vec![activate(id, EventTarget)])
        }),
    ])
}
