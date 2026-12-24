use crate::{characters::hunt::ashveil::register_rules, model::*};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let enemies = u32::try_from(scene.max_wave_size()).map_err(|_| "enemy count exceeds u32")?;
    let kit = super::back(input, scene.unit().max_energy, enemies)?;
    register_rules(scene, kit.modifiers, kit.charge, &kit.bait_actions)?;
    scene.set_panel_base(Some(kit.front), Some(kit.back), 0.5, 0.)?;
    scene.set_automatic();
    scene.add_opening(priority::EnterBattle::CharacterBuff, kit.opening);
    scene.add_triggers(kit.triggers);
    scene.set_actions(kit.actions);
    Ok(())
}
