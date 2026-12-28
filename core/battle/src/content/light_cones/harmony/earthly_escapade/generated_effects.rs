// 游戏尘寰（23021）
use crate::light_cones::support::*;

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 游戏尘寰。按 `[restored_points]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn gained_stacks(level: u8, [restored_points]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(restored_points)
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn required_points(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_crit_rate(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.11_f64, 0.12_f64, 0.13_f64, 0.14_f64][rank])
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.28_f64, 0.35_f64, 0.42_f64, 0.49_f64, 0.56_f64][rank])
}

/// 游戏尘寰。按 `[crit_rate]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_rate_bonus(level: u8, [crit_rate]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_rate)
}

/// 游戏尘寰。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn trigger_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_crit_rate(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.11_f64, 0.12_f64, 0.13_f64, 0.14_f64][rank])
}

/// 游戏尘寰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.28_f64, 0.35_f64, 0.42_f64, 0.49_f64, 0.56_f64][rank])
}

/// 游戏尘寰。按 `[crit_rate]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_rate(level: u8, [crit_rate]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_rate)
}

/// 游戏尘寰。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_damage = [0.28, 0.35, 0.42, 0.49, 0.56][tier];
    let duration_turns = 4.0;
    let points_required = 4.0;
    let crit_rate = [0.1, 0.11, 0.12, 0.13, 0.14][tier];
    let opening_turns = 3.0;
    crate::light_cones::harmony::earthly_escapade::grant_mask([
        [0.32, 0.39, 0.46, 0.53, 0.6][tier],
        crit_damage,
        duration_turns,
        points_required,
        crit_rate,
        opening_turns,
    ])
}
