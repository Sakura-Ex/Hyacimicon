// 致长夜的星光（23049）
use crate::light_cones::support::*;

/// 致长夜的星光。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.225_f64, 0.25_f64, 0.275_f64, 0.3_f64][rank])
}

/// 致长夜的星光。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.375_f64, 0.45_f64, 0.525_f64, 0.6_f64][rank])
}

/// 致长夜的星光。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([8_f64, 10_f64, 12_f64, 14_f64, 16_f64][rank])
}

/// 致长夜的星光。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn joining_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.225_f64, 0.25_f64, 0.275_f64, 0.3_f64][rank])
}

/// 致长夜的星光。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn joining_damage(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.3_f64, 0.375_f64, 0.45_f64, 0.525_f64, 0.6_f64][rank])
}

/// 致长夜的星光。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn joining_energy(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([8_f64, 10_f64, 12_f64, 14_f64, 16_f64][rank])
}

/// 致长夜的星光。按 `[restored_energy]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn exit_energy(level: u8, [restored_energy]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(restored_energy)
}

/// 致长夜的星光。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_defense_ignore(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(ignore_ratio)
}

/// 致长夜的星光。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 致长夜的星光。按 `[restored_energy]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn stored_energy(level: u8, [restored_energy]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(restored_energy)
}

/// 致长夜的星光。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn pair_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 致长夜的星光。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn sprite_defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(-ignore_ratio)
}

/// 致长夜的星光。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn displayed_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 致长夜的星光。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn allied_defense_ignore(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(ignore_ratio)
}

/// 致长夜的星光。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn defense_ignore_after_death(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(ignore_ratio)
}

/// 致长夜的星光。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_ratio)
}

/// 致长夜的星光。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_defense_ignore(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(ignore_ratio)
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let defense_ignore = [0.2, 0.225, 0.25, 0.275, 0.3][tier];
    let pair_damage = [0.3, 0.375, 0.45, 0.525, 0.6][tier];
    let exit_energy = [8.0, 10.0, 12.0, 14.0, 16.0][tier];
    crate::light_cones::remembrance::to_evernights_stars::empower_team_sprites([
        [0.3, 0.375, 0.45, 0.525, 0.6][tier],
        defense_ignore,
        pair_damage,
        exit_energy,
    ])
}
