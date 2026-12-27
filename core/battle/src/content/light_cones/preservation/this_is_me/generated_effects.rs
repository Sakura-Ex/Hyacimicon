// 这就是我啦！（21030）
use crate::light_cones::support::*;

/// 这就是我啦！。按 `[defense]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_flat_damage(level: u8, [defense]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.75_f64, 0.9_f64, 1.05_f64, 1.2_f64][rank] * defense)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let defense_ratio = [0.6, 0.75, 0.9, 1.05, 1.2][tier];
    crate::light_cones::preservation::this_is_me::add_defense_damage([
        [0.16, 0.2, 0.24, 0.28, 0.32][tier],
        defense_ratio,
    ])
}
