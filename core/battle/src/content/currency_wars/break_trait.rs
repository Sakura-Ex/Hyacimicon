//! 第二赛季击破羁绊。

use crate::{
    content::characters::support::{change, grant},
    content::prelude::*,
    modifiers::{ModifierDefinition, Property, StackMode},
};

const MULTI: ModifierKey = ModifierKey::new("cw.break.multi_toughness");

fn members(scene: &mut Scenario, team: &Team, damage: f64, speed: f64) -> Result<(), String> {
    const MEMBER: ModifierKey = ModifierKey::new("cw.break.member");
    let mechanics = &mut scene.mechanics;
    let mut standard = false;
    for (&owner, traits) in &team.input.member_traits {
        if !traits.contains(&200502) {
            continue;
        }
        let unit = &mut scene.allies[owner.index()];
        if unit.stats.speed > 0. {
            let base = *mechanics
                .base_speed
                .entry(owner)
                .or_insert(unit.stats.speed);
            unit.stats.speed += base * speed;
        }
        if let Some(panel) = mechanics.currency_wars.get_mut(owner.index()) {
            panel.break_bonus += damage;
        } else {
            if !standard {
                mechanics
                    .register_modifier(
                        MEMBER.name(),
                        ModifierDefinition {
                            properties: vec![change(Property::BreakDamageBonus, damage)],
                            lifetime: None,
                            stack_mode: StackMode::ReplaceBySource,
                            max_stacks: 1,
                        },
                        None,
                    )
                    .map_err(|id| format!("conflicting break modifier {id}"))?;
                standard = true;
            }
            mechanics.register_trigger_at(
                priority::EnterBattle::StageBuff as i32,
                Trigger::new(
                    owner,
                    BattleEvent::BattleStart,
                    vec![grant(MEMBER, Target::SelfUnit)],
                ),
            );
        }
    }
    Ok(())
}

/// 按激活档位给敌人登记多重韧性，成员加成使用阵容显式提供的归属。
pub(crate) fn install(scene: &mut Scenario, team: &Team) -> Result<(), String> {
    let threshold = scene
        .mechanics
        .trait_status
        .iter()
        .find(|entry| entry.id == Some(200502))
        .map_or(0, |entry| entry.active_threshold);
    let (ratio, damage, speed) = match threshold {
        0 => return Ok(()),
        2 => (0.60, 0.20, 0.10),
        4 => (0.52, 0.40, 0.20),
        6 => (0.44, 0.60, 0.30),
        8 => (0.36, 1.00, 0.50),
        _ => return Err(format!("invalid break threshold {threshold}")),
    };
    members(scene, team, damage, speed)?;
    scene
        .mechanics
        .register_modifier(
            MULTI.name(),
            ModifierDefinition {
                properties: vec![
                    change(Property::MultiToughnessRatio, ratio),
                    change(Property::MultiToughnessCount, 99.),
                    change(Property::MultiToughnessIncrement, 1.3),
                    change(Property::MultiToughnessMaxRatio, 4.),
                ],
                lifetime: None,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
            },
            None,
        )
        .map_err(|id| format!("conflicting break modifier {id}"))?;
    let initial = scene.mechanics.queue_capacity.unwrap_or(usize::MAX);
    for (wave, enemies) in scene.waves.iter().enumerate() {
        for (slot, enemy) in enemies.iter().enumerate() {
            let entry = if wave == 0 && slot < initial {
                BattleEvent::BattleStart
            } else {
                BattleEvent::EnemyEntered
            };
            for event in [entry, BattleEvent::EnemyPhaseChanged] {
                let mut trigger =
                    Trigger::new(enemy.id, event, vec![grant(MULTI, Target::SelfUnit)]);
                if event != BattleEvent::BattleStart {
                    trigger.subject = Some(enemy.id.into());
                }
                scene
                    .mechanics
                    .register_trigger_at(priority::EnterBattle::StageBuff as i32, trigger);
            }
        }
    }
    Ok(())
}
