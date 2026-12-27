// 闪亮如她（23067）
use crate::light_cones::support::*;

/// 闪亮如她。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_delay_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - 0.24_f64)
}

/// 闪亮如她。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn action_advance(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.24_f64)
}

/// 闪亮如她。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 闪亮如她。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
}

/// 闪亮如她。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 闪亮如她。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 闪亮如她。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let action_advance = 0.24;
    let crit_damage = [0.4, 0.5, 0.6, 0.7, 0.8][tier];
    let duration_turns = 4.0;
    crate::light_cones::harmony::shine_bright_like_her::advance_and_empower_team([
        [0.36, 0.45, 0.54, 0.63, 0.72][tier],
        action_advance,
        crit_damage,
        duration_turns,
    ])
}
