//! 当一颗星照亮夜空。
use crate::light_cones::support::*;

/// @cone 23060
pub(in crate::light_cones) fn stack_assist_damage(
    [_, restored_energy, stack_limit, assist_per_stack, ultimate_threshold, ultimate_per_stack, defense_ignore]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        passive(vec![bonus(Attribute::DefenseIgnore, defense_ignore)]),
        effect(
            E::BeforeSkillUse,
            Some(Condition::AssistSkill),
            energy(restored_energy),
        ),
        listen(
            E::BeforeSkillUse,
            Some(Condition::AssistSkill),
            layered(
                ticks(stack_limit)?,
                turns(2),
                vec![
                    hit_change(
                        HitFilter::Assist,
                        HitCondition::Always,
                        HitStat::Damage,
                        assist_per_stack,
                    ),
                    hit_change(
                        HitFilter::Ultimate,
                        HitCondition::StacksAtLeast(ticks(ultimate_threshold)?),
                        HitStat::Damage,
                        ultimate_per_stack,
                    ),
                ],
            ),
        ),
    ])
}
