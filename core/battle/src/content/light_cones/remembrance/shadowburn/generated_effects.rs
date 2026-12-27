// 焚影（20021）
use crate::light_cones::support::*;

/// 焚影。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_skill_points(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 焚影。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([12_f64, 14_f64, 16_f64, 18_f64, 20_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let skill_points = 1.0;
    let restored_energy = [12.0, 14.0, 16.0, 18.0, 20.0][tier];
    crate::light_cones::remembrance::shadowburn::reward_first_summon([
        skill_points,
        restored_energy,
    ])
}
