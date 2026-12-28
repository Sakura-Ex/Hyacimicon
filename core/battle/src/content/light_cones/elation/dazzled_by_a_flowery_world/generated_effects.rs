// 花花世界迷人眼（23053）
use crate::light_cones::support::*;

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn points_per_ally(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn point_cap(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 花花世界迷人眼。按 `[previous_spending, point_change]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn spent_points(level: u8, [previous_spending, point_change]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(previous_spending + (point_change).abs())
}

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn spending_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn trigger_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 花花世界迷人眼。按 `[point_change]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn gained_stacks(level: u8, [point_change]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(-point_change)
}

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_elation(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ignore_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 花花世界迷人眼。按 `[allies, point_cap, points_per_ally]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn capped_allies(level: u8, [allies, point_cap, points_per_ally]: [f64; 3]) -> Option<f64> {
    rank_index(level)?;
    finite(finite(allies)?.min(finite(point_cap / points_per_ally)?))
}

/// 花花世界迷人眼。按 `[points_per_ally, allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn added_points(level: u8, [points_per_ally, allies]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(points_per_ally * allies)
}

/// 花花世界迷人眼。按 `[points_per_ally, allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn removed_points(level: u8, [points_per_ally, allies]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite((-points_per_ally) * allies)
}

/// 花花世界迷人眼。按 `[allies, point_cap, points_per_ally]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn updated_allies(level: u8, [allies, point_cap, points_per_ally]: [f64; 3]) -> Option<f64> {
    rank_index(level)?;
    finite(finite(allies)?.min(finite(point_cap / points_per_ally)?))
}

/// 花花世界迷人眼。按 `[allies, previous_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ally_difference(level: u8, [allies, previous_allies]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(allies - previous_allies)
}

/// 花花世界迷人眼。按 `[allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn current_allies(level: u8, [allies]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(allies)
}

/// 花花世界迷人眼。按 `[points_per_ally, ally_difference]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn point_adjustment(level: u8, [points_per_ally, ally_difference]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(points_per_ally * ally_difference)
}

/// 花花世界迷人眼。按 `[ignore_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, [ignore_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite((-ignore_per_stack) * stacks)
}

/// 花花世界迷人眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn elation_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

/// 花花世界迷人眼。按 `[elation_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn elation_bonus(level: u8, [elation_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(elation_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let points_per_ally = 1.0;
    let max_extra_points = 3.0;
    let elation_bonus = [0.2, 0.24, 0.28, 0.32, 0.36][tier];
    let stack_limit = 4.0;
    let ignore_per_stack = [0.05, 0.06, 0.07, 0.08, 0.09][tier];
    let spending_threshold = 4.0;
    crate::light_cones::elation::dazzled_by_a_flowery_world::expand_skill_point_limit([
        [0.48, 0.56, 0.64, 0.72, 0.8][tier],
        points_per_ally,
        max_extra_points,
        elation_bonus,
        stack_limit,
        ignore_per_stack,
        spending_threshold,
    ])
}
