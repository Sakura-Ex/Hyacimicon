// 忍法帖•缭乱破魔（23033）
use crate::light_cones::support::*;

/// 忍法帖•缭乱破魔。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn starting_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([30_f64, 32.5_f64, 35_f64, 37.5_f64, 40_f64][rank])
}

/// 忍法帖•缭乱破魔。按 `[basic_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_basic_count(level: u8, [basic_count]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(basic_count + 1_f64)
}

/// 忍法帖•缭乱破魔。按 `[basic_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn remaining_basics(level: u8, [basic_count]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(basic_count - 1_f64)
}

/// 忍法帖•缭乱破魔。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn action_delay(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.5_f64, 0.55_f64, 0.6_f64, 0.65_f64, 0.7_f64][rank])
}

/// 忍法帖•缭乱破魔。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn normalized_delay(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.5_f64, 0.55_f64, 0.6_f64, 0.65_f64, 0.7_f64][rank])
}

/// 忍法帖•缭乱破魔。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn preview_delay(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.5_f64, 0.55_f64, 0.6_f64, 0.65_f64, 0.7_f64][rank])
}

/// 忍法帖•缭乱破魔。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn bonus_action_delay(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.5_f64, 0.55_f64, 0.6_f64, 0.65_f64, 0.7_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let starting_energy = [30.0, 32.5, 35.0, 37.5, 40.0][tier];
    let action_advance = [0.5, 0.55, 0.6, 0.65, 0.7][tier];
    crate::light_cones::erudition::ninjutsu_inscription_dazzling_evilbreaker::advance_after_basics(
        [
            [0.6, 0.7, 0.8, 0.9, 1.0][tier],
            starting_energy,
            action_advance,
        ],
    )
}
