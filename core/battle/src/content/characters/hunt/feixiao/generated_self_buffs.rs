//! 星魂解锁的自身增益。
use crate::content::{
    characters::support::{change, grant},
    prelude::*,
};
use crate::modifiers::{Lifetime, ModifierDefinition, Property, StackMode, TickUnit};

/// 已解锁时登记自身增益，重复施加时刷新持有者的剩余回合。
pub(super) fn register_speed(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
) -> Result<(), String> {
    if b.eidolons < 4 {
        return Ok(());
    }
    scene
        .register_modifier(
            super::generated_keys::SPEED.name(),
            ModifierDefinition {
                properties: vec![change(Property::SpeedAddedRatio, 0.08)],
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
            },
            None,
        )
        .map_err(|id| format!("conflicting modifier {id}"))
}
/// 已解锁时提供一次施加效果，供原技能按命中顺序插入。
pub(super) fn apply_speed(b: &CharacterBuild) -> Option<Effect> {
    (b.eidolons >= 4).then(|| grant(super::generated_keys::SPEED, Target::SelfUnit))
}
