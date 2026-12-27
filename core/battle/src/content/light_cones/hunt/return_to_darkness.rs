//! 重返幽冥。
use crate::light_cones::support::*;

/// @cone 21031
pub(in crate::light_cones) fn dispel_on_crit(
    [_, dispel_chance]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    const DONE: &str = "cone.21031.done";
    Some(vec![
        effect(E::AttackStart, None, put(DONE, 0.)),
        effect(
            E::Hit,
            Some(all(vec![
                hostile(),
                flag(EventFlag::Critical),
                is(DONE, 0.),
            ])),
            Effect::DynamicChance {
                probability: num(dispel_chance),
                effects: vec![
                    put(DONE, 1.),
                    Effect::DispelLatest {
                        kind: StatusKind::Buff,
                        target: EventTarget,
                    },
                ],
            },
        ),
    ])
}
