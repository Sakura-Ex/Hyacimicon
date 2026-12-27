// 那无数个春天（23029）
use crate::light_cones::support::*;

/// 那无数个春天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.6_f64)
}

/// 那无数个春天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 那无数个春天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn upgraded_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.6_f64)
}

/// 那无数个春天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn upgraded_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 那无数个春天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn upgraded_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(
        [0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64][rank]
            + [0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64][rank],
    )
}

/// 那无数个春天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64][rank])
}

/// 那无数个春天。按 `[upgraded_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, [upgraded_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(upgraded_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let base_chance = 0.6;
    let base_vulnerability = [0.1, 0.12, 0.14, 0.16, 0.18][tier];
    let duration_turns = 2.0;
    let upgrade_chance = 0.6;
    let extra_vulnerability = [0.14, 0.16, 0.18, 0.2, 0.22][tier];
    crate::light_cones::nihility::those_many_springs::upgrade_unarmored([
        [0.6, 0.7, 0.8, 0.9, 1.0][tier],
        base_chance,
        base_vulnerability,
        duration_turns,
        upgrade_chance,
        extra_vulnerability,
    ])
}
