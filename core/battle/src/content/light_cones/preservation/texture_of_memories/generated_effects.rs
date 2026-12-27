// 记忆的质料（24002）
use crate::light_cones::support::*;

/// 记忆的质料。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shielded_damage_reduction(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
}

/// 记忆的质料。按 `[max_hp]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shield_strength(level: u8, [max_hp]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(max_hp * [0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
}

/// 记忆的质料。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 记忆的质料。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shield_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
}

/// 记忆的质料。按 `[shield_value]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stored_shield(level: u8, [shield_value]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(shield_value)
}

/// 记忆的质料。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cooldown_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 记忆的质料。按 `[max_hp, shield_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shield_value(level: u8, [max_hp, shield_ratio]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(max_hp * shield_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let shield_ratio = [0.16, 0.2, 0.24, 0.28, 0.32][tier];
    let shield_turns = 2.0;
    let cooldown_turns = 3.0;
    let damage_reduction = [0.12, 0.15, 0.18, 0.21, 0.24][tier];
    crate::light_cones::preservation::texture_of_memories::shield_when_attacked([
        [0.08, 0.1, 0.12, 0.14, 0.16][tier],
        shield_ratio,
        shield_turns,
        cooldown_turns,
        damage_reduction,
    ])
}
