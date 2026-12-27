// 雨天请勿排班（23066）
use crate::light_cones::support::*;

/// 雨天请勿排班。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn snack_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.23_f64, 0.26_f64, 0.29_f64, 0.32_f64][rank])
}

/// 雨天请勿排班。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 雨天请勿排班。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 雨天请勿排班。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

/// 雨天请勿排班。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn snack_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 雨天请勿排班。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hunt_defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - ignore_ratio)
}

/// 雨天请勿排班。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn tide_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 雨天请勿排班。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn tide_defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - ignore_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let attack_ratio = [0.2, 0.23, 0.26, 0.29, 0.32][tier];
    let defense_ignore = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    let extra_ignore = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    crate::light_cones::destruction::no_shifts_on_rainy_days::combine_snacks_and_drinks([
        [0.24, 0.28, 0.32, 0.36, 0.4][tier],
        attack_ratio,
        defense_ignore,
        extra_ignore,
        [0.12, 0.14, 0.16, 0.18, 0.2][tier],
    ])
}
