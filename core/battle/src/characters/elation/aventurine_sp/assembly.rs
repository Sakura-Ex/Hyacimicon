use super::{CASTS, HEAT, PENDING, READY, SPENT, USED};
use crate::currency_wars::characters::elation::aventurine_sp as war;
use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    if scene.mechanics.aventurine_sp.is_some() {
        return Err("duplicate Aventurine SP in lineup".into());
    }
    let count = team
        .paths
        .values()
        .filter(|&&p| p == CharacterPath::Elation)
        .count();
    let mut kit = AventurineSp::base(input, count);
    if reg.form == CharacterForm::FrontTalent {
        war::front(scene, index, input.stars, count, &mut kit)?;
    }
    super::install(scene, index, input, kit)?;
    let m = &mut *scene.mechanics;
    let owner = &input.owner;
    let vars = m.dynamic_values.entry(owner.clone()).or_default();
    for key in [HEAT, PENDING, CASTS, READY, SPENT, USED] {
        if vars.insert(key.into(), 0.).is_some() {
            return Err(format!("duplicate variable {key}"));
        }
    }
    if m.elation_skills
        .insert(owner.clone(), kit.elation_rules())
        .is_some()
    {
        return Err("duplicate Aventurine SP rules".into());
    }
    m.aventurine_sp = Some((owner.clone(), kit));
    scene.register_performer(team, index, owner, super::ELATION)
}
