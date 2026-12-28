// 重塑时光之忆（23022）
use crate::light_cones::support::*;

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wind_shear_hit_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wind_shear_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wind_shear_attack_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wind_shear_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.072_f64, 0.078999996_f64, 0.086_f64, 0.093_f64, 0.1_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wind_shear_stored_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn bleed_hit_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn bleed_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn bleed_attack_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn bleed_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.072_f64, 0.078999996_f64, 0.086_f64, 0.093_f64, 0.1_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn bleed_stored_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_hit_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_attack_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.072_f64, 0.078999996_f64, 0.086_f64, 0.093_f64, 0.1_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_stored_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shock_hit_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shock_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shock_attack_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shock_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.072_f64, 0.078999996_f64, 0.086_f64, 0.093_f64, 0.1_f64][rank])
}

/// 重塑时光之忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shock_stored_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 重塑时光之忆。按 `[ignore_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn dot_defense_penalty(level: u8, [ignore_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(-(ignore_per_stack * stacks))
}

/// 重塑时光之忆。按 `[attack_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, [attack_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_per_stack * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let attack_per_stack = [0.05, 0.06, 0.07, 0.08, 0.09][tier];
    let ignore_per_stack = [0.072, 0.078999996, 0.086, 0.093, 0.1][tier];
    let stack_limit = 4.0;
    crate::light_cones::nihility::reforged_remembrance::track_damage_over_time_types([
        [0.4, 0.45, 0.5, 0.55, 0.6][tier],
        attack_per_stack,
        ignore_per_stack,
        stack_limit,
    ])
}
