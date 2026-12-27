// 拂晓之前（23010）
use crate::light_cones::support::*;

/// 拂晓之前。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn skill_and_ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank])
}

/// 拂晓之前。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn follow_up_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.48_f64, 0.56_f64, 0.64_f64, 0.72_f64, 0.8_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let skill_and_ultimate_bonus = [0.18, 0.21, 0.24, 0.27, 0.3][tier];
    let follow_up_bonus = [0.48, 0.56, 0.64, 0.72, 0.8][tier];
    crate::light_cones::erudition::before_dawn::prepare_next_follow_up([
        [0.36, 0.42, 0.48, 0.54, 0.6][tier],
        skill_and_ultimate_bonus,
        follow_up_bonus,
    ])
}
