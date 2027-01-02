//! 独立事件可共享 [ScheduledEvent] 的动作和阵营。每个实例沿用自己的轴名和排期。
use super::*;
use crate::expression::Expression;

/// 当前排期的角色绑定。行动条观测使用本场公开的单位编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
pub struct EventActors {
    /// 发起动作、承担攻击归属的当前主人。
    pub owner: UnitId,
    /// 提供伤害和治疗属性的单位。
    pub panel: UnitId,
}

/// 额外的待命轴。用 [Effect::ScheduleEvent] 启动，原始模板的同名轴仍可单独排期。
///
/// ```
/// use battle_core::model::*;
/// let mut rules = Mechanics::default();
/// rules.scheduled_events.push(ScheduledEvent {
///     id: "pulse".into(), enemy: false, speed: 100.,
///     effects: vec![Effect::Energy { target: Target::SelfUnit, amount: 5. }],
/// });
/// for name in ["first", "second"] {
///     rules.event_instances.push(EventInstance::new(name, "pulse"));
/// }
/// let advance = Effect::AdvanceEvent {
///     event: EventSelector::Earliest { template: "pulse".into(), owner: None },
///     fraction: 0.25,
/// };
/// assert_eq!(rules.event_instances.len(), 2);
/// ```
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct EventInstance {
    /// 全场唯一的实例名。动作起止事件以此名匹配行动轴。
    pub id: String,
    /// [Mechanics::scheduled_events] 中的原始定义名。
    pub template: String,
    /// 以当前主人为求值单位的实时速度，须有限且为正。省略时用模板速度。
    /// 用 [Expression::ModifierStacks] 等持久属性读数，更新在面板提交后生效。
    pub speed: Option<Expression>,
    /// 速度变化时保留的排期量。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub retiming: EventRetiming,
    /// 到期动作结束或显式退场后派发 [BattleEvent::EventRetired]。静默撤销始终跳过通知。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub notify_removal: bool,
}

impl EventInstance {
    /// 建立一个沿用模板速度、到期后静默退场的实例。
    pub fn new(id: impl Into<String>, template: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            template: template.into(),
            speed: None,
            retiming: EventRetiming::KeepProgress,
            notify_removal: false,
        }
    }
}

/// 轴的等待时间为剩余距离除以当前速度。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EventRetiming {
    /// 保留路程进度。余下等待乘以旧速度与新速度之比。
    #[default]
    KeepProgress,
    /// 保留到期时点。余下距离乘以新速度与旧速度之比。
    KeepDeadline,
}

/// 仅在已经排期的实例中选一个。没有符合条件的实例时跳过操作。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EventSelector {
    /// 实例名，含模板自带的同名轴。
    Instance(String),
    /// 按剩余等待选第一位。同一模板的阵营一致，平局按登记顺序。
    Earliest {
        /// 原始事件名。
        template: String,
        /// 可选的当前主人限制。
        owner: Option<Target>,
    },
}
