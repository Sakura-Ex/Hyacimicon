//! 银河沦陷日。
use crate::light_cones::support::*;

/// @cone 21040
pub(in crate::light_cones) fn reward_matching_weaknesses(
    [_, crit_damage, duration_turns]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    const COUNT: &str = "cone.21040.targets";
    let duration_turns = ticks(duration_turns)?;
    Some(vec![on(E::AttackCompleted, move |register| {
        let id = define(
            register,
            "stars",
            turns(duration_turns),
            vec![bonus(Attribute::CritDamage, crit_damage)],
        )?;
        Ok(vec![
            put(COUNT, 0.),
            each_hit(vec![when(
                Condition::MatchesSourceWeakness {
                    target: ContextTarget,
                },
                vec![add(COUNT, num(1.))],
            )]),
            when(
                compare(value(COUNT), Comparison::GreaterEqual, num(2.)),
                vec![activate(id, SelfUnit)],
            ),
        ])
    })])
}
