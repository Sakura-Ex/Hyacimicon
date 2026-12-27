// 向着不可追问处（23037）
use crate::light_cones::support::*;

/// 向着不可追问处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 向着不可追问处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn energy_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(140_f64)
}

/// 向着不可追问处。按 `[energy_used, energy_change]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn total_energy_used(level: u8, [energy_used, energy_change]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(energy_used - energy_change)
}

/// 向着不可追问处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn skill_and_ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.7_f64, 0.8_f64, 0.9_f64, 1_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let energy_threshold = 140.0;
    let damage_bonus = [0.6, 0.7, 0.8, 0.9, 1.0][tier];
    let buff_turns = 3.0;
    crate::light_cones::erudition::into_the_unreachable_veil::refund_points_after_ultimate([
        [0.12, 0.14, 0.16, 0.18, 0.2][tier],
        2.0,
        energy_threshold,
        damage_bonus,
        buff_turns,
    ])
}
