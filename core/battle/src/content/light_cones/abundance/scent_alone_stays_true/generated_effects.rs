// 唯有香如故（23032）
use crate::light_cones::support::*;

/// 唯有香如故。按 `[break_effect, excluded_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn net_break_effect(level: u8, [break_effect, excluded_bonus]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(break_effect - excluded_bonus)
}

/// 唯有香如故。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn break_effect_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1.5_f64)
}

/// 唯有香如故。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 唯有香如故。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(
        [0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64][rank]
            + [0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank],
    )
}

/// 唯有香如故。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 唯有香如故。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64][rank])
}

/// 唯有香如故。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let base_vulnerability = [0.1, 0.12, 0.14, 0.16, 0.18][tier];
    let break_threshold = 1.5;
    let extra_vulnerability = [0.08, 0.1, 0.12, 0.14, 0.16][tier];
    let duration_turns = 2.0;
    crate::light_cones::abundance::scent_alone_stays_true::apply_woefree([
        [0.6, 0.7, 0.8, 0.9, 1.0][tier],
        base_vulnerability,
        break_threshold,
        extra_vulnerability,
        duration_turns,
    ])
}
