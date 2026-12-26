//! 货币战争 S2 前台砂金·戏浪（151302）。按星级配置欢愉度、笑点和好活当赏，
//! 按整队的欢愉角色数设置阿哈时刻的速度加成。对应 GridFightRoleStar 与 GridFightFrontSkill。
use crate::{
    content::characters::elation::aventurine_sp::{assembly, Activation, Reactions},
    content::prelude::*,
};

const REACTIONS: Reactions = Reactions {
    as_follow_up: Activation::Always,
    ally_reward: Activation::Never,
    promotion_bonus: true,
    include_back: true,
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    scene.check_aventurine_sp()?;
    let count = team
        .paths
        .values()
        .filter(|&&path| path == CharacterPath::Elation)
        .count();
    let (strength, team_elation, own, banger, punchlines) = match input.stars {
        1 => (175., 0.2, 0.8, 2., 1.),
        2 => (280., 0.3, 1.6, 3., 1.),
        3 => (500., 0.4, 2.4, 4., 2.),
        _ => return Err("invalid Aventurine SP stars".into()),
    };
    scene
        .set_panel_base(Some(strength), None, 0.25, 0.)
        .map_err(|_| "missing Aventurine SP front panel")?;
    let kit = AventurineSp {
        reactions: REACTIONS,
        team_elation,
        own_elation: own,
        banger,
        punchlines,
        axis_speed: match count {
            1 => 100.,
            2 => 50.,
            3 => 25.,
            _ => 0.,
        },
        ..AventurineSp::common(input, team)
    };
    assembly::install_with(scene, input, kit, 1.)
}
