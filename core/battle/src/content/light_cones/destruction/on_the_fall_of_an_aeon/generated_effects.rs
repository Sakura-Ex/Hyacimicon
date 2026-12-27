// 记一位星神的陨落（24000）
use crate::light_cones::support::*;

/// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_stack_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
}

/// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn first_stack_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
}

/// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn first_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn break_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 记一位星神的陨落。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank] * stacks)
}

/// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn break_damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let attack_per_stack = [0.08, 0.1, 0.12, 0.14, 0.16][tier];
    let stack_limit = 4.0;
    let damage_bonus = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    let buff_turns = 2.0;
    crate::light_cones::destruction::on_the_fall_of_an_aeon::stack_attack_on_hit([
        attack_per_stack,
        stack_limit,
        damage_bonus,
        buff_turns,
    ])
}
