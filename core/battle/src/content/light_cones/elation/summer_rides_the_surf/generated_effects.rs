// 向浪花掷下盛夏（23064）
use crate::light_cones::support::*;

/// 向浪花掷下盛夏。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
}

/// 向浪花掷下盛夏。按 `[skill_id]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn previous_skill(level: u8, [skill_id]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(skill_id)
}

/// 向浪花掷下盛夏。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn elation_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.55_f64, 0.7_f64, 0.85_f64, 1_f64][rank])
}

/// 向浪花掷下盛夏。按 `[skill_id]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn current_skill(level: u8, [skill_id]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(skill_id)
}

/// 向浪花掷下盛夏。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn trigger_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 向浪花掷下盛夏。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_bonus(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(speed_ratio)
}

/// 向浪花掷下盛夏。按 `[elation_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn elation_bonus(level: u8, [elation_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(elation_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let speed_ratio = [0.24, 0.28, 0.32, 0.36, 0.4][tier];
    let elation_bonus = [0.4, 0.55, 0.7, 0.85, 1.0][tier];
    let cast_limit = 3.0;
    crate::light_cones::elation::summer_rides_the_surf::track_elation_skill([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        speed_ratio,
        elation_bonus,
        cast_limit,
    ])
}
