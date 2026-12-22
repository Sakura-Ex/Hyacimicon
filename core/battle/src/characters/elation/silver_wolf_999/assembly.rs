use crate::currency_wars::characters::elation::silver_wolf_999 as war;
use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    if scene.mechanics.silver_wolf_999.is_some() {
        return Err("duplicate Silver Wolf LV.999 in lineup".into());
    }
    let mut kit = SilverWolf999::base(input);
    if reg.form == CharacterForm::FrontTalent {
        war::front(scene, index, input.stars, &mut kit)?;
        war::console(
            &mut kit,
            &input.silver_wolf_console,
            team.equipment_ids.iter().copied(),
        )?;
    }
    let vars = scene
        .mechanics
        .dynamic_values
        .entry(input.owner.clone())
        .or_default();
    for (key, value) in kit.variables() {
        if vars.insert(key.into(), value).is_some() {
            return Err(format!("duplicate variable {key}"));
        }
    }
    if scene
        .mechanics
        .elation_skills
        .insert(input.owner.clone(), kit.elation_rules())
        .is_some()
    {
        return Err("duplicate Silver Wolf LV.999 rules".into());
    }
    super::install(scene, index, input, kit)?;
    scene.register_performer(team, index, &input.owner, super::ELATION)
}
