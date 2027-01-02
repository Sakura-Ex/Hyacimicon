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
///
/// # 改主后到期或静默撤销
///
/// ```
/// use battle_core::{engine::simulate, model::*};
/// # let unit = |id, speed| Unit {
/// #     id: UnitId(id), initial_hp: 1000., initial_energy: 0., max_energy: 100., revival: None,
/// #     stats: Stats {
/// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed, taunt: 1.,
/// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
/// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0., vulnerability: 0.,
/// #         damage_reduction: 0., independent_multiplier: 1., toughness_broken: true,
/// #         healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
/// #     },
/// #     actions: vec![Action {
/// #         id: "basic".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
/// #         energy_cost: 0., energy_gain: 0., preselection: None, effects: vec![],
/// #     }],
/// # };
/// # let mut scene = Scenario {
/// #     mechanics: Mechanics::default(), max_av: 500., max_actions: 1,
/// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     allies: vec![unit(0, 100.), unit(1, 50.)],
/// #     waves: vec![vec![unit(2, 50.)]],
/// # };
/// let gain = |amount| Effect::Energy { target: Target::SelfUnit, amount };
/// scene.mechanics.scheduled_events.push(ScheduledEvent {
///     id: "timer".into(), enemy: false, speed: 100., effects: vec![gain(3.)],
/// });
/// scene.mechanics.event_instances.push(EventInstance {
///     notify_removal: true, ..EventInstance::new("one", "timer")
/// });
/// scene.mechanics.register_trigger(Trigger {
///     subject: Some(UnitId(1).into()), action: Some("one".into()),
///     ..Trigger::new(UnitId(1), BattleEvent::EventRetired, vec![gain(5.)])
/// });
/// let event = EventSelector::Instance("one".into());
/// for silent in [false, true] {
///     let mut trial = scene.clone();
///     trial.mechanics.register_trigger(Trigger::new(UnitId(0), BattleEvent::BattleStart, vec![
///         Effect::ScheduleEvent { id: "one".into(), delay: Some(0.2) },
///     ]));
///     let mut effects = vec![
///         Effect::TransferEvent { event: event.clone(), owner: Target::SelfUnit, panel: None },
///     ];
///     if silent {
///         effects.push(Effect::RetireEvent { event: event.clone(), silent: true });
///         effects.push(Effect::RetireEvent { event: event.clone(), silent: false });
///     }
///     trial.mechanics.register_trigger(Trigger::new(UnitId(1), BattleEvent::BattleStart, effects));
///     let r = simulate(&trial, 1)?;
///     assert_eq!(r.units[0].energy, 0.);
///     assert_eq!(r.units[1].energy, if silent { 0. } else { 8. });
/// }
/// # Ok::<(), String>(())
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
