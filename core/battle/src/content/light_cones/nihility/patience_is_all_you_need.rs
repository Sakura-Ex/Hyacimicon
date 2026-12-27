//! 只需等待。
use crate::light_cones::support::*;

/// @cone 23006
pub(in crate::light_cones) fn stack_speed_and_erode(
    [erode_ratio, _, speed_per_stack, stack_limit, duration_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let life = duration(E::NormalTurnStartEnd, ticks(duration_turns)?);
    Some(vec![
        listen(
            E::AttackCompleted,
            None,
            layered(
                ticks(stack_limit)?,
                None,
                vec![constant(P::SpeedAddedRatio, speed_per_stack)],
            ),
        ),
        on(E::Hit, move |register| {
            let id = negative(
                register,
                "erode",
                unique(23006),
                1,
                life,
                Some(1.),
                vec![constant(P::Dot(Element::Thunder), erode_ratio)],
            )?;
            Ok(vec![when(
                all(vec![hostile(), not(grouped(23006, EventTarget))]),
                vec![activate(id, EventTarget)],
            )])
        }),
    ])
}
