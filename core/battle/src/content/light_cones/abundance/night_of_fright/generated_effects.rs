// 惊魂夜（23017）
use crate::light_cones::support::*;

/// 惊魂夜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 惊魂夜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(5_f64)
}

/// 惊魂夜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.024_f64, 0.027999999_f64, 0.032_f64, 0.036_f64, 0.04_f64][rank])
}

/// 惊魂夜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stored_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(5_f64)
}

/// 惊魂夜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn lowest_ally_healing(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.11_f64, 0.12_f64, 0.13_f64, 0.14_f64][rank])
}

/// 惊魂夜。按 `[attack_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, [attack_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_per_stack * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let healing_ratio = [0.1, 0.11, 0.12, 0.13, 0.14][tier];
    let attack_per_stack = [0.024, 0.027999999, 0.032, 0.036, 0.04][tier];
    let stack_limit = 5.0;
    let buff_turns = 2.0;
    crate::light_cones::abundance::night_of_fright::heal_and_stack_attack([
        [0.12, 0.14, 0.16, 0.18, 0.2][tier],
        healing_ratio,
        attack_per_stack,
        stack_limit,
        buff_turns,
    ])
}
