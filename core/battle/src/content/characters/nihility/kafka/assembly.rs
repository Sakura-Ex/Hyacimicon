//! 卡芙卡两种形态共用充能槽与自动选敌。
mod generated_ai;
use super::{Kit, Talent, BASIC, CHARGE, FOLLOW_UP, SKILL};
use crate::content::prelude::*;
use crate::elements::Element;

/// 安装强化本体，追击沿用队友的主目标。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let kit = prepare(scene, input, None)?;
    install_kit(scene, kit)
}

/// 安装前检查共享变量和状态名称是否冲突。
pub(crate) fn prepare(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
    talent: Option<Talent>,
) -> Result<Kit, String> {
    let kit = super::build(input, talent);
    if scene.has_ultimate_resource()
        || scene.has_enemy_targets()
        || scene.value(CHARGE.name()).is_some()
        || kit
            .modifiers
            .keys()
            .any(|id| scene.modifier_id_in_use(id.name()))
    {
        return Err(format!("conflicting Kafka rules for {:?}", scene.owner()));
    }
    Ok(kit)
}

/// 绑定充能与追击优先级。手动选敌由施放入口直接处理。
pub(crate) fn install_kit(scene: &mut CharacterSetup<'_>, kit: Kit) -> Result<(), String> {
    scene.set_variable(CHARGE, 2.)?;
    // Avatar_Kafka_00_ComplexSkillAI：战技点对所有候选加分相同，选敌只比较单攻、邻位和持续伤害。
    generated_ai::install(scene, BASIC, SKILL, Element::Thunder);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    for (id, definition) in kit.modifiers {
        scene
            .register_modifier(id.name(), definition, kit.statuses.get(&id).copied())
            .map_err(|_| format!("conflicting Kafka rules for {:?}", scene.owner()))?;
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, kit.opening);
    scene.add_opening(priority::EnterBattle::CharacterDamage, kit.technique);
    scene.set_insert_ability_priority(FOLLOW_UP.name(), InsertAbilityPriority::Attack);
    scene.add_triggers(kit.triggers);
    scene.set_actions(kit.actions);
    Ok(())
}
