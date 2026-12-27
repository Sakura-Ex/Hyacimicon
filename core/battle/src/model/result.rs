//! 单局、单位与回放记录的输出格式。
use crate::model::UnitId;

/// 单一调度目标的暂停状态。敌方行动与轮次各持一份，按实际经过的 AV 独立倒数。
///
/// 同一目标在暂停期间再次收到暂停效果时保留原有期限。
/// 轮次扣款既不消耗暂停时间，也不推进其他行动条。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
pub struct TimelineSuspension {
    /// 剩余锁定时间，单独列出，计量单位为 AV。
    pub remaining_av: f64,
}

impl TimelineSuspension {
    pub(crate) fn start(&mut self, duration_av: f64) -> bool {
        if self.active() {
            return false;
        }
        self.remaining_av = duration_av;
        true
    }

    pub(crate) fn deadline(&self) -> f64 {
        if self.active() {
            self.remaining_av
        } else {
            f64::INFINITY
        }
    }

    pub(crate) fn elapse(&mut self, delta: f64) {
        self.remaining_av = (self.remaining_av - delta).max(0.);
    }

    pub(crate) fn active(&self) -> bool {
        self.remaining_av > 0.0
    }
    #[cfg(feature = "diagnostics")]
    pub(crate) fn unused(&self) -> bool {
        !self.active()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 一场战斗的胜负或未完成状态。
pub enum Outcome {
    /// 全部敌方波次或有限队列已清空。
    Victory,
    /// 我方全灭或倒计时额度耗尽。
    Defeat,
    /// 双方同时被消灭。
    Draw,
    /// 因程序保护或调用方取消而提前停止。
    Incomplete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 导致战斗返回的具体结束条件。
pub enum Termination {
    /// 全部敌人被击败。
    EnemiesDefeated,
    /// 挑战进度达到降低后的上限，保留存活敌人和未入场波次。
    ChallengeProgressReached,
    /// 我方全部被击败。
    AlliesDefeated,
    /// 双方均被击败。
    BothDefeated,
    /// 最终 Cycle 的额度已经结算完毕。
    AvBudgetExhausted,
    /// 达到完整 Action 的程序上限。
    ActionLimit,
    /// 调用方请求取消。
    Cancelled,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 供策略及最终结果共用的当前单位状态。
pub struct UnitResult {
    /// 本场站位对应的有效强度，扣除来自其他单位的强度转化。没有货币战争面板时为空。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub unconverted_strength: Option<f64>,
    /// 暂离或已撤下的临时实体保留生命值。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "std::ops::Not::not")
    )]
    pub absent: bool,
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub form_owner: Option<UnitId>,
    /// 直接伤害的综合减免，含基础、活动状态和货币战争面板。
    #[cfg_attr(feature = "diagnostics", serde(skip_serializing_if = "zero_reduction"))]
    pub damage_reduction: f64,
    /// None means no natural-weakness input, not an empty natural weakness set.
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub weaknesses: Option<crate::weakness::WeaknessState>,
    /// 本场战斗中的稳定实例身份。
    pub id: UnitId,
    /// 当前阶段从 1 开始，未配置后续阶段的单位始终为 1。
    pub phase: u32,
    /// 是否属于我方。
    pub ally: bool,
    /// 当前生命值。
    pub hp: f64,
    /// 当前参与倍率和阈值计算的生命上限。
    pub max_hp: f64,
    /// 当前生命可回复到的最高值。
    pub recoverable_hp_cap: f64,
    /// 自上次清零后实际损失的生命值。
    pub accumulated_hp_loss: f64,
    /// 当前可吸收的护盾容量，含存活单位共享的队伍盾。队伍盾在各成员处显示相同的余额。
    pub shield: f64,
    /// 当前能量。
    pub energy: f64,
    /// 专属终结技资源的当前余额。绑定动态变量时读取同一个值，未配置资源时为 None。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub ultimate_resource: Option<f64>,
    /// Whether the unit is alive and present for battle rules.
    pub alive: bool,
    /// 本场剩余即时复活次数。
    pub revivals_left: u8,
    /// 距下次普通行动的剩余距离。
    pub remaining_distance: f64,
    /// 行动条速度。自然推进期间每 AV 扣除对应距离。
    pub speed: f64,
    /// 单位当前韧性或按单位关联的初始韧性。
    pub toughness: f64,
    /// 当前是否处于击破状态。强制退出后韧性值可以仍为零。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub toughness_broken: bool,
    /// 剩余主韧性条数，含当前条。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub toughness_bars: u8,
    /// 当前额外韧条剩余值。原韧性仍按零报告，未生成或已耗尽时此值为零。
    pub exo_toughness: f64,
    /// 单位持久变量表或按单位关联的初始变量。
    pub dynamic_values: std::collections::BTreeMap<crate::variables::ValueKey, f64>,
    /// 当前活动属性状态。
    pub modifiers: Vec<crate::modifiers::ModifierState>,
}

/// 传统召唤物的行动条快照。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
pub struct SummonAxisResult {
    /// 轴位 ID。
    pub id: String,
    /// 执行动作的角色实例身份。
    pub owner: UnitId,
    /// 当前速度。
    pub speed: f64,
    /// 距下次行动的剩余距离。
    pub remaining_distance: f64,
    /// 主人仍在场时为真。
    pub present: bool,
    /// 轴位自身的标记。
    pub modifiers: Vec<crate::modifiers::ModifierState>,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 有限敌人队列的槽位与待入场位置。
pub struct QueueResult {
    /// 有限队列同时在场的槽位数。
    pub capacity: usize,
    /// 各槽存活单位的公开实例号，与 [UnitResult::id] 一致。重召后指向新实例，空槽为 `None`。
    pub active_slots: Vec<Option<UnitId>>,
    /// 尚未入场的敌人 ID，保持队列顺序。
    pub remaining_ids: Vec<UnitId>,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 单场执行结果，交给局面运营层完成整局结算。
pub struct BattleResult {
    /// 传统召唤物的独立行动条，保留已离场的记录。
    #[cfg_attr(feature = "diagnostics", serde(skip_serializing_if = "Vec::is_empty"))]
    pub summon_axes: Vec<SummonAxisResult>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    /// 有限队列模式下的当前槽位和待入场位置。
    pub queue: Option<QueueResult>,
    /// 战斗胜负或未完成状态。
    pub outcome: Outcome,
    /// 结束的具体触发条件。
    pub termination: Termination,
    /// 已实际推进的 AV，独立于罚时。
    pub elapsed_av: f64,
    /// 当前倒计时轮次，内部从零、对外从一开始。
    pub cycle: usize,
    /// 当前轮剩余 AV。
    pub cycle_remaining_av: f64,
    /// 敌方行动暂停的剩余时间，影响敌人的自然行动与主动请求。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "TimelineSuspension::unused")
    )]
    pub enemy_timeline_suspension: TimelineSuspension,
    /// 当前轮次轴的暂停时间。罚时可以在暂停期间直接扣减余额。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "TimelineSuspension::unused")
    )]
    pub cycle_suspension: TimelineSuspension,
    /// 当前及后续轮次剩余 AV 的合计。
    pub remaining_av: f64,
    /// 实际扣除的复活罚时合计。
    pub penalty_av: f64,
    /// 已执行的完整 Action 数。
    pub actions: u32,
    /// 已经清空的波次数。
    pub waves_cleared: usize,
    /// 我方当前共享战技点。
    pub ally_skill_points: u8,
    /// 敌方当前共享战技点。
    pub enemy_skill_points: u8,
    /// 已经入场的单位，死亡记录保留。
    pub units: Vec<UnitResult>,
    /// 诊断构建专用的顺序回放。
    #[cfg(feature = "diagnostics")]
    pub events: Vec<crate::diagnostics::Event>,
    /// 诊断回放是否达到记录上限。
    #[cfg(feature = "diagnostics")]
    pub trace_truncated: bool,
}

#[cfg(feature = "diagnostics")]
fn zero_reduction(value: &f64) -> bool {
    *value == 0.0
}
