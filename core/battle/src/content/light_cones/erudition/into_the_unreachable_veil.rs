//! 向着不可追问处。
use crate::light_cones::support::*;

/// @cone 23037
pub(in crate::light_cones) fn refund_points_after_ultimate(
    [_, _, energy_threshold, damage_bonus, buff_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    const COST: &str = "cone.23037.spent";
    Some(vec![
        effect(E::ActionStart, kind(Act::Ultimate), put(COST, 0.)),
        effect(
            E::EnergySpent,
            kind(Act::Ultimate),
            add(COST, event_value(EventValue::ResourceAmount)),
        ),
        timed(
            E::BeforeSkillUse,
            kind(Act::Ultimate),
            "bonus",
            SelfUnit,
            ticks(buff_turns)?,
            vec![constant(
                P::DamageBonusForAttacks {
                    basic: false,
                    skill: true,
                    ultimate: true,
                    insert: false,
                },
                damage_bonus,
            )],
        ),
        effect(
            E::ActionEnd,
            Some(all(vec![
                cast(Act::Ultimate),
                compare(value(COST), Comparison::GreaterEqual, num(energy_threshold)),
            ])),
            sp(1.),
        ),
    ])
}
