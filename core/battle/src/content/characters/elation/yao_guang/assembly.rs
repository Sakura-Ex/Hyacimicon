use super::{Refund, Skills};
use crate::content::prelude::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let kit = prepare(scene, input)?;
    let skills = Skills {
        basic_energy: 30.,
        field_turns: Some(3),
        field_gain: Some(kit.field_points),
        opening_field: input.technique,
        refund: if input.traces.b2 {
            Refund::AfterDamage
        } else {
            Refund::None
        },
        borrow: 0.,
    };
    install_with(scene, input, team, kit, skills)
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
    skills: Skills,
) -> Result<(), String> {
    for &element in team.elements.values() {
        scene.prepare_element(element);
    }
    kit.ally_elements = team.elements.clone();
    let rules = kit.elation_rules(skills.borrow);
    super::install(scene, input, &kit, skills)?;
    if !scene.register_elation_skill(rules) {
        return Err("duplicate Yao Guang rules".into());
    }
    scene.register_yao_guang(kit)?;
    scene.register_performer(super::ELATION.name(), 116)
}
