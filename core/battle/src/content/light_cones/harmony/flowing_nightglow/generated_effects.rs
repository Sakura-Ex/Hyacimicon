// 夜色流光溢彩（23026）
use crate::light_cones::support::*;

/// 夜色流光溢彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(5_f64)
}

/// 夜色流光溢彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn regeneration_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.03_f64, 0.035_f64, 0.04_f64, 0.044999998_f64, 0.05_f64][rank])
}

/// 夜色流光溢彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 夜色流光溢彩。按 `[regeneration_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stacked_regeneration(level: u8, [regeneration_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(regeneration_per_stack * stacks)
}

/// 夜色流光溢彩。按 `[regeneration_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn energy_regeneration(level: u8, [regeneration_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(regeneration_ratio)
}

/// 夜色流光溢彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.48_f64, 0.6_f64, 0.72_f64, 0.84_f64, 0.96_f64][rank])
}

/// 夜色流光溢彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
}

/// 夜色流光溢彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
}

/// 夜色流光溢彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn joining_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
}

/// 夜色流光溢彩。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let regeneration_per_stack = [0.03, 0.035, 0.04, 0.044999998, 0.05][tier];
    let stack_limit = 5.0;
    let team_damage = [0.24, 0.28, 0.32, 0.36, 0.4][tier];
    let attack_ratio = [0.48, 0.6, 0.72, 0.84, 0.96][tier];
    let duration_turns = 1.0;
    crate::light_cones::harmony::flowing_nightglow::consume_cantillation([
        regeneration_per_stack,
        stack_limit,
        team_damage,
        attack_ratio,
        duration_turns,
    ])
}
