//! 如果时间是一朵花。
use crate::light_cones::support::*;

/// @cone 23038
pub(in crate::light_cones) fn refresh_omen(
    [_, follow_up_energy, duration_turns, crit_damage, starting_energy, opening_turns]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    let aura = Window::team(
        "cone.23038.left",
        vec![bonus(Attribute::CritDamage, crit_damage)],
    );
    let enter = aura.begin(ticks(opening_turns)?);
    let refresh = aura.refresh(
        E::AttackCompleted,
        Condition::AttackIncludesFollowUp,
        ticks(duration_turns)?,
    );
    Some(aura.bind(vec![
        opening(ConeTask::Immediate(energy(starting_energy))),
        enter,
        effect(
            E::AttackCompleted,
            Some(Condition::AttackIncludesFollowUp),
            energy(follow_up_energy),
        ),
        refresh,
    ]))
}
