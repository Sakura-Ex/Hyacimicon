//! 溯忆。
use crate::light_cones::support::*;

/// @cone 20022
pub(in crate::light_cones) fn stack_memories(
    [damage_per_stack, stack_limit]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    let rule = move |register: &mut Register<'_>| {
        layers(
            register,
            "memory",
            stack_limit,
            None,
            separate(vec![constant(P::DamageBonus, damage_per_stack)]),
        )
    };
    Some(vec![
        sprite_event(E::TurnStart, move |register| Ok(both(rule(register)?))),
        sprite_event(E::MemospriteExit, move |register| {
            Ok(vec![revoke(rule(register)?)])
        }),
    ])
}
