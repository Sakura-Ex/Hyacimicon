// 只需等待（23006）
use crate::light_cones::support::*;

/// 只需等待。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn erode_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 只需等待。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn erode_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.7_f64, 0.8_f64, 0.9_f64, 1_f64][rank])
}

/// 只需等待。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 只需等待。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.048_f64, 0.055999998_f64, 0.064_f64, 0.072_f64, 0.08_f64][rank])
}

/// 只需等待。按 `[speed_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_bonus(level: u8, [speed_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(speed_per_stack * stacks)
}

/// 只需等待。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn erode_tick_ratio(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 只需等待。按 `[flat_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn erode_tick_flat(level: u8, [flat_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(flat_damage)
}

/// 只需等待。按 `[multiplier, damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn triggered_ratio(level: u8, [multiplier, damage_ratio]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(multiplier * damage_ratio)
}

/// 只需等待。按 `[multiplier, flat_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn triggered_flat(level: u8, [multiplier, flat_damage]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(multiplier * flat_damage)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let erode_ratio = [0.6, 0.7, 0.8, 0.9, 1.0][tier];
    let speed_per_stack = [0.048, 0.055999998, 0.064, 0.072, 0.08][tier];
    let stack_limit = 3.0;
    let duration_turns = 1.0;
    crate::light_cones::nihility::patience_is_all_you_need::stack_speed_and_erode([
        erode_ratio,
        [0.24, 0.28, 0.32, 0.36, 0.4][tier],
        speed_per_stack,
        stack_limit,
        duration_turns,
    ])
}
