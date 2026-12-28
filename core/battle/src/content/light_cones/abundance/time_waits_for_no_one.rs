//! 时节不居。
use crate::light_cones::support::*;

/// @cone 23013
pub(in crate::light_cones) fn store_healing_for_damage(
    [_, _, damage_per_healing]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    const TOTAL: &str = "cone.23013.total";
    Some(vec![
        effect(
            E::Heal,
            Some(Condition::EventTargetInTeam),
            add(TOTAL, event_value(EventValue::Healing)),
        ),
        watch(E::AttackCompleted, move |_| {
            let hit = Effect::DerivedDamage {
                source: SelfUnit,
                final_formula: FinalFormulaType::ByPureDamage,
                amount: scaled(value(TOTAL), damage_per_healing),
                target: ContextTarget,
            };
            Ok(vec![when(
                all(vec![
                    Condition::EventSourceInTeam,
                    compare(value(TOTAL), Comparison::Greater, num(0.)),
                ]),
                vec![random_hit(vec![once(
                    LightConeId::TIME_WAITS_FOR_NO_ONE,
                    LimitScope::OwnerTurn,
                    vec![hit, put(TOTAL, 0.)],
                )])],
            )])
        }),
    ])
}
