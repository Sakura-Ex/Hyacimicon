//! 克拉拉 110702 的前后台分派、共用改造与史瓦罗组装。
use super::clara_back;
use crate::content::prelude::*;
use crate::expression::Expression;
use crate::modifiers::{ModifierDefinition, Property, PropertyChange, StackMode};

/// 先安装对应站位的动作，再按实际改造次数累加增幅并安装机兵。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    svarog: &SvarogBuild,
) -> Result<(), String> {
    svarog.validate()?;
    match scene.row() {
        BattleRow::Front => super::clara_front::install(scene, input, svarog)?,
        BattleRow::Back => clara_back::install(scene, input, svarog)?,
    }
    // 4.8 前台 1107029901–03、后台 1107029801–03 均按改造次数叠加伤害增幅。
    scene.add_damage_bonus(0.06 * svarog.enhancements.len() as f64)?;
    let upgrades = svarog.enhancements.iter().filter(|&&id| id == 4001).count();
    let strength = 0.1 * upgrades as f64;
    scene.add_front_strength(strength);
    scene.add_back_strength(strength);
    if svarog.has(1004) {
        let owner = scene.owner().to_owned();
        const ELITE: ModifierKey = ModifierKey::new("clara.elite");
        let id = format!("{}/{owner}", ELITE.name());
        scene
            .register_modifier(
                &id,
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties: vec![PropertyChange {
                        property: Property::DamageBonusAgainstElite,
                        value: Expression::Constant {
                            value: if svarog.has(5001) { 6. } else { 0.6 },
                        },
                    }],
                },
                None,
            )
            .map_err(|id| format!("conflicting Clara modifier {id}"))?;
        scene.add_trigger_at(
            priority::EnterBattle::CharacterBuff as i32,
            Trigger {
                uses: 1,
                ..Trigger::new(
                    owner,
                    BattleEvent::BattleStart,
                    vec![Effect::AddModifier {
                        id,
                        stacks: Expression::Constant { value: 1. },
                        target: Target::SelfUnit,
                    }],
                )
            },
        );
    }
    super::svarog_parts::install(scene, svarog)?;
    super::svarog::install(scene, svarog)
}
