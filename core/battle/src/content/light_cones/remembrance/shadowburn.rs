//! 焚影。
use crate::light_cones::support::*;

/// @cone 20021
pub(in crate::light_cones) fn reward_first_summon(
    [skill_points, restored_energy]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    const FIRST: &str = "cone.20021.summoned";
    Some(vec![sprite_event(E::MemospriteEnter, move |_| {
        Ok(vec![when(
            is(FIRST, 0.),
            vec![put(FIRST, 1.), sp(skill_points), energy(restored_energy)],
        )])
    })])
}
