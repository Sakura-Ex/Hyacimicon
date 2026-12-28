// 当第一声「阿哈」响起（23065）
use crate::light_cones::support::*;

/// 当第一声「阿哈」响起。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cooldown_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 当第一声「阿哈」响起。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn punchlines_gained(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([10_f64, 12_f64, 14_f64, 16_f64, 18_f64][rank])
}

/// 当第一声「阿哈」响起。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
}

/// 当第一声「阿哈」响起。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0_f64 - ignore_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let punchlines = [10.0, 12.0, 14.0, 16.0, 18.0][tier];
    let duration_turns = 1.0;
    let defense_ignore = [0.16, 0.18, 0.2, 0.22, 0.24][tier];
    crate::light_cones::elation::upon_the_first_echo_of_aha::reward_single_ally_skill([
        [12.0, 14.0, 16.0, 18.0, 20.0][tier],
        punchlines,
        duration_turns,
        defense_ignore,
    ])
}
