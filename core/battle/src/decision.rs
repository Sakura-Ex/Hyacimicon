//! Automatic and scripted callers select from the same currently legal operations.
use crate::model::*;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 当前合法操作中的执行者与技能索引。
pub struct Operation {
    /// 公开单位列表中的执行者位置。
    pub actor: usize,
    /// 可选动作标识或该执行者动作列表中的索引。
    pub action: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 外部策略选择动作所处的窗口。
pub enum DecisionPoint {
    /// 当前可登记终结技或放弃插入的窗口。
    Insert,
    /// 自然回合选招。普攻、战技之后列出可插入的终结技。
    NormalTurn,
    /// 未指定动作的额外回合选招。玩家可先登记合法终结技，继续为当前角色选招。
    ExtraTurn,
    /// 当前动作独占的分段选敌或选招窗口。
    SegmentTarget,
}
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 当前可见的一个排期位置。列表按显示 AV 稳定排序。
///
/// 普通角色到点取得行动权，召唤物执行自己的动作，独立单位按自身规则响应。
/// 关联计时条按主人和局部键区分，轮次独立单位使用 `$countdown`。
/// 两者都可以参与排序，且不消耗自然回合。策略应从合法操作列表选择动作。
///
/// 例如速度为 1 的轮次轴还剩 60 AV，暂停还剩 15 AV，
/// 则距离为 60，预计等待为 75。若罚时把余额扣光，两项立即归零。
pub struct AxisPosition {
    /// 传统召唤物所属角色的 ID。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub summon_owner: Option<UnitId>,
    /// 所属对象的稳定标识。
    pub id: EventId,
    /// 到达行动点的剩余距离。暂停期间自然推进量为零。
    pub remaining_distance: f64,
    /// 行动条速度。自然推进期间每 AV 扣除对应距离。
    pub speed: f64,
    /// 预计等待 AV。敌方行动与轮次分别计入各自的暂停时间。
    /// 无自然排期时为 None。请勿用显示值预测行动。
    pub waiting_av: Option<f64>,
    /// 行动条排序用值。零速单位固定显示 999，休眠的正速单位按冻结距离显示。
    pub display_av: f64,
}
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 当前可供策略读取的资源、行动轴和已入场单位状态。
pub struct Observation {
    /// 当前待选目标的段号，从 1 开始。其他决策窗口为空。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub segment_index: Option<usize>,
    /// 实际推进的 AV 时钟。
    pub now: f64,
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
    /// 当前Cycle及后续Cycle的剩余总AV，供外部策略分配预算。
    pub remaining_av: f64,
    /// 我方当前共享战技点。
    pub ally_skill_points: u8,
    /// 敌方当前共享战技点。
    pub enemy_skill_points: u8,
    /// 按显示 AV 排序的可见行动轴，包含独立单位与关联计时条。
    pub axis: Vec<AxisPosition>,
    /// 已经入场的单位，死亡记录保留。
    pub units: Vec<UnitResult>,
    /// 分段会话中与 units 同序的当前站位、资源上限和技能表，按本次决策的形态读取。
    #[cfg(feature = "diagnostics")]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unit_details: Vec<UnitDetails>,
}

impl Observation {
    /// 按行动条顺序遍历有自然排期的可见条目，包括倒计时与召唤物。
    /// 跳过没有真实等待时间的常驻条目。隐藏条目仍由引擎调度。
    /// 这是当前时刻的预计顺序，技能插入、速度变化和暂停都可能改变后续顺序。
    pub fn scheduled_axes(&self) -> impl Iterator<Item = &AxisPosition> {
        self.axis.iter().filter(|p| p.waiting_av.is_some())
    }
}

/// 开发观测中随形态或场上位置改变的单位信息。
#[cfg(feature = "diagnostics")]
#[derive(Clone, Debug, serde::Serialize)]
pub struct UnitDetails {
    /// 当前所在格。未部署的实例没有位置。
    pub position: Option<BattlePosition>,
    /// 当前能量容量。
    pub max_energy: f64,
    /// 适用时的韧性上限。
    pub max_toughness: Option<f64>,
    /// 当前动作表，与 Operation.action 同序。合法性以 Decision.legal 为准。
    pub actions: Vec<ActionInfo>,
}

/// 当前动作表的标识、类别与基础消耗。
#[cfg(feature = "diagnostics")]
#[derive(Clone, Debug, serde::Serialize)]
pub struct ActionInfo {
    /// 当前形态的技能名。
    pub id: String,
    /// 动作种类。
    pub kind: ActionKind,
    /// 定义中的能量消耗。
    pub energy_cost: f64,
}

/// 一个暂停点的观测与合法选项，供自动策略、模型推理和训练读取。
///
/// `id`在单个会话内递增；提交时携带它，避免旧决策或重复提交影响新局面。
/// `None`表示放弃本次插入机会，仅在`Insert`决策点允许。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
pub struct Decision {
    /// 所属对象的稳定标识。
    pub id: u64,
    /// 当前选招窗口。
    pub point: DecisionPoint,
    /// 此暂停点的战况。
    pub observation: Observation,
    /// 此暂停点可提交的合法操作。
    pub legal: Vec<Operation>,
}
/// Return a member of legal, or None to decline inserts. A turn requires a choice.
pub trait Policy {
    /// 从 legal 中选择操作；插入窗口可返回 None 表示放弃。
    fn decide(
        &mut self,
        point: DecisionPoint,
        state: &Observation,
        legal: &[Operation],
    ) -> Option<Operation>;
}
/// 选择合法列表首项的外部策略。可用作对照基线。
/// [内置自动战斗](crate::engine::simulate)还会读取角色偏好、助战条件和强化档位。
pub struct Automatic;
impl Automatic {
    pub(crate) fn choose(legal: &[Operation]) -> Option<Operation> {
        legal.first().cloned()
    }
}
impl Policy for Automatic {
    /// 从 legal 中选择操作；插入窗口可返回 None 表示放弃。
    fn decide(
        &mut self,
        _: DecisionPoint,
        _: &Observation,
        legal: &[Operation],
    ) -> Option<Operation> {
        Self::choose(legal)
    }
}
/// Script closure receives the same observation and legal list as Automatic.
impl<F> Policy for F
where
    F: FnMut(DecisionPoint, &Observation, &[Operation]) -> Option<Operation>,
{
    /// 从 legal 中选择操作；插入窗口可返回 None 表示放弃。
    fn decide(&mut self, p: DecisionPoint, s: &Observation, l: &[Operation]) -> Option<Operation> {
        self(p, s, l)
    }
}
