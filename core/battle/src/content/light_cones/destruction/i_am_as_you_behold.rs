//! 所见即我。
use crate::light_cones::support::*;

/// @cone 23062
pub(in crate::light_cones) fn convert_spent_energy(
    [_, _, damage_per_energy, duration_turns, crit_damage, damage_cap]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    const COST: &str = "cone.23062.paid";
    let aura = Window::team(
        "cone.23062.left",
        vec![bonus(Attribute::CritDamage, crit_damage)],
    )
    .exclusive(LightConeId::I_AM_AS_YOU_BEHOLD);
    let duration_turns = ticks(duration_turns)?;
    let start = aura.begin(duration_turns);
    let refresh = aura.refresh(E::BeforeSkillUse, cast(Act::Ultimate), duration_turns);
    Some(aura.bind(vec![
        start,
        refresh,
        effect(E::ActionStart, kind(Act::Ultimate), put(COST, 0.)),
        effect(
            E::EnergySpent,
            kind(Act::Ultimate),
            add(COST, event_value(EventValue::ResourceAmount)),
        ),
        during(
            Act::Ultimate,
            vec![change(
                P::UltimateDamageBonus,
                cap(scaled(value(COST), damage_per_energy), damage_cap),
            )],
        ),
    ]))
}
