// 决心如汗珠般闪耀（21015）
use crate::light_cones::support::*;

/// 决心如汗珠般闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ensnare_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.7_f64, 0.8_f64, 0.9_f64, 1_f64][rank])
}

/// 决心如汗珠般闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 决心如汗珠般闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.12_f64, 0.13_f64, 0.14_f64, 0.15_f64, 0.16_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let base_chance = [0.6, 0.7, 0.8, 0.9, 1.0][tier];
    let defense_reduction = [0.12, 0.13, 0.14, 0.15, 0.16][tier];
    let duration_turns = 1.0;
    crate::light_cones::nihility::resolution_shines_as_pearls_of_sweat::ensnare_unmarked_targets([
        base_chance,
        defense_reduction,
        duration_turns,
    ])
}
