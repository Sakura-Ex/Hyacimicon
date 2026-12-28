// 愿虹光永驻天空（23042）
use crate::light_cones::support::*;

/// 愿虹光永驻天空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn initial_hp_total(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64)
}

/// 愿虹光永驻天空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn additional_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([2.5_f64, 3.125_f64, 3.75_f64, 4.375_f64, 5_f64][rank])
}

/// 愿虹光永驻天空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.18_f64, 0.225_f64, 0.27_f64, 0.315_f64, 0.36_f64][rank])
}

/// 愿虹光永驻天空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 愿虹光永驻天空。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hp_cost_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.01_f64, 0.0125_f64, 0.015_f64, 0.0175_f64, 0.02_f64][rank])
}

/// 愿虹光永驻天空。按 `[max_hp, effective_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hp_cost(level: u8, [max_hp, effective_ratio]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(max_hp * effective_ratio)
}

/// 愿虹光永驻天空。按 `[stored_hp, consumed_hp]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn total_hp_consumed(level: u8, [stored_hp, consumed_hp]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(stored_hp + consumed_hp)
}

/// 愿虹光永驻天空。按 `[stored_hp, damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn additional_damage(level: u8, [stored_hp, damage_ratio]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(stored_hp * damage_ratio)
}

/// 愿虹光永驻天空。按 `[duration]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability_duration(level: u8, [duration]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(duration)
}

/// 愿虹光永驻天空。按 `[vulnerability_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_vulnerability(level: u8, [vulnerability_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(vulnerability_ratio)
}

/// 愿虹光永驻天空。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let hp_cost_ratio = [0.01, 0.0125, 0.015, 0.0175, 0.02][tier];
    let vulnerability = [0.18, 0.225, 0.27, 0.315, 0.36][tier];
    let duration_turns = 2.0;
    let additional_damage_ratio = [2.5, 3.125, 3.75, 4.375, 5.0][tier];
    crate::light_cones::remembrance::long_may_rainbows_adorn_the_sky::spend_team_hp([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        hp_cost_ratio,
        0.0,
        vulnerability,
        duration_turns,
        additional_damage_ratio,
    ])
}
