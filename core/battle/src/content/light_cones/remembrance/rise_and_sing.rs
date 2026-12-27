//! 你将起身歌唱。
use crate::light_cones::support::*;

/// @cone 23063
pub(in crate::light_cones) fn grant_team_speed(
    [_, action_advance, speed_ratio, duration_turns]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let aura = Window::team(
        "cone.23063.left",
        vec![constant(P::SpeedAddedRatio, speed_ratio)],
    );
    let start = aura.begin(ticks(duration_turns)?);
    Some(aura.bind(vec![
        start,
        opening(ConeTask::Immediate(Effect::Advance {
            fraction: action_advance,
            target: SelfUnit,
        })),
        effect(E::ActionEnd, kind(Act::Ultimate), sp(1.)),
    ]))
}
