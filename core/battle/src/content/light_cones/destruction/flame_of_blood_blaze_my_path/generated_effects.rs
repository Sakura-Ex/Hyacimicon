// 血火啊，燃烧前路（23039）
use crate::light_cones::support::*;

/// 血火啊，燃烧前路。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 血火啊，燃烧前路。按 `[hp_change]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn consumed_hp(level: u8, [hp_change]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - hp_change)
}

/// 血火啊，燃烧前路。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(500_f64)
}

/// 血火啊，燃烧前路。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(
        [0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank]
            + [0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank],
    )
}

/// 血火啊，燃烧前路。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
}

/// 血火啊，燃烧前路。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hp_cost_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.06_f64, 0.065_f64, 0.07_f64, 0.075_f64, 0.08_f64][rank])
}

/// 血火啊，燃烧前路。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn preview_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
}

/// 血火啊，燃烧前路。按 `[max_hp]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hp_cost(level: u8, [max_hp]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(max_hp * [0.06_f64, 0.065_f64, 0.07_f64, 0.075_f64, 0.08_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let hp_cost_ratio = [0.06, 0.065, 0.07, 0.075, 0.08][tier];
    let damage_bonus = [0.3, 0.35, 0.4, 0.45, 0.5][tier];
    let hp_threshold = 500.0;
    let extra_damage = [0.3, 0.35, 0.4, 0.45, 0.5][tier];
    crate::light_cones::destruction::flame_of_blood_blaze_my_path::consume_hp_for_damage([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        hp_cost_ratio,
        damage_bonus,
        hp_threshold,
        extra_damage,
        [0.2, 0.25, 0.3, 0.35, 0.4][tier],
    ])
}
