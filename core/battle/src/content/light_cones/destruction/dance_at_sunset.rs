//! 落日时起舞。
use crate::light_cones::support::*;

/// @cone 23030
pub(in crate::light_cones) fn stack_follow_up_damage(
    [_, stack_limit, stacked_damage, taunt_ratio]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        listen(
            BattleEvent::BattleStart,
            None,
            status(
                "taunt",
                Target::SelfUnit,
                None,
                constant(Property::TauntRatio, taunt_ratio),
            ),
        ),
        listen(
            BattleEvent::ActionEnd,
            kind(ActionKind::Ultimate),
            layered(
                ticks(stack_limit)?,
                duration(BattleEvent::TurnEnd, 2),
                vec![constant(Property::InsertDamageBonus, stacked_damage)],
            ),
        ),
    ])
}
