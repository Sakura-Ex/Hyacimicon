//! 忍法帖•缭乱破魔。
use crate::light_cones::support::*;

/// @cone 23033
pub(in crate::light_cones) fn advance_after_basics(
    [_, starting_energy, action_advance]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    const LEFT: &str = "cone.23033.left";
    Some(vec![
        opening(ConeTask::Immediate(energy(starting_energy))),
        effect(E::ActionEnd, kind(Act::Ultimate), put(LEFT, 2.)),
        on(E::ActionEnd, move |_| {
            Ok(vec![when(
                all(vec![
                    cast(Act::Basic),
                    compare(value(LEFT), Comparison::Greater, num(0.)),
                ]),
                vec![
                    add(LEFT, num(-1.)),
                    when(
                        is(LEFT, 0.),
                        vec![Effect::AdvanceByTurn {
                            fraction: action_advance,
                            target: SelfUnit,
                        }],
                    ),
                ],
            )])
        }),
    ])
}
