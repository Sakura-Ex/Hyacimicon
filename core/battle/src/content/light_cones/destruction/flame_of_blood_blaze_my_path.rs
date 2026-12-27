//! 血火啊，燃烧前路。
use crate::light_cones::support::*;

/// @cone 23039
pub(in crate::light_cones) fn consume_hp_for_damage(
    [_, hp_cost_ratio, damage_bonus, hp_threshold, extra_damage, _]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    const PAYING: &str = "cone.23039.paying";
    Some(vec![
        on(E::BeforeSkillUse, move |register| {
            let main = define(
                register,
                "blood",
                duration(E::ActionEnd, 1),
                vec![constant(P::DamageBonus, damage_bonus)],
            )?;
            Ok(vec![when(
                any(vec![cast(Act::Skill), cast(Act::Ultimate)]),
                vec![
                    put(PAYING, 1.),
                    Effect::ConsumeHp {
                        cost: HpCost::Max {
                            ratio: hp_cost_ratio,
                        },
                        minimum_hp: 1.,
                        target: SelfUnit,
                    },
                    put(PAYING, 0.),
                    activate(main, SelfUnit),
                ],
            )])
        }),
        on(E::HpConsumed, move |register| {
            let id = define(
                register,
                "bonus",
                duration(E::ActionEnd, 1),
                vec![constant(P::DamageBonus, extra_damage)],
            )?;
            Ok(vec![when(
                all(vec![
                    is(PAYING, 1.),
                    compare(
                        event_value(EventValue::HpConsumed),
                        Comparison::Greater,
                        num(hp_threshold),
                    ),
                ]),
                vec![activate(id, SelfUnit)],
            )])
        }),
    ])
}
