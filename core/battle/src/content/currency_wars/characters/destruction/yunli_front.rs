//! 货币战争 S2 云璃（122102）的阵位分派与前台技能替换。

use crate::{content::characters::destruction::yunli, content::prelude::*};

/// 按实际阵位安装技能。前台沿用本体的格挡时序，装备只提高追加攻击的基础伤害。
///
/// 星级面板取自 GridFightRoleStar，勘破主目标和弹射的一级倍率取自
/// GridFightFrontSkill 1221020301 至 1221020304。邻位倍率始终是主目标的一半。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if scene.row() == BattleRow::Back {
        return super::yunli::install(scene, b, reg, team);
    }
    let (power, main, bounce) = match b.stars {
        1 => (125., 1.8, 0.6),
        2 => (200., 2.25, 0.75),
        3 => (275., 3.24, 1.08),
        4 => (350., 5.04, 1.68),
        _ => return Err("Yunli requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), Some(power), 1.75, 0.05)?;
    yunli::install_with(scene, b, main, bounce, super::yunli::front_ratio(b))
}
