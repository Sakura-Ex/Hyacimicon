// 不息的演算（24004）
use crate::light_cones::support::*;

/// 不息的演算。按 `[target_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_per_target(level: u8, [target_count]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(target_count * [0.04_f64, 0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64][rank])
}

/// 不息的演算。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn target_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 不息的演算。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 不息的演算。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
}

/// 不息的演算。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

/// 不息的演算。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_bonus(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(speed_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let attack_per_target = [0.04, 0.05, 0.06, 0.07, 0.08][tier];
    let target_threshold = 3.0;
    let speed_ratio = [0.08, 0.1, 0.12, 0.14, 0.16][tier];
    let duration_turns = 1.0;
    crate::light_cones::erudition::eternal_calculus::count_attack_targets([
        [0.08, 0.09, 0.1, 0.11, 0.12][tier],
        attack_per_target,
        target_threshold,
        speed_ratio,
        duration_turns,
    ])
}
