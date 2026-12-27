//! 我将，巡征追猎。
use crate::light_cones::support::*;

/// @cone 23031
pub(in crate::light_cones) fn spend_hunt_stacks(
    [_, ignore_per_stack, stack_limit]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    const AMOUNT: &str = "cone.23031.layers";
    const ADDED: &str = "cone.23031.added";
    let max = ticks(stack_limit)?;
    let rule = move |register: &mut Register<'_>| {
        register(
            "stream",
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: max,
                lifetime: None,
                properties: vec![pierce(HitFilter::Ultimate, ignore_per_stack)],
            },
            None,
        )
    };
    Some(vec![
        effect(E::AttackStart, None, put(ADDED, 0.)),
        on(E::BeforeDamage, move |register| {
            let id = rule(register)?;
            Ok(vec![when(
                all(vec![hit(AttackType::Insert), is(ADDED, 0.)]),
                vec![
                    put(ADDED, 1.),
                    add_stacks(id.clone(), SelfUnit, sum(stacks(&id, SelfUnit), num(1.))),
                ],
            )])
        }),
        on(E::TurnEnd, move |register| {
            let id = rule(register)?;
            Ok(vec![
                save(AMOUNT, stacks(&id, SelfUnit)),
                either(
                    compare(value(AMOUNT), Comparison::Greater, num(1.)),
                    vec![add_stacks(
                        id.clone(),
                        SelfUnit,
                        diff(value(AMOUNT), num(1.)),
                    )],
                    vec![remove(&id, SelfUnit)],
                ),
            ])
        }),
    ])
}
