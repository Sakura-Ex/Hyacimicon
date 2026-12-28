//! 惊魂夜。
use crate::light_cones::support::*;

/// @cone 23017
pub(in crate::light_cones) fn heal_and_stack_attack(
    [_, healing_ratio, attack_per_stack, stack_limit, buff_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let selection = TargetSelection {
        order: TargetOrder::LowestHpRatio,
        count: Some(1),
        ..TargetSelection::new(TargetSide::Friendly)
    };
    let mut task = layered(
        ticks(stack_limit)?,
        turns(ticks(buff_turns)?),
        vec![constant(P::AttackAddedRatio, attack_per_stack)],
    );
    if let ConeTask::Status { target, .. } = &mut task {
        *target = EventTarget;
    }
    Some(vec![
        watch(E::BeforeSkillUse, move |_| {
            Ok(vec![when(
                all(vec![cast(Act::Ultimate), Condition::EventSourceInTeam]),
                vec![Effect::WithTargets {
                    selection,
                    effects: vec![heal_target(healing_ratio, false)],
                }],
            )])
        }),
        listen(E::Heal, Some(Condition::EventTargetInTeam), task),
    ])
}
