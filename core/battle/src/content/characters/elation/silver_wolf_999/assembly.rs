use crate::content::prelude::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let kit = prepare(scene, input)?;
    register_rules(scene, kit, 0.)?;
    super::install(scene, input, kit, None)
}

pub(crate) fn prepare(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<SilverWolf999, String> {
    scene.check_silver_wolf_999()?;
    Ok(SilverWolf999::base(input))
}

pub(crate) fn register_rules(
    scene: &mut CharacterSetup<'_>,
    kit: SilverWolf999,
    borrow: f64,
) -> Result<(), String> {
    for (key, value) in super::runtime::variables() {
        if scene.set_value(key.into(), value).is_some() {
            return Err(format!("duplicate variable {key}"));
        }
    }
    if !scene.register_elation_skill(kit.elation_rules(borrow)) {
        return Err("duplicate Silver Wolf LV.999 rules".into());
    }
    Ok(())
}
