// 此身为剑（23014）
use crate::light_cones::support::*;

/// 此身为剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hp_loss_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 此身为剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn hit_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 此身为剑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(-[0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
}

/// 此身为剑。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.14_f64, 0.165_f64, 0.19_f64, 0.215_f64, 0.24_f64][rank] * stacks)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let stack_limit = 3.0;
    let damage_per_stack = [0.14, 0.165, 0.19, 0.215, 0.24][tier];
    let defense_ignore = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    crate::light_cones::destruction::i_shall_be_my_own_sword::stack_eclipse([
        [0.2, 0.23, 0.26, 0.29, 0.32][tier],
        stack_limit,
        damage_per_stack,
        defense_ignore,
    ])
}
