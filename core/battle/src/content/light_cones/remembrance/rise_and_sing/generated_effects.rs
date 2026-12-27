// 你将起身歌唱（23063）
use crate::light_cones::support::*;

/// 你将起身歌唱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn action_delay(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.3_f64, 0.325_f64, 0.35_f64, 0.375_f64, 0.4_f64][rank])
}

/// 你将起身歌唱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 你将起身歌唱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
}

/// 你将起身歌唱。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_speed(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(speed_ratio)
}

/// 你将起身歌唱。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_speed(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(speed_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let action_advance = [0.3, 0.325, 0.35, 0.375, 0.4][tier];
    let speed_ratio = [0.2, 0.25, 0.3, 0.35, 0.4][tier];
    let duration_turns = 2.0;
    crate::light_cones::remembrance::rise_and_sing::grant_team_speed([
        [0.3, 0.375, 0.45, 0.525, 0.6][tier],
        action_advance,
        speed_ratio,
        duration_turns,
    ])
}
