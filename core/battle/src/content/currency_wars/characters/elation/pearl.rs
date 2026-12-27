//! 货币战争第二赛季后台真珠的星级面板、赋能和技能参数。
use crate::content::{
    characters::elation::pearl::{install_with, Back},
    prelude::*,
};

/// 按一至四星设置后台战力和队伍加成，交给真珠的共用入口安装战斗动作。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if !(1..=4).contains(&b.stars) {
        return Err("Pearl requires 1 to 4 stars".into());
    }
    let i = usize::from(b.stars - 1);
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0., 0.)?;
    scene.set_automatic();
    let amp = 0.03 * f64::from(u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5));
    scene.add_team_multiplier(amp, amp);
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            scene.owner(),
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHp { fraction: 0.001 }],
        )
    });
    let rules = Back {
        speed: [1.6, 2., 2.4, 2.8][i],
        damage: [1., 1.25, 1.8, 2.8][i],
        basic_stance: 20.,
        basic_banger: 15.,
        basic_energy: 30.,
        ultimate_banger: 30.,
        low_hp_reduction: 0.3,
        heal: [0.12, 0.18, 0.24, 0.3][i],
        flat: [240., 360., 480., 600.][i],
        banger_damage: [0.2, 0.25, 0.36, 0.56][i],
        model_damage: [0.8, 1., 1.44, 2.24][i],
        refund: [60., 70., 80., 90.][i],
        next_attack: [
            [0.1, 0.15, 0.2, 0.4],
            [0.125, 0.1875, 0.25, 0.5],
            [0.18, 0.27, 0.36, 0.72],
            [0.28, 0.42, 0.56, 1.12],
        ][i],
    };
    install_with(scene, b, team, Some(rules))
}
