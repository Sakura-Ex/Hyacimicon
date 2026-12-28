// 飞向粉色的明天（22006）
use crate::light_cones::support::*;

/// 飞向粉色的明天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_basic_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.7_f64, 0.8_f64, 0.9_f64, 1_f64][rank])
}

/// 飞向粉色的明天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let team_damage = [0.08, 0.1, 0.12, 0.14, 0.16][tier];
    let enhanced_basic_damage = [0.6, 0.7, 0.8, 0.9, 1.0][tier];
    crate::light_cones::remembrance::fly_into_a_pink_tomorrow::empower_trailblazer([
        [0.12, 0.15, 0.18, 0.21, 0.24][tier],
        team_damage,
        enhanced_basic_damage,
    ])
}
