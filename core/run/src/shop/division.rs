//! 4.8 GridFightDivisionStage。部分小难度的攻击倍率持平或回落，按表读取。
use super::DifficultyStage;

const HP: [u16; 9] = [100, 105, 105, 110, 110, 115, 120, 130, 140];
const ATTACK: [&[u16]; 9] = [
    &[105, 110, 115],
    &[124, 130, 136],
    &[150, 157, 164],
    &[184, 192, 200, 208, 216],
    &[245, 255, 265, 275, 285, 275, 285],
    &[320, 335, 350, 365, 380, 395, 410, 410, 410, 440],
    &[460, 480, 500, 520, 540, 560, 580, 580, 580, 650],
    &[680, 710, 740, 770, 800, 830, 860, 890, 920, 1000],
    &[
        1060, 1120, 1180, 1240, 1300, 1360, 1420, 1480, 1540, 1600, 1680, 1760, 1840, 1920, 2000,
        2080, 2160, 2240, 2320, 2400,
    ],
];

/// 只作用于 GridFightLevelBaseValue 各列的职级倍率。100 表示原值。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelRatios {
    pub hp_percent: u16,
    pub attack_percent: u16,
    pub counter_percent: u16,
}

impl DifficultyStage {
    /// 与敌人难度曲线独立。A8 超出实表的档位暂沿用最后一档的基础倍率。
    ///
    /// ```
    /// use run_core::Difficulty;
    /// assert_eq!(Difficulty::A5.stage(1).unwrap().level_ratios().attack_percent, 320);
    /// assert_eq!(Difficulty::A8.stage(21).unwrap().level_ratios().hp_percent, 140);
    /// ```
    pub fn level_ratios(self) -> LevelRatios {
        let index = usize::from(self.difficulty().level());
        let curve = ATTACK[index];
        let rank = ((self.progress() - 1) as usize).min(curve.len() - 1);
        LevelRatios {
            hp_percent: HP[index],
            attack_percent: curve[rank],
            counter_percent: 100,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Difficulty;
    #[test]
    fn all_mapped_stages_and_the_irregular_attack_steps_are_present() {
        for (i, curve) in ATTACK.iter().enumerate() {
            let d = Difficulty::try_from(i as u8).unwrap();
            assert_eq!(d.configured_stage_count() as usize, curve.len());
            for n in 1..=d.configured_stage_count() {
                let r = d.stage(n).unwrap().level_ratios();
                assert_eq!(
                    (r.hp_percent, r.attack_percent, r.counter_percent),
                    (HP[i], curve[n as usize - 1], 100)
                );
            }
        }
        let a = |n| {
            Difficulty::A4
                .stage(n)
                .unwrap()
                .level_ratios()
                .attack_percent
        };
        assert_eq!((a(5), a(6), a(7)), (285, 275, 285));
        assert_eq!(
            Difficulty::A8
                .stage(u32::MAX)
                .unwrap()
                .level_ratios()
                .attack_percent,
            2400
        );
    }
}
