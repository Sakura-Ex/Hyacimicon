//! 4.8.0 S2 后台爻光（150202），按 GridFightRoleStar、GridFightBackBESkillConfig
//! 与 GridFightBackRoleRank 组装。GridFightSpecialModify 只替换心灵感应的前两项。
use crate::{
    content::characters::elation::yao_guang::{
        assembly, FortuneTargets, Reactions, Refund, Skills,
    },
    content::prelude::*,
};

const REACTIONS: Reactions = Reactions {
    fortune: FortuneTargets::AllHit,
    passive_team_boost: true,
    after_moment_energy: Some(20.),
};

/// 按星级选择普通技能，按阿哈星魂选择升格被动 1502022901 至 1502022903 的参数。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let mut kit = assembly::prepare(scene, input)?;
    let stars = input.stars;
    if !(1..=3).contains(&stars) {
        return Err("invalid Yao Guang stars".into());
    }
    let i = usize::from(stars - 1);
    let front_base = [100., 160., 220.][i];
    let back_base = [150., 240., 330.][i];
    scene
        .set_panel_base(Some(front_base), Some(back_base), 0., 0.)
        .map_err(|_| "missing Yao Guang back panel")?;
    let ranks = u8::from(kit.rank >= 3) + u8::from(kit.rank >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    scene.set_automatic();
    kit.reactions = REACTIONS;
    kit.enhanced_manifold = crate::content::characters::elation::aha::enhanced_passive(team);
    kit.basic = [1., 1.25, 1.8][i];
    kit.splash = [0.4, 0.5, 0.72][i];
    kit.field_share = [0.20, 0.24, 0.28][i];
    kit.field_points = [3., 4., 6.][i];
    kit.ultimate_points = [5., 7., 10.][i];
    kit.fixed_points = [20., 30., 40.][i] + if kit.rank >= 1 { 20. } else { 0. };
    kit.penetration = [0.20, 0.24, 0.28][i];
    kit.talent = [0.2, 0.3, 0.4][i];
    kit.crit_damage = [0.6, 0.8, 1.][i];
    kit.own_elation = [1., 1.2, 1.5][i];
    kit.axis_speed = [10., 20., 30.][i];
    kit.group = [1.2, 1.5, 2.16][i];
    kit.bounce = [0.3, 0.375, 0.54][i];
    kit.vulnerability = [0.16, 0.20, 0.24][i];
    let skills = Skills {
        basic_energy: 20.,
        field_turns: None,
        field_gain: None,
        opening_field: true,
        refund: Refund::BeforeDamage,
        borrow: 1.,
    };
    assembly::install_with(scene, input, team, kit, skills)
}
