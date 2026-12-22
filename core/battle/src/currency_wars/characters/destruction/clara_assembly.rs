use super::clara_back;
use crate::expression::Expression;
use crate::model::*;
use crate::modifiers::{ModifierDefinition, Property, PropertyChange, StackMode};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    svarog: &SvarogBuild,
) -> Result<(), String> {
    svarog.validate()?;
    match scene.mechanics.ally_row(index) {
        BattleRow::Front => super::clara_front::install(scene, index, input, svarog)?,
        BattleRow::Back => clara_back::install(scene, index, input, svarog)?,
    }
    // 4.7 前台 1107029901–03、后台 1107029801–03 均按改造次数叠加伤害增幅。
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Clara currency wars panel")?;
    panel.damage_bonus += 0.06 * svarog.enhancements.len() as f64;
    let upgrades = svarog.enhancements.iter().filter(|&&id| id == 4001).count();
    let strength = 0.1 * upgrades as f64;
    panel.front.bonus += strength;
    panel.back.bonus += strength;
    if svarog.has(1004) {
        let owner = &scene.allies[index].id;
        let id = format!("clara.elite/{owner}");
        let m = &mut *scene.mechanics;
        if m.modifier_definitions.contains_key(&id) || m.status_rules.contains_key(&id) {
            return Err(format!("conflicting Clara modifier {id}"));
        }
        m.modifier_definitions.insert(
            id.clone(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                burn_ratio: None,
                properties: vec![PropertyChange {
                    property: Property::DamageBonusAgainstElite,
                    value: Expression::Constant {
                        value: if svarog.has(5001) { 6. } else { 0.6 },
                    },
                }],
            },
        );
        m.triggers.push(Trigger {
            owner: owner.clone(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::AddModifier {
                id,
                stacks: Expression::Constant { value: 1. },
                target: Target::SelfUnit,
            }],
        });
    }
    super::svarog_parts::install(scene, index, svarog)?;
    super::svarog::install(scene, index, svarog)
}
