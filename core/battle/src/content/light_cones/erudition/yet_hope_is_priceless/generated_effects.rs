// 偏偏希望无价（23028）
use crate::light_cones::support::*;

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1.2_f64 + 0.2_f64)
}

/// 偏偏希望无价。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn excess_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage - 1.2_f64)
}

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.2_f64)
}

/// 偏偏希望无价。按 `[excess_crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn remaining_crit_damage(level: u8, [excess_crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(excess_crit_damage - 0.2_f64)
}

/// 偏偏希望无价。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_stack(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(stacks + 1_f64)
}

/// 偏偏希望无价。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn follow_up_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(stacks * [0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn basic_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn basic_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

/// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_threshold = 1.2;
    let crit_step = 0.2;
    let damage_per_stack = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    let stack_limit = 4.0;
    let defense_ignore = [0.2, 0.24, 0.28, 0.32, 0.36][tier];
    let duration_turns = 2.0;
    crate::light_cones::erudition::yet_hope_is_priceless::convert_crit_damage([
        [0.16, 0.19, 0.22, 0.25, 0.28][tier],
        crit_threshold,
        crit_step,
        damage_per_stack,
        stack_limit,
        defense_ignore,
        duration_turns,
    ])
}
