// 镜中故我（23019）
use crate::light_cones::support::*;

/// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn break_effect_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1.5_f64)
}

/// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
}

/// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn starting_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([10_f64, 12.5_f64, 15_f64, 17.5_f64, 20_f64][rank])
}

/// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wave_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([10_f64, 12.5_f64, 15_f64, 17.5_f64, 20_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let team_damage = [0.24, 0.28, 0.32, 0.36, 0.4][tier];
    let duration_turns = 3.0;
    let break_threshold = 1.5;
    let wave_energy = [10.0, 12.5, 15.0, 17.5, 20.0][tier];
    crate::light_cones::harmony::past_self_in_mirror::reward_break_effect([
        [0.6, 0.7, 0.8, 0.9, 1.0][tier],
        team_damage,
        duration_turns,
        break_threshold,
        wave_energy,
    ])
}
