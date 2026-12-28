// 镂月裁云之意（21032）
use crate::light_cones::support::*;

/// 镂月裁云之意。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
}

/// 镂月裁云之意。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 镂月裁云之意。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_energy_regeneration(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.06_f64, 0.075_f64, 0.09_f64, 0.105_f64, 0.12_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let attack_ratio = [0.1, 0.125, 0.15, 0.175, 0.2][tier];
    let crit_damage = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    let energy_regeneration = [0.06, 0.075, 0.09, 0.105, 0.12][tier];
    crate::light_cones::harmony::carve_the_moon_weave_the_clouds::rotate_team_bonus([
        attack_ratio,
        crit_damage,
        energy_regeneration,
    ])
}
