// 回到大地的飞行（23034）
use crate::light_cones::support::*;

/// 回到大地的飞行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn paired_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 回到大地的飞行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn paired_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 回到大地的飞行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn single_target_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 回到大地的飞行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn single_target_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 回到大地的飞行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([6_f64, 6.5_f64, 7_f64, 7.5_f64, 8_f64][rank])
}

/// 回到大地的飞行。按 `[cast_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_cast(level: u8, [cast_count]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(cast_count + 1_f64)
}

/// 回到大地的飞行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn recovery_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 回到大地的飞行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn preparation_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64 - 1_f64)
}

/// 回到大地的飞行。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stacked_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(stacks * [0.15_f64, 0.1725_f64, 0.195_f64, 0.2175_f64, 0.24_f64][rank])
}

/// 回到大地的飞行。按 `[total_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [total_bonus]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_bonus)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let restored_energy = [6.0, 6.5, 7.0, 7.5, 8.0][tier];
    let damage_per_stack = [0.15, 0.1725, 0.195, 0.2175, 0.24][tier];
    let stack_limit = 3.0;
    let duration_turns = 3.0;
    let casts_required = 2.0;
    crate::light_cones::harmony::a_grounded_ascent::reward_single_target_casts([
        restored_energy,
        damage_per_stack,
        stack_limit,
        duration_turns,
        casts_required,
    ])
}
