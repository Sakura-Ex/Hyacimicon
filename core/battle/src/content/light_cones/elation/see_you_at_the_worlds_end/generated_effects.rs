// 在世界尽头相会吧！（22009）
use crate::light_cones::support::*;

/// 在世界尽头相会吧！。按 `[elation_allies, aha_present]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn crit_damage_bonus(level: u8, [elation_allies, aha_present]: [f64; 2]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(
        (elation_allies * [0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64, 0.1_f64][rank])
            + (aha_present * [0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank]),
    )
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_per_ally = [0.06, 0.07, 0.08, 0.09, 0.1][tier];
    let aha_bonus = [0.12, 0.14, 0.16, 0.18, 0.2][tier];
    crate::light_cones::elation::see_you_at_the_worlds_end::count_elation_allies([
        crit_per_ally,
        aha_bonus,
    ])
}
