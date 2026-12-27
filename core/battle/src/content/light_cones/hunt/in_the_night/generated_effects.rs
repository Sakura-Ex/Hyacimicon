// 于夜色中（23001）
use crate::light_cones::support::*;

/// 于夜色中。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(100_f64 + 10_f64)
}

/// 于夜色中。按 `[speed]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn excess_speed(level: u8, [speed]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(speed - 100_f64)
}

/// 于夜色中。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(6_f64)
}

/// 于夜色中。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(10_f64)
}

/// 于夜色中。按 `[excess_speed]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn remaining_speed(level: u8, [excess_speed]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(excess_speed - 10_f64)
}

/// 于夜色中。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_stack(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(stacks + 1_f64)
}

/// 于夜色中。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn basic_and_skill_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(stacks * [0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64, 0.1_f64][rank])
}

/// 于夜色中。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_crit_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(stacks * [0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let speed_per_stack = 10.0;
    let basic_and_skill_damage = [0.06, 0.07, 0.08, 0.09, 0.1][tier];
    let ultimate_crit_damage = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    let stack_limit = 6.0;
    crate::light_cones::hunt::in_the_night::speed_bonuses([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        speed_per_stack,
        basic_and_skill_damage,
        ultimate_crit_damage,
        stack_limit,
    ])
}
