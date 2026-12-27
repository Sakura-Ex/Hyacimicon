// 我将，巡征追猎（23031）
use crate::light_cones::support::*;

/// 我将，巡征追猎。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 我将，巡征追猎。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stored_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 我将，巡征追猎。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_defense_penalty(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite((-[0.27_f64, 0.3_f64, 0.33_f64, 0.36_f64, 0.39_f64][rank]) * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let ignore_per_stack = [0.27, 0.3, 0.33, 0.36, 0.39][tier];
    let stack_limit = 2.0;
    crate::light_cones::hunt::i_venture_forth_to_hunt::spend_hunt_stacks([
        [0.15, 0.175, 0.2, 0.225, 0.25][tier],
        ignore_per_stack,
        stack_limit,
    ])
}
