//! 货币战争 S2 大丽花（132102）。4.8 1d1c113d0，GridFightRoleStar、
//! GridFightFrontSkill、GridFightBackBESkillConfig 与 GridFightBackRoleRank。
//! 前台替换天赋，后台使用常驻结界、独立回合追击和按星级配置的技能。
//! 4.8 的后台配置仍位于 GridFight/4.7，Skill02 新增
//! Base_GridFight_BE_DefaultAttack，开场自动施放时参与主目标评分。
use crate::{content::characters::nihility::dahlia::Kit, content::prelude::*};

/// 开战后共舞者穿透取参战阵容总星级。后台三、五魂各提供一档独立增幅。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [150., 240., 330.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0.5, 0.)?;
    let mut kit = Kit {
        follow: 0.3,
        bounce_break: 2.,
        partner_break: 0.6,
        opening_energy: [35., 35., 65.][i],
        per_star: Some([0.01, 0.015, 0.02][i]),
        limit: [1., 2., 2.][i],
        ..Kit::base(b)
    };
    if scene.row() == BattleRow::Back {
        scene.scale_speed([1.6, 2., 2.4][i]);
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        let bonus = 0.03 * f64::from(ranks);
        scene.add_team_multiplier(bonus, bonus);
        kit.back = true;
        kit.skill = [1.6, 2., 2.88][i];
        kit.ultimate = [3., 3.75, 5.4][i];
        kit.defense = [0.2, 0.27, 0.34][i];
        kit.follow = [0.4, 0.5, 0.72][i];
        kit.bounce_break = [1.5, 2., 2.5][i];
        kit.partner_break = [0.6, 0.8, 1.][i];
    }
    kit.install(scene, b, team)
}
