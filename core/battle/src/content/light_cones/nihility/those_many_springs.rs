//! 那无数个春天。
use crate::light_cones::support::*;

/// @cone 23029
pub(in crate::light_cones) fn upgrade_unarmored(
    [_, base_chance, base_vulnerability, duration_turns, upgrade_chance, extra_vulnerability]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    Some(vec![on(E::AttackCompleted, move |register| {
        let mode = StackMode::ReplaceBySource;
        let weak = debuff(
            register,
            "unarmored",
            mode,
            duration_turns,
            Some(base_chance),
            vec![vuln(base_vulnerability)],
        )?;
        let strong = debuff(
            register,
            "cornered",
            mode,
            duration_turns,
            Some(upgrade_chance),
            vec![vuln(base_vulnerability + extra_vulnerability)],
        )?;
        Ok(vec![
            when(
                active_skill(),
                vec![each_hit(vec![when(
                    missing(&strong, ContextTarget),
                    vec![activate(weak.clone(), ContextTarget)],
                )])],
            ),
            each_hit(vec![when(
                all(vec![
                    missing(&strong, ContextTarget),
                    has(&weak, ContextTarget),
                    own_dot(ContextTarget),
                ]),
                vec![
                    activate(strong.clone(), ContextTarget),
                    when(
                        has(&strong, ContextTarget),
                        vec![remove(&weak, ContextTarget)],
                    ),
                ],
            )]),
        ])
    })])
}
