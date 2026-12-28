//! 货币战争 S2 知更鸟·晴歌（151202）。从星级、前后台和召唤羁绊档位生成本场参数。
//! 4.8.0 的 GridFightRoleStar 关联前台 15120204、后台 15120202/03 与乐手 115120203 系列。
use crate::content::{
    characters::{remembrance::robin_sp::Tuning, skill_growth_steps},
    prelude::*,
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if !(1..=4).contains(&b.stars) {
        return Err("invalid Robin SP stars".into());
    }
    let i = usize::from(b.stars - 1);
    let strength = [125., 175., 225., 275.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0., 0.)?;
    let mut t = Tuning::base(b, scene.unit().stats.speed);
    t.wars = true;
    t.back = scene.row() == BattleRow::Back;
    let threshold = scene
        .trait_status()
        .iter()
        .find(|v| v.id == Some(200602))
        .map_or(0, |v| v.active_threshold);
    let (bonus, power) = match threshold {
        0 => (0., 0.),
        2 => (0.2, 1.),
        4 => (0.4, 2.),
        6 => (0.8, 3.),
        8 => (1.8, 4.),
        _ => return Err(format!("invalid summon threshold {threshold}")),
    };
    scene.add_front_strength(bonus);
    scene.add_back_strength(bonus);
    t.per_summon = 0.04 * power;
    t.chord = [
        [0.04, 0.001, 0.12, 0.004],
        [0.06, 0.0015, 0.16, 0.006],
        [0.08, 0.002, 0.20, 0.008],
        [0.10, 0.0025, 0.30, 0.01],
    ][i];
    t.ignore[1] = [0.0015, 0.002, 0.0025, 0.003][i];
    if t.back {
        scene.set_automatic();
        scene.ensure_base_speed(95.);
        scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
        let extra = 0.03 * f64::from(u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5));
        scene.add_team_multiplier(extra, extra);
        t.healing = 0.8;
        t.energy = [0.15, 0.2, 0.25, 0.3][i];
        t.ignore[0] = [0.05, 0.06, 0.07, 0.08][i];
        t.damage = [2., 2.5, 3.6, 5.6][i];
        t.bonus = [0.5, 0.02];
        t.vulnerability = [0.06, 0.08, 0.10, 0.12][i];
    } else {
        let level = b.levels.talent + 2 * u8::from(b.eidolons >= 3);
        t.ignore[0] = [0.03, 0.04, 0.05, 0.06][i] + 0.002 * skill_growth_steps(level);
        t.per_unit = 0.02 * f64::from(b.stars);
    }
    t.install(scene, b, team)
}
