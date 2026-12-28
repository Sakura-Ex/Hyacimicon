//! 按星级和召唤羁绊调整长夜月与长夜的前后台效果。

use crate::content::{
    characters::remembrance::evernight::{Back, Tuning},
    prelude::*,
};

/// 应用奇美拉 504 的队伍加成。零星跳过，非零星级须提供货币战争面板。
pub(crate) fn install_chimera<'a>(
    panels: impl Iterator<Item = (UnitId, &'a mut CurrencyWarsPanel)>,
    team: &Team,
) -> Result<(), String> {
    let (strength, damage) = match team.input.evernight_chimera_stars {
        0 => return Ok(()),
        1 => (0.2, 0.08),
        2 => (0.4, 0.16),
        3 => (0.6, 0.32),
        _ => return Err("Evernight chimera 504 requires 0 to 3 stars".into()),
    };
    let present = team.form_ids.values().any(|&id| id == 141302);
    for (_, panel) in panels {
        panel.front.bonus += strength;
        panel.back.bonus += strength;
        if present {
            panel.damage_bonus += damage;
        }
    }
    Ok(())
}

/// 按前后台登记星级面板。后台关闭本体的常规行动，由长夜行动和治疗。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    if !(1..=4).contains(&b.stars) {
        return Err("Evernight requires 1 to 4 stars".into());
    }
    let i = usize::from(b.stars - 1);
    let strength = [100., 140., 180., 220.][i];
    scene.set_panel_base(Some(strength), Some(strength), 0.25, 0.)?;
    let tier = scene
        .trait_status()
        .iter()
        .find(|t| t.id == Some(200602))
        .map_or(0, |t| t.active_threshold);
    let (bonus, power) = match tier {
        0 => (0., 0.),
        2 => (0.2, 1.),
        4 => (0.4, 2.),
        6 => (0.8, 3.),
        8 => (1.8, 4.),
        _ => return Err(format!("invalid summon threshold {tier}")),
    };
    scene.add_front_strength(bonus);
    scene.add_back_strength(bonus);
    let mut t = Tuning::base(b);
    if power > 0. {
        t.summon_gain = f64::from(b.stars) + power;
        t.summon_heal = [0.06, 0.08, 0.10, 0.12][i];
    }
    if scene.row() == BattleRow::Back {
        scene.set_automatic();
        scene.set_inactive_turns();
        scene.disable_energy();
        let extra = 0.03 * f64::from(u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5));
        scene.add_team_multiplier(extra, extra);
        t.backstage(
            Back {
                speed: [1.6, 2., 2.4, 2.8][i],
                healing: [0.8, 1.2, 1.6, 2.][i],
            },
            24.,
            [
                [0.5, 0.1, 4.],
                [0.625, 0.125, 4.],
                [0.9, 0.18, 4.],
                [1.125, 0.225, 4.],
            ][i],
            [
                [0.12, 0.06, 0.6, 0.1],
                [0.15, 0.075, 0.8, 0.2],
                [0.216, 0.108, 1., 0.3],
                [0.27, 0.135, 1.2, 0.4],
            ][i],
        );
    } else {
        t.boost_vulnerability(0.1 * f64::from(b.stars));
    }
    t.install(scene, b, team)
}
