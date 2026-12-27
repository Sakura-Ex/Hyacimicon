// 重返幽冥（21031）
use crate::light_cones::support::*;

/// 重返幽冥。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn dispel_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let dispel_chance = [0.16, 0.2, 0.24, 0.28, 0.32][tier];
    crate::light_cones::hunt::return_to_darkness::dispel_on_crit([
        [0.12, 0.15, 0.18, 0.21, 0.24][tier],
        dispel_chance,
    ])
}
