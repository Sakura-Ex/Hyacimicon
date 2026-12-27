//! 她已闭上双眼。
use crate::light_cones::support::*;

/// @cone 23011
pub(in crate::light_cones) fn heal_each_wave(
    [_, team_damage, lost_hp_healing, _, buff_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let buff_turns = ticks(buff_turns)?;
    Some(vec![
        ConeEffect {
            priority: -80,
            ..on(E::WaveStart, move |_| {
                Ok(vec![team_heal(lost_hp_healing, true)])
            })
        },
        on(E::HpLost, move |register| {
            let id = define(
                register,
                "team_damage",
                turns(buff_turns),
                vec![constant(P::DamageBonus, team_damage)],
            )?;
            Ok(vec![once(
                LightConeId::SHE_ALREADY_SHUT_HER_EYES,
                LimitScope::UntilTurnEnd,
                vec![activate(id, AllAllies)],
            )])
        }),
    ])
}
