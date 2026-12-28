// 银河沦陷日（21040）
use crate::light_cones::support::*;

/// 银河沦陷日。按 `[previous_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn matching_targets(level: u8, [previous_count]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(previous_count + 1_f64)
}

/// 银河沦陷日。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 银河沦陷日。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_damage = [0.2, 0.25, 0.3, 0.35, 0.4][tier];
    let duration_turns = 2.0;
    crate::light_cones::erudition::the_day_the_cosmos_fell::reward_matching_weaknesses([
        [0.16, 0.18, 0.2, 0.22, 0.24][tier],
        crit_damage,
        duration_turns,
    ])
}
