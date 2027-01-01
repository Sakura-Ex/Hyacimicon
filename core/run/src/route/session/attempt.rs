//! 每次尝试的身份、签发快照和结算回执。
use super::{BattleStats, CharacterGrowth, InvestmentBonuses, ReportNeeds};
use crate::environment::{EnvironmentAction, EnvironmentId};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AttemptId {
    // 确认动作、所选环境和实际生效环境共同标识开局。
    opening: Option<(EnvironmentAction, EnvironmentId, EnvironmentId)>,
    number: u64,
}

impl std::fmt::Debug for AttemptId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 隐藏进程内签发顺序，让相同局面的调试输出保持一致。
        f.debug_struct("AttemptId")
            .field("opening", &self.opening)
            .finish_non_exhaustive()
    }
}

impl AttemptId {
    pub(crate) fn initial(
        opening: Option<(EnvironmentAction, EnvironmentId, EnvironmentId)>,
    ) -> Self {
        Self { opening, number: 0 }
    }

    // 分叉保留开局身份。编号只用于识别回执，不参与战斗随机过程。
    pub(super) fn issue(&mut self) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut current = NEXT.load(Ordering::Relaxed);
        self.number = loop {
            let next = current.checked_add(1).expect("attempt IDs exhausted");
            match NEXT.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(number) => break number,
                Err(observed) => current = observed,
            }
        };
        *self
    }
}
/// 一名成员在本次战斗中的临时提拔。重开战斗沿用同一份结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattlePromotion {
    pub unit: crate::UnitId,
    /// 合并各次提拔和原卡星级后的最终星数。
    pub stars: u8,
    /// 本次提拔额外提供的前后台强度百分数。
    pub power: u16,
}

impl BattlePromotion {
    /// 星级按原卡分别求值并取最高值，额外强度相加。每个场上实例只保留一项。
    pub(crate) fn merge(self, list: &mut Vec<Self>) {
        if let Some(current) = list.iter_mut().find(|p| p.unit == self.unit) {
            current.stars = current.stars.max(self.stars);
            current.power = current.power.saturating_add(self.power);
        } else {
            list.push(self);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleStart {
    /// 按本次签发时的场上阵容计算。
    pub investment: InvestmentBonuses,
    /// 本场需要战斗端统计的项目。提交战果时缺少所需统计可以补交。
    pub required_stats: ReportNeeds,
    /// 本场投资和光环合并后的临时提拔。战斗名单和队伍效果已使用该星级。
    pub temporary_stars: Arc<[BattlePromotion]>,
    /// GridFightLevelBaseValue 的关卡基础攻击，按实际路线节点签发。
    pub level_base_attack: u32,
    pub id: AttemptId,
    pub seed: u64,
    /// 遭遇二选一确定的分支难度（1 至 4），由战斗端选用对应敌人。其他战斗和未提供分支的回放为 None。
    pub encounter_difficulty: Option<u8>,
    /// 选择分支后的奖励档位。免费升舱可将遭遇 4 提至第 5 档，敌人仍按原难度出现。
    pub encounter_reward_level: Option<u8>,
    /// 本次尝试的节点状态。重开、暂离再进保留原标记。
    pub fury: crate::route::NodeFury,
    /// 当前小难度对应的敌人基础难度。临时修正单独传递。
    pub base_enemy_difficulty: u64,
    /// 本次尝试使用的敌人难度增减值，包含选定的遭遇分支。
    pub enemy_difficulty_delta: i16,
    /// 已应用当局修正的敌人难度，最低为配置表的 0 级。
    pub enemy_difficulty: u64,
    /// 按本次位面和最终难度计算的倍率。生命倍率溢出时为 None。
    pub enemy_stats: Option<crate::route::EnemyDifficultyStats>,
    pub front_damage: crate::route::FrontDamage,
    /// 前台 1 号格（场格下标 0）的生命增幅百分数，空格不转移。
    pub first_slot_hp_bonus: u8,
    pub opening_enemy_loss: u16,
    pub opening_front_shield: u16,
}

/// 结算时同时提交累计计数和本场统计。[BattleStart::required_stats] 有要求时须提供统计。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct BattleReport {
    pub counters: BattleCounters,
    pub stats: Option<BattleStats>,
}

/// 本局跨战斗保留的累计值。每项都包含进入本场前已结算的部分。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct BattleCounters {
    /// 飞霄实际获得的战勋，星级赠送由战斗另算。
    pub feixiao_merit: u32,
    /// 后台赛飞儿通过消灭敌人积攒的翻飞之币充能。
    pub cipher_coins: u32,
    /// 除战勋与翻飞之币外的角色成长。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub growth: CharacterGrowth,
}
