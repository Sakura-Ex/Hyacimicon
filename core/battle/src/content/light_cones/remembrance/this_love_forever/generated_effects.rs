// 爱如此刻永恒（23052）
use crate::light_cones::support::*;

/// 爱如此刻永恒。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(crit_damage * (1_f64 + [0.6_f64, 0.65_f64, 0.7_f64, 0.75_f64, 0.8_f64][rank]))
}

/// 爱如此刻永恒。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn paired_vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(damage_taken * (1_f64 + [0.6_f64, 0.65_f64, 0.7_f64, 0.75_f64, 0.8_f64][rank]))
}

/// 爱如此刻永恒。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn enhanced_vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(damage_taken * (1_f64 + [0.6_f64, 0.65_f64, 0.7_f64, 0.75_f64, 0.8_f64][rank]))
}

/// 爱如此刻永恒。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn paired_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite(crit_damage * (1_f64 + [0.6_f64, 0.65_f64, 0.7_f64, 0.75_f64, 0.8_f64][rank]))
}

/// 爱如此刻永恒。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn team_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(crit_damage)
}

/// 爱如此刻永恒。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

/// 爱如此刻永恒。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.16_f64, 0.19_f64, 0.22_f64, 0.25_f64, 0.28_f64][rank])
}

/// 爱如此刻永恒。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn base_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64][rank])
}

/// 爱如此刻永恒。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn combined_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.6_f64, 0.65_f64, 0.7_f64, 0.75_f64, 0.8_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let crit_damage = [0.16, 0.19, 0.22, 0.25, 0.28][tier];
    let vulnerability = [0.1, 0.12, 0.14, 0.16, 0.18][tier];
    let combined_bonus = [0.6, 0.65, 0.7, 0.75, 0.8][tier];
    crate::light_cones::remembrance::this_love_forever::combine_sprite_bonuses([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        crit_damage,
        vulnerability,
        combined_bonus,
    ])
}
