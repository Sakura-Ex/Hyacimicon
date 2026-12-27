// 匿影（20018）
use crate::light_cones::support::*;

/// 匿影。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn additional_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.75_f64, 0.9_f64, 1.05_f64, 1.2_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let damage_ratio = [0.6, 0.75, 0.9, 1.05, 1.2][tier];
    crate::light_cones::nihility::hidden_shadow::empower_next_basic([damage_ratio])
}
