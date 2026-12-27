// 溯忆（20022）
use crate::light_cones::support::*;

/// 溯忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wearer_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 溯忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn sprite_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 溯忆。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank] * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let damage_per_stack = [0.08, 0.09, 0.1, 0.11, 0.12][tier];
    let stack_limit = 4.0;
    crate::light_cones::remembrance::reminiscence::stack_memories([damage_per_stack, stack_limit])
}
