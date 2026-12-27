// 春水初生（21024）
use crate::light_cones::support::*;

/// 春水初生。按 `[hp_before_hit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn previous_hp(level: u8, [hp_before_hit]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(hp_before_hit)
}

/// 春水初生。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
}

/// 春水初生。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let speed_bonus = [0.08, 0.09, 0.1, 0.11, 0.12][tier];
    let damage_bonus = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    crate::light_cones::hunt::river_flows_in_spring::restore_bonus_after_damage([
        speed_bonus,
        damage_bonus,
    ])
}
