// 勿忘她的火焰（23050）
use crate::light_cones::support::*;

/// 勿忘她的火焰。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn break_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 勿忘她的火焰。按 `[break_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wearer_bonus(level: u8, [break_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(break_ratio)
}

/// 勿忘她的火焰。按 `[break_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn initiator_bonus(level: u8, [break_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(break_ratio)
}

/// 勿忘她的火焰。按 `[break_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn fallback_ally_bonus(level: u8, [break_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(break_ratio)
}

/// 勿忘她的火焰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_skill_points(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 勿忘她的火焰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn break_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.32_f64, 0.42_f64, 0.52_f64, 0.62_f64, 0.72_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let break_damage = [0.32, 0.42, 0.52, 0.62, 0.72][tier];
    crate::light_cones::nihility::never_forget_her_flame::share_break_bonus([
        [0.6, 0.75, 0.9, 1.05, 1.2][tier],
        break_damage,
    ])
}
