// 让告别，更美一些（23040）
use crate::light_cones::support::*;

/// 让告别，更美一些。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn action_delay(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 让告别，更美一些。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 让告别，更美一些。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
}

/// 让告别，更美一些。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 让告别，更美一些。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wearer_defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(-ignore_ratio)
}

/// 让告别，更美一些。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_defense_ignore(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(ignore_ratio)
}

/// 让告别，更美一些。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn sprite_defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(-ignore_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let defense_ignore = [0.3, 0.35, 0.4, 0.45, 0.5][tier];
    let duration_turns = 2.0;
    let action_advance = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    crate::light_cones::remembrance::make_farewells_more_beautiful::advance_after_sprite_exit([
        [0.3, 0.375, 0.45, 0.525, 0.6][tier],
        defense_ignore,
        duration_turns,
        action_advance,
    ])
}
