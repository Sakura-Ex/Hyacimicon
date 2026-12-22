#[expect(deprecated, reason = "砂金·戏浪沿用旧计数声明")]
use crate::characters::elation::runtime::Performer;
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
    #[expect(deprecated, reason = "登记砂金·戏浪的旧计数槽")]
    for &key in kit.counters() {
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
