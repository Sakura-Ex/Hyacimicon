use super::AhaBuild;
use crate::content::prelude::*;

/// 按整队养成配置安装本体，压轴使用欢愉技等级。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    scene.install_aha_build(prepare(input, team), None)
}

/// 应用星魂加级，汇总队友元素与选人权重，供各形态共用。
///
/// 4.8 的 GridFightRoleAutoWeight 与 dfdfe3337 相同。三个费阶的 80 是
/// 阿哈作为候选时的装备修正前权重。指定令使时读取各队友自己的最终权重。
pub(crate) fn prepare(input: &CharacterBuild, team: &Team) -> AhaBuild {
    let l = input.levels;
    // AvatarRankConfig 151103、151105。两种形态的 Skill04 共用加级后的欢愉技等级。
    let e3 = u8::from(input.eidolons >= 3);
    let e5 = u8::from(input.eidolons >= 5);
    AhaBuild {
        eidolons: input.eidolons,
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
    }
}
