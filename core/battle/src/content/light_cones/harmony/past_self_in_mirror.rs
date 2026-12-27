//! 镜中故我。
use crate::light_cones::support::*;

/// @cone 23019
pub(in crate::light_cones) fn reward_break_effect(
    [_, team_damage, duration_turns, break_threshold, wave_energy]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        timed(
            E::ActionEnd,
            kind(Act::Ultimate),
            "team",
            AllAllies,
            ticks(duration_turns)?,
            vec![constant(P::DamageBonus, team_damage)],
        ),
        effect(
            E::ActionEnd,
            Some(all(vec![
                cast(Act::Ultimate),
                compare(
                    total(Attribute::BreakEffect),
                    Comparison::GreaterEqual,
                    num(break_threshold),
                ),
            ])),
            sp(1.),
        ),
        on(E::WaveStart, move |register| {
            let id = mode_status(
                register,
                "pulse",
                unique(LightConeId::PAST_SELF_IN_MIRROR),
                duration(E::WaveStart, 1),
                vec![],
            )?;
            Ok(vec![when(
                not(grouped(LightConeId::PAST_SELF_IN_MIRROR, SelfUnit)),
                vec![
                    activate(id, TeamAuraRecipients),
                    team_energy(wave_energy, true),
                ],
            )])
        }),
    ])
}
