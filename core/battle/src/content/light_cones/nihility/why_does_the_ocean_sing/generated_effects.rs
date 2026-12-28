// 海洋为何而歌（23047）
use crate::light_cones::support::*;

/// 海洋为何而歌。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn debuff_chance(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.8_f64)
}

/// 海洋为何而歌。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 海洋为何而歌。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability_per_debuff(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.05_f64, 0.0625_f64, 0.075_f64, 0.0875_f64, 0.1_f64][rank])
}

/// 海洋为何而歌。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn debuff_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(6_f64)
}

/// 海洋为何而歌。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
}

/// 海洋为何而歌。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 海洋为何而歌。按 `[total_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn dot_vulnerability(level: u8, [total_bonus]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_bonus)
}

/// 海洋为何而歌。按 `[duration]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn buff_duration(level: u8, [duration]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(duration)
}

/// 海洋为何而歌。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn buff_speed(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(speed_ratio)
}

/// 海洋为何而歌。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cap_threshold(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(debuff_limit)
}

/// 海洋为何而歌。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn capped_count(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(debuff_limit)
}

/// 海洋为何而歌。按 `[vulnerability_per_debuff, debuff_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_taken(level: u8, [vulnerability_per_debuff, debuff_count]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(vulnerability_per_debuff * debuff_count)
}

/// 海洋为何而歌。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_bonus(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(speed_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let base_chance = 0.8;
    let duration_turns = 3.0;
    let damage_per_debuff = [0.05, 0.0625, 0.075, 0.0875, 0.1][tier];
    let debuff_limit = 6.0;
    let speed_ratio = [0.1, 0.125, 0.15, 0.175, 0.2][tier];
    let speed_turns = 3.0;
    crate::light_cones::nihility::why_does_the_ocean_sing::count_own_debuffs([
        [0.4, 0.45, 0.5, 0.55, 0.6][tier],
        base_chance,
        duration_turns,
        damage_per_debuff,
        debuff_limit,
        speed_ratio,
        speed_turns,
    ])
}
