// 灼尽炼狱的新骸（23059）
use crate::light_cones::support::*;

/// 灼尽炼狱的新骸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn turn_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(20_f64)
}

/// 灼尽炼狱的新骸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 灼尽炼狱的新骸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.375_f64, 0.45_f64, 0.525_f64, 0.6_f64][rank])
}

/// 灼尽炼狱的新骸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn extra_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.375_f64, 0.45_f64, 0.525_f64, 0.6_f64][rank])
}

/// 灼尽炼狱的新骸。按 `[base_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn target_crit_damage(level: u8, [base_bonus]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(base_bonus)
}

/// 灼尽炼狱的新骸。按 `[extra_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wearer_crit_damage(level: u8, [extra_bonus]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(extra_bonus)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let turn_energy = 20.0;
    let duration_turns = 2.0;
    let crit_damage = [0.3, 0.375, 0.45, 0.525, 0.6][tier];
    let extra_crit_damage = [0.3, 0.375, 0.45, 0.525, 0.6][tier];
    crate::light_cones::nihility::reforged_in_hellfire::grant_energy_and_mark([
        [0.3, 0.375, 0.45, 0.525, 0.6][tier],
        turn_energy,
        duration_turns,
        crit_damage,
        extra_crit_damage,
    ])
}
