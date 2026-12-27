//! 拂晓之前。
use crate::light_cones::support::*;

/// @cone 23010
pub(in crate::light_cones) fn prepare_next_follow_up(
    [_, skill_and_ultimate_bonus, follow_up_bonus]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    let dream = move |register: &mut Register<'_>| {
        define(
            register,
            "dream",
            None,
            vec![constant(P::InsertDamageBonus, follow_up_bonus)],
        )
    };
    Some(vec![
        passive(vec![attacks(
            false,
            true,
            true,
            false,
            skill_and_ultimate_bonus,
        )]),
        ConeEffect {
            condition: Some(skill_or_ultimate()),
            ..on(E::ActionEnd, move |register| {
                Ok(vec![activate(dream(register)?, SelfUnit)])
            })
        },
        ConeEffect {
            condition: Some(Condition::AttackIncludesFollowUp),
            ..on(E::AttackCompleted, move |register| {
                Ok(vec![remove(&dream(register)?, SelfUnit)])
            })
        },
    ])
}
