// 所见即我（23062）
use crate::light_cones::support::*;

/// 所见即我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 所见即我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
}

/// 所见即我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 所见即我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
}

/// 所见即我。按 `[energy_change]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn spent_energy(level: u8, [energy_change]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(-energy_change)
}

/// 所见即我。按 `[energy_spent]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn energy_cost(level: u8, [energy_spent]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(energy_spent)
}

/// 所见即我。按 `[energy_spent]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn uncapped_damage(level: u8, [energy_spent]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(
        [
            0.0019999999_f64,
            0.0025000002_f64,
            0.0029999998_f64,
            0.0035_f64,
            0.0039999997_f64,
        ][rank]
            * energy_spent,
    )
}

/// 所见即我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.72_f64, 0.9_f64, 1.08_f64, 1.26_f64, 1.44_f64][rank])
}

/// 所见即我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_cap(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.72_f64, 0.9_f64, 1.08_f64, 1.26_f64, 1.44_f64][rank])
}

/// 所见即我。按 `[energy_spent]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_damage(level: u8, [energy_spent]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(
        [
            0.0019999999_f64,
            0.0025000002_f64,
            0.0029999998_f64,
            0.0035_f64,
            0.0039999997_f64,
        ][rank]
            * energy_spent,
    )
}

/// 所见即我。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 所见即我。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 所见即我。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let damage_per_energy = [
        0.0019999999,
        0.0025000002,
        0.0029999998,
        0.0035,
        0.0039999997,
    ][tier];
    let duration_turns = 3.0;
    let crit_damage = [0.24, 0.3, 0.36, 0.42, 0.48][tier];
    let damage_cap = [0.72, 0.9, 1.08, 1.26, 1.44][tier];
    crate::light_cones::destruction::i_am_as_you_behold::convert_spent_energy([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        [0.1, 0.125, 0.15, 0.175, 0.2][tier],
        damage_per_energy,
        duration_turns,
        crit_damage,
        damage_cap,
    ])
}
