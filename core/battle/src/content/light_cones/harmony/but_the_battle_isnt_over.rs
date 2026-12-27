//! 但战斗还未结束。
use crate::light_cones::support::*;

/// @cone 23003
pub(in crate::light_cones) fn relay_skill_and_restore_points(
    [_, ally_damage, duration_turns]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    const LOCK: &str = "cone.23003.lock";
    Some(vec![
        next_ally(ally_damage, ticks(duration_turns)?),
        on(E::ActionEnd, move |_| {
            Ok(vec![when(
                cast(Act::Ultimate),
                vec![either(
                    is(LOCK, 1.),
                    vec![put(LOCK, 0.)],
                    vec![when(allies(), vec![put(LOCK, 1.), sp(1.)])],
                )],
            )])
        }),
    ])
}
