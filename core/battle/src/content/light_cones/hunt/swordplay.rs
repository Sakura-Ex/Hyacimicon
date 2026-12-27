//! 论剑。
use crate::light_cones::support::*;

/// @cone 21010
pub(in crate::light_cones) fn track_duel_target(
    [damage_per_stack, stack_limit]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    const LAST: &str = "cone.21010.target";
    let stack_limit = ticks(stack_limit)?;
    let rule = move |register: &mut Register<'_>| {
        layers(
            register,
            "duel",
            stack_limit,
            None,
            vec![constant(P::DamageBonus, damage_per_stack)],
        )
    };
    Some(vec![
        on(E::BeforeDamage, move |register| {
            let id = rule(register)?;
            let current = Expression::Instance {
                target: EventTarget,
            };
            Ok(vec![when(
                all(vec![
                    direct(),
                    compare(value(LAST), Comparison::NotEqual, current.clone()),
                ]),
                vec![remove(&id, SelfUnit), save(LAST, current)],
            )])
        }),
        ConeEffect {
            condition: Some(direct()),
            ..on(E::Hit, move |register| {
                Ok(vec![activate(rule(register)?, SelfUnit)])
            })
        },
    ])
}
