// 当她决定看见（23054）
use crate::light_cones::support::*;

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.11_f64, 0.12_f64, 0.13_f64, 0.14_f64][rank])
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.375_f64, 0.45_f64, 0.525_f64, 0.6_f64][rank])
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn energy_regeneration(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_rate(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.11_f64, 0.12_f64, 0.13_f64, 0.14_f64][rank])
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.375_f64, 0.45_f64, 0.525_f64, 0.6_f64][rank])
}

/// 当她决定看见。按 `[crit_rate]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_crit_rate(level: u8, [crit_rate]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_rate)
}

/// 当她决定看见。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn starting_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(15_f64)
}

/// 当她决定看见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wave_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(15_f64)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_rate = [0.1, 0.11, 0.12, 0.13, 0.14][tier];
    let crit_damage = [0.3, 0.375, 0.45, 0.525, 0.6][tier];
    let duration_turns = 3.0;
    let energy_regeneration = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    let wave_energy = 15.0;
    crate::light_cones::elation::when_she_decided_to_see::grant_good_fortune([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        crit_rate,
        crit_damage,
        duration_turns,
        energy_regeneration,
        wave_energy,
    ])
}
