// 欢迎来到银河城（23057）
use crate::light_cones::support::*;

/// 欢迎来到银河城。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(0_f64 - [0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
}

/// 欢迎来到银河城。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn basic_attack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 欢迎来到银河城。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn punchlines_gained(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([20_f64, 25_f64, 30_f64, 35_f64, 40_f64][rank])
}

/// 欢迎来到银河城。按 `[basic_attacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn remaining_basics(level: u8, [basic_attacks]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(basic_attacks - 1_f64)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let defense_ignore = [0.2, 0.24, 0.28, 0.32, 0.36][tier];
    let punchlines = [20.0, 25.0, 30.0, 35.0, 40.0][tier];
    let basic_limit = 3.0;
    crate::light_cones::elation::welcome_to_the_cosmic_city::reset_after_basics([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        defense_ignore,
        punchlines,
        basic_limit,
    ])
}
