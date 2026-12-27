// 一场谎言的终幕（23056）
use crate::light_cones::support::*;

/// 一场谎言的终幕。按 `[follow_up_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn next_follow_up(level: u8, [follow_up_count]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(follow_up_count + 1_f64)
}

/// 一场谎言的终幕。按 `[required_attacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn trigger_threshold(level: u8, [required_attacks]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(required_attacks)
}

/// 一场谎言的终幕。按 `[duration]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_duration(level: u8, [duration]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(duration)
}

/// 一场谎言的终幕。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_attack(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

/// 一场谎言的终幕。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn refreshed_vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

/// 一场谎言的终幕。按 `[duration]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_duration(level: u8, [duration]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(duration)
}

/// 一场谎言的终幕。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_attack(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

/// 一场谎言的终幕。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn opening_vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

/// 一场谎言的终幕。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(attack_ratio)
}

/// 一场谎言的终幕。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn restored_vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

/// 一场谎言的终幕。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn shared_vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

/// 一场谎言的终幕。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
    rank_index(level)?;
    finite(damage_taken)
}

/// 一场谎言的终幕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn required_attacks(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(4_f64)
}

/// 一场谎言的终幕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
    rank_index(level)?;
    finite(3_f64)
}

/// 一场谎言的终幕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn attack_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
}

/// 一场谎言的终幕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
pub fn vulnerability_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
    let rank = rank_index(level)?;
    finite([0.2_f64, 0.225_f64, 0.25_f64, 0.275_f64, 0.3_f64][rank])
}

pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
    let tier = rank_index(rank)?;
    let follow_ups_required = 4.0;
    let duration_turns = 3.0;
    let attack_ratio = [0.4, 0.5, 0.6, 0.7, 0.8][tier];
    let vulnerability = [0.2, 0.225, 0.25, 0.275, 0.3][tier];
    crate::light_cones::hunt::the_finale_of_a_lie::count_follow_ups([
        [0.18, 0.21, 0.24, 0.27, 0.3][tier],
        follow_ups_required,
        duration_turns,
        attack_ratio,
        vulnerability,
    ])
}
