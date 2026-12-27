// 星火悄然闪耀（23061）
use crate::light_cones::support::*;

/// 星火悄然闪耀。按 `[point_change]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn spent_points(level: u8, [point_change]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(-point_change)
}

/// 星火悄然闪耀。按 `[previous_spending, spent_points]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn total_spending(level: u8, [previous_spending, spent_points]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(previous_spending + spent_points)
}

/// 星火悄然闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn trigger_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 星火悄然闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 星火悄然闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn skill_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.72_f64, 0.84_f64, 0.96_f64, 1.08_f64, 1.2_f64][rank])
}

/// 星火悄然闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

/// 星火悄然闪耀。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn skill_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 星火悄然闪耀。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_defense_ignore(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(ignore_ratio)
}

/// 星火悄然闪耀。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_defense_ignore(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(ignore_ratio)
}

/// 星火悄然闪耀。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - ignore_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let skill_damage = [0.72, 0.84, 0.96, 1.08, 1.2][tier];
    let spending_threshold = 4.0;
    let duration_turns = 3.0;
    let defense_ignore = [0.2, 0.24, 0.28, 0.32, 0.36][tier];
    crate::light_cones::erudition::flickering_stars::track_turn_spending([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        skill_damage,
        spending_threshold,
        duration_turns,
        defense_ignore,
    ])
}
