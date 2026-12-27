//! 按目标强度与增益数量计算单体攻击分。

/// 后台 Skill02 的增益计数曲线在生成时折算为离散表。
pub(in crate::engine) const BUFF_BONUS: [f64; 6] = [0.0, 60.0, 65.0, 70.0, 75.0, 80.0];

pub(in crate::engine) fn score(level: f64, weight: f64, buffs: usize) -> f64 {
    (100.0 * level) * weight + BUFF_BONUS[buffs.min(BUFF_BONUS.len() - 1)]
}
