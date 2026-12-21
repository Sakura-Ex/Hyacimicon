//! 4.7 GridFightRoleStar 140802、GridFightBackBESkillConfig 99/11、
//! GridFightBackRoleRank 14080201–06 和 BattleEvent_GridFight_S2_Phainon_00。
pub(crate) mod entry;

mod khaslana;
use crate::model::*;

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=4 => usize::from(input.stars - 1),
        _ => return Err("Phainon requires 1 to 4 stars".into()),
    };
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Phainon panel")?;
    // 星级生命和速度沿用组队方提供的有效面板。
    panel.front.base = [200., 320., 2000., 10000.][i];
    panel.back.base = panel.front.base;
    panel.base_correction = 1.;
    panel.correction_per_eidolon = 0.;
    let back = panel.row == BattleRow::Back;
    let mut flame = f64::from(team.phainon_flame);
    if back && input.eidolons >= 6 {
        flame += 40.;
    }
    if back {
        khaslana::install(scene, index, input, i)?;
    } else {
        // 先登记基础速度，薪火按白值加速，变身在战斗中读取实际速度增幅。
        crate::characters::destruction::phainon::install(scene, index, input, true)?;
    }
    crate::currency_wars::fire_thief::install(scene, input, team, flame)
}
