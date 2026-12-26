//! S2 托帕&账账 111202。前台按星级换算技能倍率，后台分别设置托帕速度倍率和账账基础速度。
use crate::content::{
    characters::hunt::topaz::{self as base, Rates},
    prelude::*,
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let back = scene.row() == BattleRow::Back;
    scene.set_panel_base(
        Some([100., 160., 220., 280.][i]),
        Some([100., 180., 280., 400.][i]),
        1.5,
        0.05,
    )?;
    let factor = [1., 1.25, 1.8, 2.8][i];
    let vulnerability = [0.2, 0.3, 0.4, 0.5][i];
    let rates = if back {
        scene.set_automatic();
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
        let bonus = if b.eidolons >= 6 { 1. } else { 0. };
        Rates {
            basic: 0.,
            skill: 2.4 * factor + bonus,
            talent: 2.4 * factor + bonus,
            ultimate: 0.,
            crit: 0.,
            splash: 1.6 * factor + bonus,
            vulnerability,
            follow_up: 0.5,
            speed: [120., 180., 240., 300.][i],
        }
    } else {
        let mut rates = Rates::new(b);
        rates.skill *= factor;
        rates.ultimate *= factor;
        rates.talent *= factor;
        rates.splash = 0.375 * factor;
        rates.vulnerability = vulnerability;
        rates
    };
    base::install_kit(scene, b, rates, back)
}
