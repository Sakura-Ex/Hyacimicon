use super::{Kit, Talent};
use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let kit = prepare(scene, input, None)?;
    install_kit(scene, kit)
}

pub(crate) fn prepare(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
    talent: Option<Talent>,
) -> Result<Kit, String> {
    let kit = super::build(input, talent);
    if scene.has_ultimate_resource()
        || scene.value(KAFKA_CHARGE).is_some()
        || kit.modifiers.keys().any(|id| scene.modifier_id_in_use(id))
    {
        return Err(format!("conflicting Kafka rules for {:?}", scene.owner()));
    }
    Ok(kit)
}

pub(crate) fn install_kit(scene: &mut CharacterSetup<'_>, kit: Kit) -> Result<(), String> {
    scene.set_value(KAFKA_CHARGE.into(), 2.);
    for (id, definition) in kit.modifiers {
        scene
            .register_modifier(&id, definition, kit.statuses.get(&id).copied())
            .map_err(|_| format!("conflicting Kafka rules for {:?}", scene.owner()))?;
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, kit.opening);
    scene.add_opening(priority::EnterBattle::CharacterDamage, kit.technique);
    scene.set_insert_ability_priority(KAFKA_FOLLOW_UP, InsertAbilityPriority::Attack);
    scene.add_triggers(kit.triggers);
    scene.set_actions(kit.actions);
    Ok(())
}
