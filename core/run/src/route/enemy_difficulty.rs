//! 货币战争敌人难度倍率。开战时按位面与修正后的难度查询一次。
use crate::generated_enemy_difficulty::ENEMY_RATIOS;

/// 难度对攻击、生命值和速度的倍率。防御与韧性倍率恒为 1。
///
/// ```
/// use run_core::route::EnemyDifficultyStats;
/// let stats = EnemyDifficultyStats::for_plane(3, 301).ok_or("invalid multipliers")?;
/// assert!((stats.attack() - 3.46768).abs() < 1e-10);
/// assert!((stats.speed() - 4.612).abs() < 1e-10);
/// # Ok::<(), &'static str>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnemyDifficultyStats {
    attack: f64,
    hp: f64,
    speed: f64,
}

// 字段私有。生成器只接受有限倍率，外推时排除非有限值。
impl Eq for EnemyDifficultyStats {}

impl EnemyDifficultyStats {
    /// 4.8 GridFightEnemyDifficultyLv 的 AllDamageReduce，三个位面 903 行相同。
    /// 由战斗扩展解释原始字段，仅安装一次。
    pub const ALL_DAMAGE_REDUCE: f64 = 0.70;

    /// 查询第 1 至 3 位面的倍率。位面无效或生命倍率超出 f64 范围时返回 None。
    pub fn for_plane(plane: u8, difficulty: u64) -> Option<Self> {
        if !(1..=3).contains(&plane) {
            return None;
        }
        Self::lookup(plane, difficulty)
    }

    /// 攻击倍率。
    pub fn attack(self) -> f64 {
        self.attack
    }
    /// 生命值倍率。
    pub fn hp(self) -> f64 {
        self.hp
    }
    /// 速度倍率。
    pub fn speed(self) -> f64 {
        self.speed
    }

    pub(super) fn lookup(plane: u8, difficulty: u64) -> Option<Self> {
        if difficulty <= 300 {
            let [attack, hp, speed] =
                ENEMY_RATIOS[usize::from(plane - 1)][difficulty as usize].map(f64::from);
            return Some(Self { attack, hp, speed });
        }
        // 进入此分支时前两段已经走满 99 和 20 级。
        let p = f64::from(plane);
        let tail = i32::try_from(difficulty - 119).ok()?;
        let hp = (1.034 + 0.006 * p).powi(99)
            * (1.03 + 0.004 * p).powi(20)
            * (1.0292 + 0.0036 * p).powi(tail);
        if !hp.is_finite() {
            return None;
        }
        Some(Self {
            attack: 1.0 + (0.9 + 0.1 * p) * (99.0 + 20.0 * 0.6 + 0.52 * f64::from(tail)) / 100.0,
            hp,
            speed: 1.0 + (0.6 + 0.2 * p) * (difficulty as f64) / 100.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_table_entries_are_read_verbatim() {
        for plane in 1..=3 {
            for d in 0..=300 {
                let stats = EnemyDifficultyStats::for_plane(plane, d).unwrap();
                assert_eq!(
                    [stats.attack(), stats.hp(), stats.speed()],
                    ENEMY_RATIOS[usize::from(plane - 1)][d as usize].map(f64::from)
                );
            }
        }
    }
    #[test]
    fn last_row_and_first_extrapolated_level() {
        for (plane, attack, hp, speed) in [
            (1, 3.0564, 33702.730744558, 3.408),
            (2, 3.26204, 121219.202915407, 4.01),
            (3, 3.46768, 433491.287844806, 4.612),
        ] {
            let stats = EnemyDifficultyStats::for_plane(plane, 301).unwrap();
            assert!((stats.attack() - attack).abs() < 1e-12);
            assert!((stats.hp() - hp).abs() < 1e-6);
            assert!((stats.speed() - speed).abs() < 1e-12);
        }
        assert_eq!(
            EnemyDifficultyStats::for_plane(3, 300).unwrap().hp(),
            f64::from(416818.53_f32)
        );
        for (plane, d) in [(0, 0), (4, 301), (1, 100000), (3, u64::MAX)] {
            assert!(EnemyDifficultyStats::for_plane(plane, d).is_none());
        }
    }
}
