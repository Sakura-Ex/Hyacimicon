//! 同谐光锥。
use crate::light_cones::support::*;

pub mod a_grounded_ascent;
pub mod but_the_battle_isnt_over;
pub mod carve_the_moon_weave_the_clouds;
pub mod dreamville_adventure;
pub mod earthly_escapade;
pub mod flowing_nightglow;
pub mod if_time_were_a_flower;
pub mod past_self_in_mirror;
pub mod planetary_rendezvous;
pub mod shine_bright_like_her;

/// 过往未来。
/// @cone 21025
pub(in crate::light_cones) fn empower_next_ally(
    [damage_bonus, duration_turns]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    Some(vec![next_ally(damage_bonus, ticks(duration_turns)?)])
}

/// 芳华待灼。
/// @cone 21046
pub(in crate::light_cones) fn reward_matching_paths(
    [_, shared_crit_damage]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    Some(vec![on(E::BattleStart, move |register| {
        let id = mode_status(
            register,
            "peers",
            unique(LightConeId::POISED_TO_BLOOM),
            None,
            vec![
                bonus(Attribute::CritDamage, shared_crit_damage),
                constant(P::ExcludeFromInheritance, 1.),
            ],
        )?;
        Ok(vec![team(vec![when(
            Condition::SharesPath {
                target: ContextTarget,
            },
            vec![activate(id, ContextTarget)],
        )])])
    })])
}
