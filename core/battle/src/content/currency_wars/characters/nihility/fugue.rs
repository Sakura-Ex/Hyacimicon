//! 货币战争第二赛季忘归人。

use crate::{content::characters::nihility::fugue::Kit, content::prelude::*};

/// 按星级设置面板与多重韧性修正，后台另行覆盖速度和技能参数。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0.75, 0.)?;
    let mut kit = Kit::base(b);
    kit.vulnerability = [0.04, 0.06, 0.08, 0.10][i];
    kit.reduction = [0.08, 0.10, 0.12, 0.14][i];
    if scene.row() == BattleRow::Back {
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        let bonus = 0.03 * f64::from(ranks);
        scene.add_team_multiplier(bonus, bonus);
        kit.back = true;
        kit.effect = [0.30, 0.50, 0.70, 0.90][i];
        kit.defense = [0.18, 0.21, 0.24, 0.27][i];
        kit.enhanced = [1.20, 1.50, 2.16, 3.36][i];
        kit.cloud = 0.50;
        kit.super_break = [1., 1.25, 1.50, 1.75][i];
    }
    kit.install(scene, b, team)
}
