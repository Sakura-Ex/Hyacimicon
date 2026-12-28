// 将光阴织成黄金（23036）
use crate::light_cones::support::*;

/// 将光阴织成黄金。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(6_f64)
}

/// 将光阴织成黄金。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn basic_damage_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.09_f64, 0.105_f64, 0.12_f64, 0.135_f64, 0.15_f64][rank])
}

/// 将光阴织成黄金。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.09_f64, 0.105_f64, 0.12_f64, 0.135_f64, 0.15_f64][rank])
}

/// 将光阴织成黄金。按 `[crit_damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn initial_crit_damage(level: u8, [crit_damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage_ratio)
}

/// 将光阴织成黄金。按 `[max_stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn brocade_limit(level: u8, [max_stacks]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(max_stacks)
}

/// 将光阴织成黄金。按 `[crit_damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn brocade_crit_damage(level: u8, [crit_damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage_ratio)
}

/// 将光阴织成黄金。按 `[basic_damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn brocade_basic_damage(level: u8, [basic_damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(basic_damage_ratio)
}

/// 将光阴织成黄金。按 `[crit_damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(level: u8, [crit_damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage_ratio)
}

/// 将光阴织成黄金。按 `[total_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn basic_damage(level: u8, [total_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_damage)
}

/// 将光阴织成黄金。按 `[crit_damage_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stacked_crit_damage(level: u8, [crit_damage_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage_per_stack * stacks)
}

/// 将光阴织成黄金。按 `[total_crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn wearer_crit_damage(level: u8, [total_crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_crit_damage)
}

/// 将光阴织成黄金。按 `[max_stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn full_stack_threshold(level: u8, [max_stacks]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(max_stacks)
}

/// 将光阴织成黄金。按 `[damage_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stacked_basic_damage(level: u8, [damage_per_stack, stacks]: [f64; 2]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_per_stack * stacks)
}

/// 将光阴织成黄金。按 `[total_crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_crit_damage(level: u8, [total_crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_crit_damage)
}

/// 将光阴织成黄金。按 `[total_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_basic_damage(level: u8, [total_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_damage)
}

/// 将光阴织成黄金。按 `[at_cap]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_cap_flag(level: u8, [at_cap]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(at_cap)
}

/// 将光阴织成黄金。按 `[total_crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn inherited_crit_damage(level: u8, [total_crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_crit_damage)
}

/// 将光阴织成黄金。按 `[total_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn inherited_basic_damage(level: u8, [total_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_damage)
}

/// 将光阴织成黄金。按 `[at_cap]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn inherited_cap_flag(level: u8, [at_cap]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(at_cap)
}

/// 将光阴织成黄金。按 `[total_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn sprite_basic_damage(level: u8, [total_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_damage)
}

/// 将光阴织成黄金。按 `[total_crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn sprite_crit_damage(level: u8, [total_crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(total_crit_damage)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let stack_limit = 6.0;
    let basic_per_stack = [0.09, 0.105, 0.12, 0.135, 0.15][tier];
    let crit_per_stack = [0.09, 0.105, 0.12, 0.135, 0.15][tier];
    crate::light_cones::remembrance::time_woven_into_gold::share_brocade([
        [12.0, 14.0, 16.0, 18.0, 20.0][tier],
        stack_limit,
        basic_per_stack,
        crit_per_stack,
    ])
}
