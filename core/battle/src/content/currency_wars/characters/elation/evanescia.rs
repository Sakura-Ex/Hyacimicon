//! 货币战争绯英的前后台成长、幻月游戏倍率与跨场增伤。
use crate::{
    content::{characters::elation::evanescia::Evanescia, prelude::*},
    model::performers::registration::Amplification,
};

impl Amplification for Evanescia {
    fn damage_bonus(&self, layers: f64) -> f64 {
        0.01 * layers
    }
}

/// 读取运营提供的本局规则与历史层数，按一至四星选择倍率并安装对应阵位的动作。
/// 星级越界时在写入面板前返回错误。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if !(1..=4).contains(&input.stars) {
        return Err("invalid Evanescia stars".into());
    }
    let i = usize::from(input.stars - 1);
    let strength = [125., 200., 275., 350.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0., 0.)?;
    let mut kit = Evanescia::base(input, team);
    kit.wars = true;
    kit.back = scene.row() == BattleRow::Back;
    use crate::content::MoonGame;
    let previous = team.input.evanescia_layers;
    let per_level = [0.04, 0.05, 0.06, 0.07][i];
    kit.moon = per_level
        * match team.input.moon_game {
            MoonGame::Inactive => 0.,
            MoonGame::Wishes(n) => f64::from(n),
            MoonGame::Shop(level) => f64::from(level),
            MoonGame::Protagonist => 7.,
        };
    let scale = [1., 1.25, 1.8, 2.8][i];
    if kit.back {
        scene.set_automatic();
        scene.ensure_base_speed(104.);
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
        scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
        kit.share_gain = true;
        kit.share_expiry = true;
        kit.expose = true;
        kit.skill = 4. * scale;
        kit.punchlines = 5.;
        kit.ultimate = 1.6 * scale;
        kit.bounce = 1.2 * scale;
        kit.fox = scale;
        kit.fox_energy = 10. * f64::from(input.stars);
        kit.fox_echo = 0.30 * scale;
        kit.skill_echo = 0.20 * scale;
        kit.ultimate_echo = 0.30 * scale;
        kit.bounce_echo = 0.35 * scale;
        kit.performance = 1.4 * scale;
    } else {
        kit.fox *= scale;
        kit.fox_echo = 0.25 * f64::from(input.stars);
        kit.skill_echo *= scale;
        kit.ultimate_echo *= scale;
        kit.bounce_echo *= scale;
    }
    kit.install_with(scene, input, previous)
}
