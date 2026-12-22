use super::{CASTS, HEAT, PENDING, READY, SPENT, USED};
use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (kit, _) = prepare(scene, input, team)?;
    install_with(scene, input, kit)
}

pub(crate) fn prepare(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
) -> Result<(AventurineSp, usize), String> {
    scene.check_aventurine_sp()?;
    let count = team
        .paths
        .values()
        .filter(|&&p| p == CharacterPath::Elation)
        .count();
    Ok((AventurineSp::base(input, count), count))
}

pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    kit: AventurineSp,
) -> Result<(), String> {
    super::install(scene, input, kit)?;
    for key in [HEAT, PENDING, CASTS, READY, SPENT, USED] {
        if scene.set_value(key.into(), 0.).is_some() {
            return Err(format!("duplicate variable {key}"));
        }
    }
    if !scene.register_elation_skill(kit.elation_rules()) {
        return Err("duplicate Aventurine SP rules".into());
    }
    scene.register_aventurine_sp(kit)?;
    scene.register_performer(super::ELATION)
}
