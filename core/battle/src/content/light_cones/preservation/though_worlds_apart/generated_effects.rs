// 纵然山河万程（23051）
use crate::light_cones::support::*;

/// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
}

/// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn extra_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_healing(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
}

/// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn lowest_ally_healing(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
}

/// 纵然山河万程。按 `[base_damage, extra_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_damage(level: u8, [base_damage, extra_damage]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(base_damage + extra_damage)
}

/// 纵然山河万程。按 `[base_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn normal_damage(level: u8, [base_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(base_damage)
}

/// 纵然山河万程。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let damage_bonus = [0.24, 0.3, 0.36, 0.42, 0.48][tier];
    let extra_damage = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    let buff_turns = 3.0;
    let team_healing = [0.1, 0.125, 0.15, 0.175, 0.2][tier];
    let extra_healing = [0.1, 0.125, 0.15, 0.175, 0.2][tier];
    crate::light_cones::preservation::though_worlds_apart::heal_and_guard_allies([
        [0.64, 0.8, 0.96, 1.12, 1.28][tier],
        damage_bonus,
        extra_damage,
        buff_turns,
        team_healing,
        extra_healing,
    ])
}
