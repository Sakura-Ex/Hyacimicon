use crate::currency_wars::characters::elation::yao_guang as war;
use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    if scene.mechanics.yao_guang.is_some() {
        return Err("duplicate Yao Guang in lineup".into());
    }
    let mut kit = YaoGuang::base(input);
    if reg.form == CharacterForm::Back {
        war::back(scene, index, input.stars, &mut kit)?;
    }
    for &element in team.elements.values() {
        scene.prepare_element(index, element);
    }
    kit.ally_elements = team.elements.clone();
    super::install(scene, index, input, &kit)?;
    if scene
        .mechanics
        .elation_skills
        .insert(input.owner.clone(), kit.elation_rules())
        .is_some()
    {
        return Err("duplicate Yao Guang rules".into());
    }
    scene.mechanics.yao_guang = Some(kit);
    scene.register_performer(team, index, &input.owner, super::ELATION)
}
