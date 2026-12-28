//! 花花世界迷人眼。
use crate::light_cones::support::*;

/// @cone 23053
pub(in crate::light_cones) fn expand_skill_point_limit(
    [_, points_per_ally, max_extra_points, elation_bonus, stack_limit, ignore_per_stack, spending_threshold]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    const SPENT: &str = "cone.23053.spent";
    let stack_limit = ticks(stack_limit)?;
    let capacity = move |amount| Effect::SkillPointCapacity {
        group: group(LightConeId::DAZZLED_BY_A_FLOWERY_WORLD),
        amount,
    };
    let expand = move |_: &mut Register<'_>| {
        Ok(vec![capacity(cap(
            scaled(elation_count(), points_per_ally),
            max_extra_points,
        ))])
    };
    let rule = move |register: &mut Register<'_>| {
        mode_status(
            register,
            "stream",
            unique(LightConeId::DAZZLED_BY_A_FLOWERY_WORLD),
            None,
            vec![
                bonus(Attribute::Elation, elation_bonus),
                constant(P::ExcludeFromInheritance, 1.),
            ],
        )
    };
    Some(vec![
        ConeEffect {
            priority: -80,
            ..on(E::BattleStart, expand)
        },
        on(E::Revive, expand),
        on(E::Death, move |register| {
            Ok(vec![capacity(num(0.)), revoke(rule(register)?)])
        }),
        watch(E::TurnStart, move |_| Ok(vec![put(SPENT, 0.)])),
        on(E::SkillPointsSpent, move |register| {
            let id = layers(
                register,
                "crowd",
                stack_limit,
                None,
                vec![pierce(HitFilter::Elation, ignore_per_stack)],
            )?;
            let paid = event_value(EventValue::ResourceAmount);
            Ok(vec![
                add_stacks(id, SelfUnit, paid.clone()),
                add(SPENT, paid),
                when(
                    compare(
                        value(SPENT),
                        Comparison::GreaterEqual,
                        num(spending_threshold),
                    ),
                    vec![activate(rule(register)?, TeamAuraRecipients)],
                ),
            ])
        }),
        watch(E::MemospriteEnter, move |register| {
            let id = rule(register)?;
            Ok(vec![when(
                all(vec![Condition::EventTargetInTeam, has(&id, SelfUnit)]),
                vec![activate(id, EventTarget)],
            )])
        }),
    ])
}
