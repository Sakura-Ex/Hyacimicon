// 如泥酣眠（23012）
use crate::light_cones::support::*;

/// 如泥酣眠。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 如泥酣眠。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cooldown_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64 - 1_f64)
}

/// 如泥酣眠。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_rate = [0.36, 0.42, 0.48, 0.54, 0.6][tier];
    let duration_turns = 1.0;
    let cooldown_turns = 3.0;
    crate::light_cones::hunt::sleep_like_the_dead::reward_noncritical_hit([
        [0.3, 0.35, 0.4, 0.45, 0.5][tier],
        crit_rate,
        duration_turns,
        cooldown_turns,
    ])
}
