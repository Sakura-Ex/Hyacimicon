//! 不息的演算。
use crate::light_cones::support::*;

/// @cone 24004
pub(in crate::light_cones) fn count_attack_targets(
    [_, attack_per_target, target_threshold, speed_ratio, duration_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        listen(
            BattleEvent::AttackCompleted,
            at_least(1.),
            ConeTask::Status {
                local: "targets",
                target: Target::SelfUnit,
                stacks: targets(),
                definition: ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: u32::MAX,
                    lifetime: duration(BattleEvent::AttackCompleted, 1),
                    properties: vec![constant(Property::AttackAddedRatio, attack_per_target)],
                },
            },
        ),
        listen(
            BattleEvent::AttackCompleted,
            at_least(target_threshold),
            status(
                "speed",
                Target::SelfUnit,
                duration(BattleEvent::TurnEnd, ticks(duration_turns)?),
                constant(Property::SpeedAddedRatio, speed_ratio),
            ),
        ),
    ])
}
