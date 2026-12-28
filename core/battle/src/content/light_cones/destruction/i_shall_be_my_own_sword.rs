//! 此身为剑。
use crate::light_cones::support::*;

/// @cone 23014
pub(in crate::light_cones) fn stack_eclipse(
    [_, stack_limit, damage_per_stack, defense_ignore]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    let rule = move |register: &mut Register<'_>| {
        layers(
            register,
            "eclipse",
            stack_limit,
            None,
            vec![
                constant(P::DamageBonus, damage_per_stack),
                hit_change(
                    HitFilter::Any,
                    hit_count_at_least(HitValue::Stacks, stack_limit),
                    HitStat::DefenseIgnore,
                    defense_ignore / f64::from(stack_limit),
                ),
            ],
        )
    };
    let gain = move |register: &mut Register<'_>| {
        Ok(vec![when(
            all(vec![
                Condition::EventTargetInTeam,
                not(flag(EventFlag::TargetIsSelf)),
            ]),
            vec![activate(rule(register)?, SelfUnit)],
        )])
    };
    Some(vec![
        watch(E::UnitAttacked, gain),
        watch(E::HpConsumed, gain),
        on(E::AttackCompleted, move |register| {
            Ok(vec![remove(&rule(register)?, SelfUnit)])
        }),
    ])
}
