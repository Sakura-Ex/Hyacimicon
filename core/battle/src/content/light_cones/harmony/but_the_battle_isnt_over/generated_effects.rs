// 但战斗还未结束（23003）
use crate::light_cones::support::*;

/// 但战斗还未结束。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(1_f64)
}

/// 但战斗还未结束。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_ally_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let ally_damage = [0.3, 0.35, 0.4, 0.45, 0.5][tier];
    let duration_turns = 1.0;
    crate::light_cones::harmony::but_the_battle_isnt_over::relay_skill_and_restore_points([
        [0.1, 0.12, 0.14, 0.16, 0.18][tier],
        ally_damage,
        duration_turns,
    ])
}
