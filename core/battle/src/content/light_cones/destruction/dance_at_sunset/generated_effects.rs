// 落日时起舞（23030）
use crate::light_cones::support::*;

/// 落日时起舞。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn taunt_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(5_f64)
}

/// 落日时起舞。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 落日时起舞。按 `[total_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn follow_up_damage(level: u8, [total_bonus]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_bonus)
}

/// 落日时起舞。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stacked_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank] * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let stack_limit = 2.0;
    let stacked_damage = [0.36, 0.42, 0.48, 0.54, 0.6][tier];
    let taunt_ratio = 5.0;
    crate::light_cones::destruction::dance_at_sunset::stack_follow_up_damage([
        [0.36, 0.42, 0.48, 0.54, 0.6][tier],
        stack_limit,
        stacked_damage,
        taunt_ratio,
    ])
}
