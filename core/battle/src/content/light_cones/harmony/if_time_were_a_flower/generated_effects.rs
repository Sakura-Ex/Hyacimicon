// 如果时间是一朵花（23038）
use crate::light_cones::support::*;

/// 如果时间是一朵花。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn follow_up_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 如果时间是一朵花。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn follow_up_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.48_f64, 0.6_f64, 0.72_f64, 0.84_f64, 0.96_f64][rank])
}

/// 如果时间是一朵花。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn follow_up_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(12_f64)
}

/// 如果时间是一朵花。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 如果时间是一朵花。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.48_f64, 0.6_f64, 0.72_f64, 0.84_f64, 0.96_f64][rank])
}

/// 如果时间是一朵花。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn starting_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(21_f64)
}

/// 如果时间是一朵花。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn aura_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 如果时间是一朵花。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 如果时间是一朵花。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let follow_up_energy = 12.0;
    let duration_turns = 2.0;
    let crit_damage = [0.48, 0.6, 0.72, 0.84, 0.96][tier];
    let starting_energy = 21.0;
    let opening_turns = 2.0;
    crate::light_cones::harmony::if_time_were_a_flower::refresh_omen([
        [0.36, 0.42, 0.48, 0.54, 0.6][tier],
        follow_up_energy,
        duration_turns,
        crit_damage,
        starting_energy,
        opening_turns,
    ])
}
