use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    _: usize,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    let moment = team
        .input
        .moment
        .take()
        .ok_or("Aha requires team moment settings")?;
    let l = input.levels;
    // AvatarRankConfig 151103、151105。玩法替换的压轴另按星级计算。
    let e3 = u8::from(input.eidolons >= 3);
    let e5 = u8::from(input.eidolons >= 5);
    let build = AhaBuild {
        basic_level: l.basic + e3,
        skill_level: l.skill + 2 * e5,
        ultimate_level: l.ultimate + 2 * e3,
        talent_level: l.talent + 2 * e5,
        elation_level: l.elation + e3 + e5,
        point_b1: input.traces.b1,
        point_b2: input.traces.b2,
        point_b3: input.traces.b3,
        break_damage: input.break_damage,
        ally_elements: team.elements.clone(),
        carry_weights: team
            .input
            .scores
            .iter()
            .map(|(id, score)| (id.clone(), score.carry_weight))
            .collect(),
        ..Default::default()
    };
    let variant = (reg.form != CharacterForm::Base).then_some((reg.id, input.stars));
    scene.install_aha_build(&input.owner, moment, build, variant, Some(input.eidolons))
}
