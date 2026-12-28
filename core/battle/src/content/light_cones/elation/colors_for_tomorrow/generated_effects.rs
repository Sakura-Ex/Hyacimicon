// 献给明日的色彩（23055）
use crate::light_cones::support::*;

/// 献给明日的色彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_healing(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
}

/// 献给明日的色彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn fixed_energy_restored(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(10_f64)
}

/// 献给明日的色彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 献给明日的色彩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_taken(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.22_f64, 0.275_f64, 0.33_f64, 0.385_f64, 0.44_f64][rank])
}

/// 献给明日的色彩。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let restored_energy = 10.0;
    let duration_turns = 3.0;
    let vulnerability = [0.22, 0.275, 0.33, 0.385, 0.44][tier];
    let healing_ratio = [0.1, 0.125, 0.15, 0.175, 0.2][tier];
    crate::light_cones::elation::colors_for_tomorrow::heal_and_expose([
        [0.48, 0.6, 0.72, 0.84, 0.96][tier],
        restored_energy,
        duration_turns,
        vulnerability,
        healing_ratio,
    ])
}
