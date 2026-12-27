//! 相邻治疗的预检与选人共用伤势、控制和抽选输入。

/// 公共预检通过后的普攻、战技分。
pub(super) fn scores(turns: f64, hp: f64, points: u8) -> (f64, f64) {
    let bonus = super::primitives::point_bonus(points);
    let provision = if turns < 0.5 { 40.0 } else { 0.0 };
    let injury = if hp < 0.5 { 100.0 } else { 0.0 };
    (10.0, bonus * 0.1 + (provision + injury))
}

/// 一次选择只抽取一名加分者。邻位倍数只作用于扩散项。
pub(in crate::engine) fn target(
    hp: f64,
    mean_hp: f64,
    neighbors: u32,
    controlled: bool,
    drawn: bool,
) -> f64 {
    let area = 100.0 - 100.0 * mean_hp;
    let multiplier = if neighbors < 2 { 1.0 } else { 1.5 };
    let single = if hp < 0.75 { 100.0 - 132.0 * hp } else { 1.0 };
    let dispel = if controlled { 100.0 } else { 0.0 };
    let draw = if drawn { 100.0 } else { 0.1 };
    area * multiplier + single * 0.1 + dispel * 0.1 + draw * 0.00010000006
}
