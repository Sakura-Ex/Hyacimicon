// 她已闭上双眼（23011）
use crate::light_cones::support::*;

/// 她已闭上双眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 她已闭上双眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_after_hp_loss(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.09_f64, 0.105_f64, 0.12_f64, 0.135_f64, 0.15_f64][rank])
}

/// 她已闭上双眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wave_healing(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.8_f64, 0.85_f64, 0.9_f64, 0.95_f64, 1_f64][rank])
}

/// 她已闭上双眼。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let team_damage = [0.09, 0.105, 0.12, 0.135, 0.15][tier];
    let lost_hp_healing = [0.8, 0.85, 0.9, 0.95, 1.0][tier];
    let buff_turns = 2.0;
    crate::light_cones::preservation::she_already_shut_her_eyes::heal_each_wave([
        [0.24, 0.28, 0.32, 0.36, 0.4][tier],
        team_damage,
        lost_hp_healing,
        [0.12, 0.14, 0.16, 0.18, 0.2][tier],
        buff_turns,
    ])
}
