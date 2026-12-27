// 当一颗星照亮夜空（23060）
use crate::light_cones::support::*;

/// 当一颗星照亮夜空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(6_f64)
}

/// 当一颗星照亮夜空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 当一颗星照亮夜空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn assist_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
}

/// 当一颗星照亮夜空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
}

/// 当一颗星照亮夜空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 当一颗星照亮夜空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.32_f64, 0.36_f64, 0.4_f64, 0.44_f64, 0.48_f64][rank])
}

/// 当一颗星照亮夜空。按 `[stack_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn full_stack_threshold(level: u8, [stack_limit]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(stack_limit)
}

/// 当一颗星照亮夜空。按 `[assist_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn full_stack_assist_damage(level: u8, [assist_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(assist_per_stack * stacks)
}

/// 当一颗星照亮夜空。按 `[ultimate_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_damage(level: u8, [ultimate_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(ultimate_per_stack * stacks)
}

/// 当一颗星照亮夜空。按 `[assist_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn assist_damage(level: u8, [assist_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(assist_per_stack * stacks)
}

/// 当一颗星照亮夜空。按 `[stack_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stored_threshold(level: u8, [stack_limit]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(stack_limit)
}

/// 当一颗星照亮夜空。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - ignore_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let restored_energy = 6.0;
    let stack_limit = 3.0;
    let assist_per_stack = [0.2, 0.25, 0.3, 0.35, 0.4][tier];
    let ultimate_threshold = 3.0;
    let ultimate_per_stack = [0.2, 0.25, 0.3, 0.35, 0.4][tier];
    let defense_ignore = [0.32, 0.36, 0.4, 0.44, 0.48][tier];
    crate::light_cones::erudition::a_star_that_lights_the_night::stack_assist_damage([
        0.0,
        restored_energy,
        stack_limit,
        assist_per_stack,
        ultimate_threshold,
        ultimate_per_stack,
        defense_ignore,
    ])
}
