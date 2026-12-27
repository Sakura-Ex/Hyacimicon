// 生命当付之一炬（23041）
use crate::light_cones::support::*;

/// 生命当付之一炬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(10_f64)
}

/// 生命当付之一炬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.7_f64, 0.8_f64, 0.9_f64, 1_f64][rank])
}

/// 生命当付之一炬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 生命当付之一炬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_reduction(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 生命当付之一炬。按 `[reduction]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, [reduction]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - reduction)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let defense_reduction = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    let damage_bonus = [0.6, 0.7, 0.8, 0.9, 1.0][tier];
    let duration_turns = 2.0;
    let restored_energy = 10.0;
    crate::light_cones::erudition::life_should_be_cast_to_flames::reward_skill_and_ultimate([
        0.0,
        defense_reduction,
        damage_bonus,
        duration_turns,
        restored_energy,
    ])
}
