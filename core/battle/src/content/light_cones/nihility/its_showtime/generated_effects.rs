// 好戏开演（21041）
use crate::light_cones::support::*;

/// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn effect_hit_rate_max(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.8_f64)
}

/// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn effect_hit_rate_min(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.8_f64)
}

/// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 好戏开演。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64, 0.1_f64][rank] * stacks)
}

/// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let damage_per_stack = [0.06, 0.07, 0.08, 0.09, 0.1][tier];
    let stack_limit = 3.0;
    let buff_turns = 1.0;
    let hit_rate_threshold = 0.8;
    let attack_ratio = [0.2, 0.24, 0.28, 0.32, 0.36][tier];
    crate::light_cones::nihility::its_showtime::stack_tricks([
        damage_per_stack,
        stack_limit,
        buff_turns,
        hit_rate_threshold,
        attack_ratio,
    ])
}
