// 没有回报的加冕（23045）
use crate::light_cones::support::*;

/// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
}

/// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn energy_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(300_f64)
}

/// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn energy_refund_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.1_f64)
}

/// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn extra_attack_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn extra_attack_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
}

/// 没有回报的加冕。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

/// 没有回报的加冕。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn extra_attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let attack_ratio = [0.4, 0.5, 0.6, 0.7, 0.8][tier];
    let energy_threshold = 300.0;
    let attack_duration = 2.0;
    let energy_refund_ratio = 0.1;
    let extra_attack_ratio = [0.4, 0.5, 0.6, 0.7, 0.8][tier];
    crate::light_cones::destruction::a_thankless_coronation::crown_ultimate([
        [0.36, 0.45, 0.54, 0.63, 0.72][tier],
        attack_ratio,
        energy_threshold,
        attack_duration,
        energy_refund_ratio,
        extra_attack_ratio,
    ])
}
