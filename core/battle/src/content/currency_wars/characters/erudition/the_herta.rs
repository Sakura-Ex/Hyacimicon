//! 货币战争 S2 前台大黑塔（140102）。4.8.0@1d1c113d0 的 GridFightRoleStar、
//! GridFightFrontSkill 14010204xx 和 Avatar_GridFight_S2_TheHerta_00_Ability。

use crate::{
    content::characters::erudition::the_herta::{install_with, Talent},
    content::prelude::*,
};

/// 星级决定基础战力、每层解读的主目标倍率和每满 42 层的易伤。
/// 14010299xx 使持有群攻羁绊的前后台队员也参与智识人数和追加入层判定。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (power, ratio, vulnerability) = match b.stars {
        1 => (125., 0.02, 0.03),
        2 => (200., 0.025, 0.04),
        3 => (275., 0.036, 0.05),
        4 => (350., 0.056, 0.06),
        _ => return Err("The Herta requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), None, 1.5, 0.)?;
    install_with(
        scene,
        b,
        team,
        Some(Talent {
            group: std::num::NonZeroU32::new(42).ok_or("empty interpretation group")?,
            cap: 999,
            extra_layers: 10.,
            ratio,
            vulnerability,
            extra_trait: 200302,
        }),
    )
}
