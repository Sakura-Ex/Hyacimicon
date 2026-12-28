//! 货币战争 S2 遐蝶前台（140702）。4.8 快照 1d1c113d0 的 GridFightRoleStar
//! 将两种战技和天赋分别替换为 14070202、14070209、14070204 系列。
use crate::{
    content::characters::remembrance::castorice::{install_front, Kit},
    content::prelude::{CharacterBuild, CharacterRegistration, CharacterSetup, Team},
};

pub(crate) mod back;
pub(crate) mod storm;

/// 先按星级替换战技基础倍率，再应用技能等级成长。死龙与新蕊共用固定上限。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [150., 210., 270.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0.25, 0.)?;
    let mut kit = Kit::base(b, 120000.);
    let factor = kit.skill[0] / 0.25 * [1., 1.25, 1.8][i];
    kit.front = true;
    kit.cost = [0.15, 0.15];
    kit.skill = [0.30 * factor, 0.20 * factor];
    kit.linked = [0.20 * factor, 0.30 * factor];
    kit.talent *= [1., 1.5, 2.][i];
    kit.overflow = 0.35;
    kit.extra = [1.2, 0.7, 0.4, 0.2];
    install_front(scene, b, team, kit)
}
