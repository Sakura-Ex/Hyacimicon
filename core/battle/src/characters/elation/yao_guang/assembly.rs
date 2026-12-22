use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let kit = prepare(scene, input)?;
    install_with(scene, input, team, kit)
}

pub(crate) fn prepare(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<YaoGuang, String> {
    scene.check_yao_guang()?;
    Ok(YaoGuang::base(input))
}

pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
    mut kit: YaoGuang,
) -> Result<(), String> {
    for &element in team.elements.values() {
        scene.prepare_element(element);
    }
    kit.ally_elements = team.elements.clone();
    super::install(scene, input, &kit)?;
    if !scene.register_elation_skill(kit.elation_rules()) {
        return Err("duplicate Yao Guang rules".into());
    }
    scene.register_yao_guang(kit)?;
    scene.register_performer(super::ELATION)
}
