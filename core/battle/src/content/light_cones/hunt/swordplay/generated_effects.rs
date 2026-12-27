// 论剑（21010）
use crate::light_cones::support::*;

/// 论剑。按 `[previous_stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn remove_previous_bonus(level: u8, [previous_stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite((-[0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank]) * previous_stacks)
}

/// 论剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(5_f64)
}

/// 论剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn same_target_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(5_f64)
}

/// 论剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn same_target_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
}

/// 论剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn new_target_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(5_f64)
}

/// 论剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn new_target_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
}

/// 论剑。按 `[damage_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [damage_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_per_stack * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let damage_per_stack = [0.08, 0.1, 0.12, 0.14, 0.16][tier];
    let stack_limit = 5.0;
    crate::light_cones::hunt::swordplay::track_duel_target([damage_per_stack, stack_limit])
}
