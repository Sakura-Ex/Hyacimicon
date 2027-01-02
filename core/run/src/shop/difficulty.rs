//! 赛季难度、段位进度和升级经验表。
use crate::generated_run_catalog::economy::{
    AFFIX_COUNTS, DIFFICULTY_STAGES, HIGHER_XP_DIFFICULTY, INVESTMENT_THRESHOLDS, XP_TO_NEXT,
};

/// S2 货币战争难度。已知难度直接使用关联常量，外部编号通过 [TryFrom] 转换。
///
/// ```
/// use run_core::Difficulty;
/// assert_eq!(Difficulty::A4.xp_to_next(5), Some(16));
/// assert_eq!(Difficulty::A5.xp_to_next(5), Some(20));
/// assert_eq!(Difficulty::try_from(5), Ok(Difficulty::A5));
/// assert!(Difficulty::try_from(10).is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Difficulty(u8);

impl TryFrom<u8> for Difficulty {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0..=8 => Ok(Self(value)),
            _ => Err("difficulty must be between A0 and A8"),
        }
    }
}

impl Difficulty {
    /// 大难度 A0，包含 3 级进度。
    pub const A0: Self = Self(0);
    /// 大难度 A1，包含 3 级进度。
    pub const A1: Self = Self(1);
    /// 大难度 A2，包含 3 级进度。
    pub const A2: Self = Self(2);
    /// 大难度 A3，包含 5 级进度。
    pub const A3: Self = Self(3);
    /// 大难度 A4，包含 7 级进度。
    pub const A4: Self = Self(4);
    /// 大难度 A5，包含 10 级进度，新局默认使用第 1 级。
    pub const A5: Self = Self(5);
    /// 大难度 A6，包含 10 级进度。
    pub const A6: Self = Self(6);
    /// 大难度 A7，包含 10 级进度。
    pub const A7: Self = Self(7);
    /// 大难度 A8，第 20 级后继续按扩展曲线计算敌人难度。
    pub const A8: Self = Self(8);

    // 20601 的脚本缺失。增量按原高难度曲线与 4.8 基础表之差暂定。
    const HIGHER_XP_TO_NEXT: [u32; 9] = {
        let mut xp = XP_TO_NEXT;
        let extra = [0, 0, 0, 0, 4, 4, 4, 12, 12];
        let mut i = 0;
        while i < xp.len() {
            xp[i] += extra[i];
            i += 1;
        }
        xp
    };

    pub(crate) fn xp_curve(self) -> &'static [u32; 9] {
        if self.0 >= HIGHER_XP_DIFFICULTY {
            &Self::HIGHER_XP_TO_NEXT
        } else {
            &XP_TO_NEXT
        }
    }

    /// 从指定商店等级升到下一级所需的总经验。封顶或无效等级返回 None。
    pub fn xp_to_next(self, shop_level: u8) -> Option<u32> {
        self.xp_curve()
            .get(usize::from(shop_level.checked_sub(1)?))
            .copied()
    }
}

/// 一局实际使用的 S2 大难度和小难度。小难度从 1 起算。
///
/// ```
/// use run_core::{Difficulty, shop::DifficultyStage};
/// let stage = Difficulty::A5.stage(10).ok_or("invalid stage")?;
/// assert_eq!(stage.id(), Some(20610));
/// assert_eq!(DifficultyStage::try_from(20610)?, stage);
/// assert!(Difficulty::A4.stage(8).is_none());
/// let extended = Difficulty::A8.stage(21).ok_or("invalid stage")?;
/// assert_eq!(extended.enemy_difficulty(), 93);
/// assert_eq!(extended.id(), None);
/// # Ok::<(), &'static str>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DifficultyStage {
    difficulty: Difficulty,
    progress: u32,
}

impl Difficulty {
    pub(super) fn stages(self) -> &'static [(u32, u32)] {
        DIFFICULTY_STAGES[usize::from(self.0)]
    }

    /// 已有配置记录的小难度数量。A8 还可继续向上扩展。
    pub fn configured_stage_count(self) -> u32 {
        self.stages().len() as u32
    }

    /// 小难度序号从 1 起算。A0 至 A7 按配置限制，A8 接受任意正 u32。
    pub fn stage(self, progress: u32) -> Option<DifficultyStage> {
        (progress != 0 && (self == Self::A8 || progress <= self.configured_stage_count()))
            .then_some(DifficultyStage {
                difficulty: self,
                progress,
            })
    }

    pub(crate) fn at_least(self, other: Self) -> bool {
        self.0 >= other.0
    }

    /// 本场最低进度百分比。零表示没有额外失血和遭遇奖励门槛。
    pub fn minimum_progress(self, kind: crate::route::NodeKind) -> u8 {
        use crate::route::NodeKind::*;
        match kind {
            Boss if self.at_least(Self::A3) => 33,
            Encounter if self.at_least(Self::A4) => 25,
            _ => 0,
        }
    }

    /// 一次致命攻击的基础行动值惩罚。守阵者等免除效果由战斗侧逐个判定。
    pub fn revival_penalty(self) -> u8 {
        if self.at_least(Self::A3) { 35 } else { 15 }
    }

    // GridFightDivisionStage 20801 起启用狂化，同时开放恶意狂化词缀。
    pub(crate) fn has_fury(self) -> bool {
        self.at_least(Self::A7)
    }

    pub(crate) fn affix_count(self) -> usize {
        usize::from(AFFIX_COUNTS[usize::from(self.0)])
    }

    // 4.8 GridFightDivisionStage.BinaryNodeDiffAddRule → GridFightBinaryDiffAddRule。
    pub(crate) fn encounter_bonus(self, grade: u8) -> i16 {
        let row = match self {
            Self::A0 | Self::A1 => return 0,
            Self::A2 | Self::A3 => [0, 5, 10, 20],
            _ => [0, 10, 20, 30],
        };
        row[usize::from(grade - 1)]
    }

    pub(crate) fn investment_difficulty_rate(self) -> i16 {
        let [first, second] = INVESTMENT_THRESHOLDS;
        if self.0 >= second {
            3
        } else if self.0 >= first {
            1
        } else {
            0
        }
    }
    pub(crate) fn level(self) -> u8 {
        self.0
    }
    pub(crate) fn first_stage(self) -> DifficultyStage {
        DifficultyStage {
            difficulty: self,
            progress: 1,
        }
    }
}

impl DifficultyStage {
    /// 所属大难度，决定升级经验。
    pub fn difficulty(self) -> Difficulty {
        self.difficulty
    }

    /// 当前大难度内的小难度序号。
    pub fn progress(self) -> u32 {
        self.progress
    }

    /// GridFightDivisionInfo.ID。表外的 A8 小难度没有配置编号。
    pub fn id(self) -> Option<u32> {
        self.difficulty
            .stages()
            .get((self.progress - 1) as usize)
            .map(|&(id, _)| id)
    }

    /// 敌人基础难度，不含当局临时修正。A8 每进入新一组十级时增加 4，其余每级增加 1。
    pub fn enemy_difficulty(self) -> u64 {
        let rows = self.difficulty.stages();
        let offset = self.progress - 1;
        if self.difficulty == Difficulty::A8 {
            let offset = u64::from(offset);
            u64::from(rows[0].1) + offset + 3 * (offset / 10)
        } else {
            u64::from(rows[offset as usize].1)
        }
    }
}

impl TryFrom<u32> for DifficultyStage {
    type Error = &'static str;

    fn try_from(id: u32) -> Result<Self, Self::Error> {
        for (index, rows) in DIFFICULTY_STAGES.iter().enumerate() {
            if let Some(offset) = rows.iter().position(|&(v, _)| v == id) {
                return Ok(Self {
                    difficulty: Difficulty(index as u8),
                    progress: offset as u32 + 1,
                });
            }
        }
        Err("unknown S2 difficulty stage")
    }
}
