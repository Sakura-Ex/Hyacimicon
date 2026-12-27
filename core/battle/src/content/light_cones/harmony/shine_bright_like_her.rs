//! 闪亮如她。
use crate::light_cones::support::*;

/// @cone 23067
pub(in crate::light_cones) fn advance_and_empower_team(
    [_, action_advance, crit_damage, duration_turns]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let aura = Window::team(
        "cone.23067.left",
        vec![bonus(Attribute::CritDamage, crit_damage)],
    );
    let refresh = aura.refresh(E::ActionEnd, cast(Act::Ultimate), ticks(duration_turns)?);
    Some(aura.bind(vec![
        effect(
            E::ActionEnd,
            kind(Act::Ultimate),
            Effect::AdvanceByTurn {
                fraction: action_advance,
                target: AllAllies,
            },
        ),
        refresh,
    ]))
}
