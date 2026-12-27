//! 理想燃烧的地狱。
use crate::light_cones::support::*;

/// @cone 23046
pub(in crate::light_cones) fn reward_skill_points(
    [_, point_threshold, attack_ratio, attack_per_skill, stack_limit]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        listen(
            E::WaveStart,
            Some(compare(
                field(FieldValue::SkillPointCap),
                Comparison::GreaterEqual,
                num(point_threshold),
            )),
            status(
                "initial",
                SelfUnit,
                None,
                constant(P::AttackAddedRatio, attack_ratio),
            ),
        ),
        listen(
            E::ActionEnd,
            kind(Act::Skill),
            layered(
                ticks(stack_limit)?,
                None,
                vec![constant(P::AttackAddedRatio, attack_per_skill)],
            ),
        ),
    ])
}
