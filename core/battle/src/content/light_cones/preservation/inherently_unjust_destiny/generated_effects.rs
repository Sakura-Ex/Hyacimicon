// 命运从未公平（23023）
use crate::light_cones::support::*;

/// 命运从未公平。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([1_f64, 1.15_f64, 1.3_f64, 1.45_f64, 1.6_f64][rank])
}

/// 命运从未公平。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 命运从未公平。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.115_f64, 0.13_f64, 0.145_f64, 0.16_f64][rank])
}

/// 命运从未公平。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hit_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.115_f64, 0.13_f64, 0.145_f64, 0.16_f64][rank])
}

/// 命运从未公平。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 命运从未公平。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.46_f64, 0.52_f64, 0.58_f64, 0.64_f64][rank])
}

/// 命运从未公平。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 命运从未公平。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_damage = [0.4, 0.46, 0.52, 0.58, 0.64][tier];
    let crit_turns = 2.0;
    let base_chance = [1.0, 1.15, 1.3, 1.45, 1.6][tier];
    let vulnerability = [0.1, 0.115, 0.13, 0.145, 0.16][tier];
    let duration_turns = 2.0;
    crate::light_cones::preservation::inherently_unjust_destiny::expose_on_follow_up([
        [0.4, 0.46, 0.52, 0.58, 0.64][tier],
        crit_damage,
        crit_turns,
        base_chance,
        vulnerability,
        duration_turns,
    ])
}
