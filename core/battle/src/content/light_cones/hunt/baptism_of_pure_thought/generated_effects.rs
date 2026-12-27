// 纯粹思维的洗礼（23020）
use crate::light_cones::support::*;

/// 纯粹思维的洗礼。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn cap_threshold(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(debuff_limit)
}

/// 纯粹思维的洗礼。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn capped_count(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(debuff_limit)
}

/// 纯粹思维的洗礼。按 `[crit_damage_per_debuff, debuff_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(
    level: u8,
    [crit_damage_per_debuff, debuff_count]: [f64; 2],
) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage_per_debuff * debuff_count)
}

/// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank])
}

/// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(2_f64)
}

/// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank])
}

/// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
}

/// 纯粹思维的洗礼。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn follow_up_defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(-ignore_ratio)
}

/// 纯粹思维的洗礼。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_per_debuff(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
}

/// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn debuff_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_per_debuff = [0.08, 0.09, 0.1, 0.11, 0.12][tier];
    let debuff_limit = 3.0;
    let damage_bonus = [0.36, 0.42, 0.48, 0.54, 0.6][tier];
    let defense_ignore = [0.24, 0.28, 0.32, 0.36, 0.4][tier];
    let duration_turns = 2.0;
    crate::light_cones::hunt::baptism_of_pure_thought::start_debate([
        [0.2, 0.23, 0.26, 0.29, 0.32][tier],
        crit_per_debuff,
        debuff_limit,
        damage_bonus,
        defense_ignore,
        duration_turns,
    ])
}
