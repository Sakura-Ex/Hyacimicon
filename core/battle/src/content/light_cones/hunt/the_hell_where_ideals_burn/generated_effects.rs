// 理想燃烧的地狱（23046）
use crate::light_cones::support::*;

/// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_per_skill(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
}

/// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn skill_point_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(6_f64)
}

/// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_attack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
}

/// 理想燃烧的地狱。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

/// 理想燃烧的地狱。按 `[attack_per_skill, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stacked_attack(level: u8, [attack_per_skill, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_per_skill * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let point_threshold = 6.0;
    let attack_ratio = [0.4, 0.5, 0.6, 0.7, 0.8][tier];
    let attack_per_skill = [0.1, 0.125, 0.15, 0.175, 0.2][tier];
    let stack_limit = 4.0;
    crate::light_cones::hunt::the_hell_where_ideals_burn::reward_skill_points([
        [0.16, 0.2, 0.24, 0.28, 0.32][tier],
        point_threshold,
        attack_ratio,
        attack_per_skill,
        stack_limit,
    ])
}
