// 棺的回响（23008）
use crate::light_cones::support::*;

/// 棺的回响。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn flat_speed(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([12_f64, 14_f64, 16_f64, 18_f64, 20_f64][rank])
}

/// 棺的回响。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn target_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 棺的回响。按 `[targets]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_target_count(level: u8, [targets]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(targets + 1_f64)
}

/// 棺的回响。按 `[targets]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_energy(level: u8, [targets]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(targets * [3_f64, 3.5_f64, 4_f64, 4.5_f64, 5_f64][rank])
}

/// 棺的回响。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_speed(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([12_f64, 14_f64, 16_f64, 18_f64, 20_f64][rank])
}

/// 棺的回响。按 `[flat_speed]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn speed_bonus(level: u8, [flat_speed]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(flat_speed)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let team_speed = [12.0, 14.0, 16.0, 18.0, 20.0][tier];
    let restored_energy = [3.0, 3.5, 4.0, 4.5, 5.0][tier];
    let target_limit = 3.0;
    crate::light_cones::abundance::echoes_of_the_coffin::reward_targets_and_ultimate([
        [0.24, 0.28, 0.32, 0.36, 0.4][tier],
        team_speed,
        restored_energy,
        target_limit,
    ])
}
