// 宇宙市场趋势（21016）
use crate::light_cones::support::*;

/// 宇宙市场趋势。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([1_f64, 1.05_f64, 1.1_f64, 1.15_f64, 1.2_f64][rank])
}

/// 宇宙市场趋势。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 宇宙市场趋势。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
}

/// 宇宙市场趋势。按 `[base_ratio, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_ratio(level: u8, [base_ratio, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(base_ratio * stacks)
}

/// 宇宙市场趋势。按 `[flat_damage, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_flat(level: u8, [flat_damage, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(flat_damage * stacks)
}

/// 宇宙市场趋势。按 `[defense_ratio, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn burn_defense_ratio(level: u8, [defense_ratio, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(defense_ratio * stacks)
}

/// 宇宙市场趋势。按 `[multiplier, base_ratio, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn triggered_ratio(level: u8, [multiplier, base_ratio, stacks]: [f64; 3]) -> Option<f64> {
    rank_index(level)?;
    finite((multiplier * base_ratio) * stacks)
}

/// 宇宙市场趋势。按 `[multiplier, flat_damage, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn triggered_flat(level: u8, [multiplier, flat_damage, stacks]: [f64; 3]) -> Option<f64> {
    rank_index(level)?;
    finite((multiplier * flat_damage) * stacks)
}

/// 宇宙市场趋势。按 `[multiplier, defense_ratio, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn triggered_defense_ratio(
    level: u8,
    [multiplier, defense_ratio, stacks]: [f64; 3],
) -> Option<f64> {
    rank_index(level)?;
    finite((multiplier * defense_ratio) * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let burn_chance = [1.0, 1.05, 1.1, 1.15, 1.2][tier];
    let defense_ratio = [0.4, 0.5, 0.6, 0.7, 0.8][tier];
    let duration_turns = 2.0;
    crate::light_cones::preservation::trend_of_the_universal_market::burn_attacker([
        [0.16, 0.2, 0.24, 0.28, 0.32][tier],
        burn_chance,
        defense_ratio,
        duration_turns,
    ])
}
