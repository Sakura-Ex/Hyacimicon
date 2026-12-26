//! 4.8.0（1d1c113d0）S2 GridFightRoleStar 140802、GridFightBackBESkillConfig 99/11、
//! GridFightBackRoleRank 14080201–06 和 BattleEvent_GridFight_S2_Phainon_00。
pub(crate) mod entry;

mod khaslana;
use crate::content::prelude::*;
pub(crate) use khaslana::SKILL as BACK_SKILL;

/// 前台沿用本体的变身动作，后台直接安装常驻形态。两排按各自星魂结算本场薪火。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=4 => usize::from(input.stars - 1),
        _ => return Err("Phainon requires 1 to 4 stars".into()),
    };
    // 星级生命和速度沿用组队方提供的有效面板。
    let base_strength = [200., 320., 2000., 10000.][i];
    scene.set_panel_base(Some(base_strength), Some(base_strength), 1., 0.)?;
    let back = scene.panel().ok_or("missing Phainon panel")?.row == BattleRow::Back;
    let mut flame = f64::from(team.phainon_flame);
    if back && input.eidolons >= 6 {
        flame += 40.;
    }
    if back {
        khaslana::install(scene, input, i)?;
    } else {
        // 先登记基础速度，薪火按白值加速，变身在战斗中读取实际速度增幅。
        use crate::content::characters::destruction::phainon as base;
        base::install(scene, input, base::form_speed_ratio(input))?;
    }
    crate::content::currency_wars::fire_thief::install(scene, input, team, flame)
}
