//! 棺的回响。
use crate::light_cones::support::*;

/// @cone 23008
pub(in crate::light_cones) fn reward_targets_and_ultimate(
    [_, team_speed, restored_energy, target_limit]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        listen(
            BattleEvent::AttackCompleted,
            None,
            target_energy(target_limit, restored_energy),
        ),
        listen(
            BattleEvent::ActionEnd,
            kind(ActionKind::Ultimate),
            status(
                "team_speed",
                Target::AllAllies,
                duration(BattleEvent::TurnEnd, 1),
                constant(Property::Bonus(Attribute::Speed), team_speed),
            ),
        ),
    ])
}
