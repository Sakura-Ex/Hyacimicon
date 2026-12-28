// 雨一直下（23007）
use crate::light_cones::support::*;

/// 雨一直下。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn debuff_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 雨一直下。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 雨一直下。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn aether_code_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 雨一直下。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let base_chance = 1.0;
    let vulnerability = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    let debuff_threshold = 3.0;
    let crit_rate = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    crate::light_cones::nihility::incessant_rain::apply_aether_code([
        [0.24, 0.28, 0.32, 0.36, 0.4][tier],
        base_chance,
        vulnerability,
        debuff_threshold,
        crit_rate,
    ])
}
