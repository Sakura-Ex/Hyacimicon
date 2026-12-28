//! 灼尽炼狱的新骸。
use crate::light_cones::support::*;

/// @cone 23059
pub(in crate::light_cones) fn grant_energy_and_mark(
    [_, turn_energy, duration_turns, crit_damage, extra_crit_damage]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    const READY: &str = "cone.23059.ready";
    let duration_turns = ticks(duration_turns)?;
    Some(vec![
        on(E::WaveStart, move |_| Ok(vec![put(READY, 1.)])),
        on(E::TurnStart, move |_| {
            Ok(vec![when(
                is(READY, 1.),
                vec![put(READY, 0.), fixed_energy(turn_energy)],
            )])
        }),
        after_targets(kind(Act::Skill), move |register| {
            let id = debuff(
                register,
                "hell",
                StackMode::ReplaceBySource,
                duration_turns,
                None,
                vec![
                    constant(P::CritDamageTaken, crit_damage),
                    constant(P::CritDamageTakenFromSource, extra_crit_damage),
                ],
            )?;
            Ok(vec![activate(id, ContextTarget)])
        }),
    ])
}
