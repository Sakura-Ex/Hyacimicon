//! 货币战争第二赛季的浮元常驻，终结技直接插入一次追击。

use crate::content::{
    characters::abundance::lingsha::{self as base, Healing, Rates},
    prelude::*,
};

/// 按星级设置浮元速度与治疗量，后台以独立倍率自动施放战技。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 1., 0.05)?;
    let threshold = |id| {
        scene
            .trait_status()
            .iter()
            .find(|t| t.id == Some(id))
            .map_or(0, |t| t.active_threshold)
    };
    let bonus = match threshold(200302) {
        0 => 0.,
        2 => 0.15,
        4 => 0.30,
        6 => 0.60,
        8 => 1.20,
        x => return Err(format!("invalid Lingsha area damage threshold {x}")),
    };
    let mut r = Rates::new(b);
    r.healing_bonus = match threshold(201002) {
        0 => 0.,
        2 => 0.2,
        4 => 0.4,
        6 => 0.6,
        x => return Err(format!("invalid Lingsha healing threshold {x}")),
    };
    if r.healing_bonus > 0. && !team.base_ids().values().any(|&base| base == 1409) {
        scene.add_team_reduction(0.12);
        if r.healing_bonus == 0.6 {
            scene.add_team_damage_bonus(0.6);
        }
    }
    scene.add_front_strength(bonus);
    scene.add_back_strength(bonus);
    r.wars = true;
    r.back = scene.row() == BattleRow::Back;
    r.speed = [90., 150., 210., 270.][i];
    let damage = [1., 1.25, 1.8, 2.8][i];
    let healing = [1., 1.5, 2., 2.5][i];
    if r.back {
        scene.set_automatic();
        scene.ensure_base_speed(98.);
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        let bonus = 0.03 * f64::from(ranks);
        scene.add_team_multiplier(bonus, bonus);
        r.skill = 1.1 * damage;
        r.skill_heal = Healing(0.14, 420.).scaled(healing);
        r.ult = 2. * damage;
        r.ult_heal = Healing(0.12, 360.).scaled(healing);
        r.drunk = [0.2, 0.25, 0.30, 0.35][i];
        r.talent = damage;
        r.talent_heal = r.ult_heal;
    } else {
        r.ult *= damage;
        r.ult_heal = r.ult_heal.scaled(healing);
        r.drunk += [-0.05, 0., 0.05, 0.1][i];
        r.talent *= damage;
        r.talent_heal = r.talent_heal.scaled(healing);
    }
    base::install_kit(scene, b, r)
}
