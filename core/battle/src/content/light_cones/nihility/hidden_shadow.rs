//! 匿影。
use crate::light_cones::support::*;

/// @cone 20018
pub(in crate::light_cones) fn empower_next_basic(
    [damage_ratio]: [f64; 1],
) -> Option<Vec<ConeEffect>> {
    const READY: &str = "cone.20018.ready";
    Some(vec![
        effect(E::ActionEnd, kind(Act::Skill), put(READY, 1.)),
        effect(
            E::AttackCompleted,
            Some(all(vec![cast(Act::Basic), is(READY, 1.)])),
            random_hit(vec![extra(SelfUnit, damage_ratio, num(0.), ContextTarget)]),
        ),
        effect(E::ActionEnd, kind(Act::Basic), put(READY, 0.)),
    ])
}
