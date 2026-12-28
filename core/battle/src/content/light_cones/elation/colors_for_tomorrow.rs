//! 献给明日的色彩。
use crate::light_cones::support::*;

/// @cone 23055
pub(in crate::light_cones) fn heal_and_expose(
    [_, restored_energy, duration_turns, vulnerability, healing_ratio]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    Some(vec![on(E::BeforeSkillUse, move |register| {
        let id = debuff(
            register,
            "vulnerable",
            StackMode::ReplaceBySource,
            duration_turns,
            None,
            vec![vuln(vulnerability)],
        )?;
        Ok(vec![when(
            all(vec![
                cast(Act::Elation),
                Condition::Audience {
                    audience: SkillAudience::Team,
                },
            ]),
            vec![
                activate(id, AllEnemies),
                fixed_energy(restored_energy),
                Effect::Heal {
                    scale: Scale::Defense,
                    ratio: healing_ratio,
                    flat: 0.,
                    target: AllAllies,
                },
            ],
        )])
    })])
}
