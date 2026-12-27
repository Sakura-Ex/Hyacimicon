// 美梦小镇大冒险（21036）
use crate::light_cones::support::*;

/// 美梦小镇大冒险。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn basic_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 美梦小镇大冒险。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn skill_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 美梦小镇大冒险。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let attack_type_damage = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    crate::light_cones::harmony::dreamville_adventure::share_last_attack_type([attack_type_damage])
}
