// 谎言在风中飘扬（23043）
use crate::light_cones::support::*;

/// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1.2_f64)
}

/// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(170_f64)
}

/// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1.2_f64)
}

/// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
}

/// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn extra_defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let base_chance = 1.2;
    let defense_reduction = [0.16, 0.18, 0.2, 0.22, 0.24][tier];
    let duration_turns = 2.0;
    let extra_chance = 1.2;
    let extra_reduction = [0.08, 0.09, 0.1, 0.11, 0.12][tier];
    let speed_threshold = 170.0;
    crate::light_cones::nihility::lies_dance_on_the_breeze::reduce_defense_by_speed([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        base_chance,
        defense_reduction,
        duration_turns,
        extra_chance,
        extra_reduction,
        speed_threshold,
    ])
}
