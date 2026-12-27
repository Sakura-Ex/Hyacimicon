// 无可取代的东西（23002）
use crate::light_cones::support::*;

/// 无可取代的东西。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn healing_on_kill(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
}

/// 无可取代的东西。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn healing_when_hit(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
}

/// 无可取代的东西。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let healing_ratio = [0.08, 0.09, 0.1, 0.11, 0.12][tier];
    let damage_bonus = [0.24, 0.28, 0.32, 0.36, 0.4][tier];
    crate::light_cones::destruction::something_irreplaceable::recover_on_kill_or_hit([
        [0.24, 0.28, 0.32, 0.36, 0.4][tier],
        healing_ratio,
        damage_bonus,
    ])
}
