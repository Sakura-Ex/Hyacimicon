// 时节不居（23013）
use crate::light_cones::support::*;

/// 时节不居。按 `[stored_healing]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn additional_damage(level: u8, [stored_healing]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(stored_healing * [0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank])
}

/// 时节不居。按 `[stored_healing, healing]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn accumulated_healing(level: u8, [stored_healing, healing]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(stored_healing + healing)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let damage_per_healing = [0.36, 0.42, 0.48, 0.54, 0.6][tier];
    crate::light_cones::abundance::time_waits_for_no_one::store_healing_for_damage([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        [0.12, 0.14, 0.16, 0.18, 0.2][tier],
        damage_per_healing,
    ])
}
