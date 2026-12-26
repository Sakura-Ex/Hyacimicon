//! S2 瓦尔特 100402。前台按本体技能等级折算，后台按星级设置速度与固定倍率。
use crate::content::{
    characters::nihility::welt::{self as base, Rates},
    prelude::*,
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 1.5, 0.05)?;
    let factor = [1., 1.25, 1.8, 2.8][i];
    let defense = [0.32, 0.4, 0.48, 0.56][i];
    let back = scene.row() == BattleRow::Back;
    let rates = if back {
        scene.set_automatic();
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
        scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
        Rates {
            basic: 0.,
            skill: factor,
            chance: 0.65,
            ultimate: 1.2 * factor,
            delay: 0.12,
            talent: factor,
            defense,
        }
    } else {
        let mut rates = Rates::new(input);
        rates.skill *= factor;
        rates.ultimate *= factor;
        rates.talent *= factor;
        rates.defense = defense;
        rates
    };
    base::install_kit(scene, input, rates, true, back)
}
