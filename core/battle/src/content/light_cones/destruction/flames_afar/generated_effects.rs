// 在火的远处（21038）
use crate::light_cones::support::*;

/// 在火的远处。按 `[previous_loss, hit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn accumulated_loss(level: u8, [previous_loss, hit_damage]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(previous_loss + hit_damage)
}

/// 在火的远处。按 `[max_hp]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cost_threshold(level: u8, [max_hp]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite((-0.25_f64) * max_hp)
}

/// 在火的远处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cost_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 在火的远处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cost_healing(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.15_f64)
}

/// 在火的远处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cost_cooldown(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64 - 1_f64)
}

/// 在火的远处。按 `[max_hp]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn loss_threshold(level: u8, [max_hp]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(0.25_f64 * max_hp)
}

/// 在火的远处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn loss_duration(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 在火的远处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn loss_healing(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(0.15_f64)
}

/// 在火的远处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn loss_cooldown(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64 - 1_f64)
}

/// 在火的远处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.25_f64, 0.3125_f64, 0.375_f64, 0.4375_f64, 0.5_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let hp_loss_threshold = 0.25;
    let damage_bonus = [0.25, 0.3125, 0.375, 0.4375, 0.5][tier];
    let healing_ratio = 0.15;
    let buff_turns = 2.0;
    let cooldown_turns = 3.0;
    crate::light_cones::destruction::flames_afar::recover_after_hp_loss([
        hp_loss_threshold,
        damage_bonus,
        healing_ratio,
        buff_turns,
        cooldown_turns,
    ])
}
