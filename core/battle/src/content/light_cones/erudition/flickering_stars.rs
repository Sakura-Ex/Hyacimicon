//! 星火悄然闪耀。
use crate::light_cones::support::*;

/// @cone 23061
pub(in crate::light_cones) fn track_turn_spending(
    [_, skill_damage, spending_threshold, duration_turns, defense_ignore]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let aura = Window::team(
        "cone.23061.left",
        vec![bonus(Attribute::DefenseIgnore, defense_ignore)],
    )
    .exclusive(LightConeId::FLICKERING_STARS)
    .personal(vec![attacks(false, true, false, false, skill_damage)]);
    let duration_turns = ticks(duration_turns)?;
    let spending_threshold = ticks(spending_threshold)?;
    let refresh = aura.clone();
    Some(aura.bind(vec![watch(E::SkillPointsSpent, move |register| {
        Ok(vec![when(
            all(vec![
                Condition::EventSourceInTeam,
                Condition::IsCharacter {
                    target: EventSource,
                },
                Condition::IsTurnOwner {
                    target: EventSource,
                },
                Condition::TurnRosterSpentAtLeast {
                    amount: spending_threshold,
                },
            ]),
            refresh.grant(register, duration_turns)?,
        )])
    })]))
}
