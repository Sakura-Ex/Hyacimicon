//! 当她决定看见。
use crate::light_cones::support::*;

fn ally_ultimate() -> Condition {
    all(vec![cast(Act::Ultimate), allies()])
}

/// @cone 23054
pub(in crate::light_cones) fn grant_good_fortune(
    [_, crit_rate, crit_damage, duration_turns, energy_regeneration, wave_energy]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    let aura = Window::team(
        "cone.23054.left",
        vec![
            bonus(Attribute::CritRate, crit_rate),
            bonus(Attribute::CritDamage, crit_damage),
        ],
    )
    .personal(vec![bonus(Attribute::EnergyRegenRate, energy_regeneration)]);
    let duration_turns = ticks(duration_turns)?;
    let start = aura.begin(duration_turns);
    let refresh = aura.refresh(E::BeforeSkillUse, ally_ultimate(), duration_turns);
    Some(aura.bind(vec![
        start,
        refresh,
        on(E::WaveStart, move |_| Ok(vec![fixed_energy(wave_energy)])),
    ]))
}
