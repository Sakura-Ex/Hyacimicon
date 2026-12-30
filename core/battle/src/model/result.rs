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
    /// 清空敌方波次或有限队列，或达到 [`Termination::ChallengeProgressReached`] 对应的挑战进度。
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
    /// 最后一轮的行动值预算已耗尽。
    AvBudgetExhausted,
    /// 达到 [`super::Scenario::max_actions`] 规定的动作数上限。
    ActionLimit,
    /// 调用方请求取消。
    Cancelled,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 决策观测和战果共用的单位快照。
///
/// 按 [`Self::id`] 查找实例。撤下的单位仍可保留生命，判断在场存活时检查 `alive && !absent`。
/// 能量、专属终结技资源和持久变量分别见 [`Self::energy`]、[`Self::ultimate_resource`] 和 [`Self::dynamic_values`]。
pub struct UnitResult {
    /// 本场站位对应的有效强度，扣除来自其他单位的强度转化。没有货币战争面板时为空。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub unconverted_strength: Option<f64>,
    /// 单位是否暂离或已撤下。离场时可以保留生命值。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "std::ops::Not::not")
    )]
    pub absent: bool,
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    /// 变身实体对应的原队员实例号。其他单位为 `None`。
    pub form_owner: Option<UnitId>,
    /// 直接伤害的综合减免，含基础、活动状态和货币战争面板。
    #[cfg_attr(feature = "diagnostics", serde(skip_serializing_if = "zero_reduction"))]
    pub damage_reduction: f64,
    /// 当前公开的弱点。`None` 表示未提供天然弱点配置，区别于已配置的空集合。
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
    /// [专属终结技资源](super::Mechanics::resources)的当前余额。绑定变量时读取同一字段，未配置时为 `None`。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub ultimate_resource: Option<f64>,
    /// 当前生命值是否大于零。在场情况另见 [`Self::absent`]。
    pub alive: bool,
    /// 本场剩余即时复活次数。
    pub revivals_left: u8,
    /// 距下次普通行动的剩余距离。
    pub remaining_distance: f64,
    /// 行动条速度。自然推进期间每 AV 扣除对应距离。
    pub speed: f64,
    /// 当前韧性。
    pub toughness: f64,
    /// 当前是否处于击破状态。强制退出后韧性值可以仍为零。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub toughness_broken: bool,
    /// 剩余主韧性条数，含当前条。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub toughness_bars: u8,
    /// 当前额外韧条剩余值。原韧性仍按零报告，未生成或已耗尽时此值为零。
    pub exo_toughness: f64,
    /// 按 [`crate::variables::ValueKey`] 查询当前持久变量，包括通过局部编号写入的值。
    pub dynamic_values: std::collections::BTreeMap<crate::variables::ValueKey, f64>,
    /// 当前状态实例。相同名称和来源也可能有多条[独立记录](crate::modifiers::StackMode::Independent)。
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
    /// 召唤轴是否激活。主人须在场存活，召唤轴须已启用且速度为正。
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
/// 单场战果。先按 [`Self::outcome`] 和 [`Self::termination`] 判断结束原因，再核对预算与单位快照。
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
    /// 已计入 [`super::Scenario::max_actions`] 的次数。一次分段施放共用一个动作额度。
    pub actions: u32,
    /// 已经清空的波次数。
    pub waves_cleared: usize,
    /// 我方当前共享战技点。
    pub ally_skill_points: u8,
    /// 敌方当前共享战技点。
    pub enemy_skill_points: u8,
    /// 按入场顺序保留的单位记录。按 [`UnitResult::id`] 查找，重召实例和原实例各占一项。
    pub units: Vec<UnitResult>,
    /// 整场跟踪的事件序列。分段会话在 [`crate::engine::BattleSession::interval_events`] 中提供本段记录。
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
