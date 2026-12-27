// 与行星相会（21011）
use crate::light_cones::support::*;

/// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn physical_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn fire_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ice_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn lightning_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wind_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn quantum_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn imaginary_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let matching_damage = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    crate::light_cones::harmony::planetary_rendezvous::share_matching_element([matching_damage])
}
