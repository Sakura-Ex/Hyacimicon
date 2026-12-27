#[path = "shared/attributes.rs"]
mod attributes;
pub(super) use attributes::*;
#[path = "shared/common.rs"]
mod common;
pub(super) use common::*;
#[path = "shared/counters.rs"]
mod counters;
pub(super) use counters::*;
#[path = "shared/memory.rs"]
mod memory;
pub(super) use memory::*;
#[path = "shared/statuses.rs"]
mod statuses;
pub(super) use statuses::*;
#[path = "shared/targets.rs"]
mod targets;
pub(super) use targets::*;
#[path = "shared/team.rs"]
mod team;
pub(super) use team::*;

pub(super) use crate::{
    elements::{DamageElement, Element},
    expression::{Expression, FieldValue, TargetHealthField},
    mechanics::attributes::{Attribute, Read},
    model::*,
    modifiers::{
        HitCondition, HitFilter, HitStat, Lifetime, ModifierDefinition, Property, PropertyChange,
        StackMode, TickUnit,
    },
};
pub(super) use ActionKind as Act;
pub(super) use BattleEvent as E;
pub(super) use Property as P;
pub(super) use Target::*;

pub(super) fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

pub(super) fn rank_index(level: u8) -> Option<usize> {
    level.checked_sub(1).filter(|&i| i < 5).map(usize::from)
}

/// 已绑定叠影的单条监听。命途与站位由调用方校验。
pub struct ConeEffect {
    /// 在装备者的这个战斗事件上触发。
    pub event: BattleEvent,
    /// 传给引擎的同事件监听优先级。
    pub priority: i32,
    /// 触发时检查的条件。缺省时直接执行。
    pub condition: Option<Condition>,
    /// 监听触发后安装状态或执行即时效果。
    pub task: ConeTask,
}

/// 状态需要持有者专属 ID，即时效果可以直接执行。
pub enum ConeTask {
    /// 用装备者唯一的状态 ID 注册定义，命中时对指定目标添加一层。
    Status {
        local: &'static str,
        stacks: Expression,
        definition: ModifierDefinition,
        target: Target,
    },
    /// 原样交给引擎执行，无需登记状态。
    Immediate(Effect),
    /// 在登记状态时组装多步效果。
    Sequence(Sequence),
}

/// 一次事件中的有序操作。只在安装时生成原生效果列表，战斗中无需解释配置。
pub struct Sequence {
    observe: bool,
    build: BuildSequence,
}

pub(super) type Register<'a> =
    dyn FnMut(&str, ModifierDefinition, Option<StatusRule>) -> Result<String, String> + 'a;
pub(super) type BuildSequence = Box<dyn FnOnce(&mut Register<'_>) -> Result<Vec<Effect>, String>>;

impl ConeEffect {
    /// 绑定单条监听。负面状态需要状态登记，整件光锥优先使用 [bind_with_status]。
    pub fn into_trigger(
        self,
        owner: UnitId,
        mut register: impl FnMut(&str, ModifierDefinition) -> Result<String, String>,
    ) -> Result<Trigger, String> {
        self.bind(owner, &mut |name, definition, rule| {
            if rule.is_some() {
                return Err(format!("{name} 需要登记状态规则，请使用 bind_with_status"));
            }
            register(name, definition)
        })
    }

    fn bind(self, owner: UnitId, register: &mut Register<'_>) -> Result<Trigger, String> {
        let mut observe = self.event.is_global();
        let mut once = observe;
        let effects = match self.task {
            ConeTask::Sequence(seq) => {
                observe |= seq.observe;
                once = self.event == BattleEvent::BattleStart;
                (seq.build)(register)?
            }
            ConeTask::Status {
                local,
                definition,
                stacks,
                target,
            } => vec![Effect::AddModifier {
                id: register(local, definition, None)?,
                stacks,
                target,
            }],
            ConeTask::Immediate(effect) => vec![effect],
        };
        let effects = match self.condition {
            Some(condition) => vec![Effect::Conditional {
                condition,
                then_effects: effects,
                else_effects: vec![],
            }],
            None => effects,
        };
        // 仅首波谓词及开场规则使用一次。逐波逻辑通过 Sequence 显式监听全场。
        Ok(Trigger {
            subject: (!observe).then_some(owner.into()),
            uses: u32::from(once),
            ..Trigger::new(owner, self.event, effects)
        })
    }
}

pub(super) fn status(
    local: &'static str,
    target: Target,
    lifetime: Option<Lifetime>,
    change: PropertyChange,
) -> ConeTask {
    status_group(local, target, lifetime, vec![change])
}

pub(super) fn constant(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: Expression::Constant { value },
    }
}

pub(super) fn hit_change(
    filter: HitFilter,
    condition: HitCondition,
    stat: HitStat,
    value: f64,
) -> PropertyChange {
    constant(
        Property::HitBonus {
            filter,
            condition,
            stat,
        },
        value,
    )
}

pub(super) fn count(value: f64) -> Option<u8> {
    u8::try_from(ticks(value)?).ok()
}

pub(super) fn percent(value: f64) -> Option<u8> {
    let scaled = value * 100.;
    ((0.0..=100.0).contains(&scaled) && (scaled - scaled.round()).abs() < 1e-7)
        .then_some(scaled.round() as u8)
}

pub(super) fn status_group(
    local: &'static str,
    target: Target,
    lifetime: Option<Lifetime>,
    properties: Vec<PropertyChange>,
) -> ConeTask {
    ConeTask::Status {
        local,
        stacks: Expression::Constant { value: 1. },
        target,
        definition: ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime,
            properties,
        },
    }
}

pub(super) fn ticks(value: f64) -> Option<u32> {
    (value.fract() == 0.0 && (1.0..=f64::from(u32::MAX)).contains(&value)).then_some(value as u32)
}

pub(super) fn listen(
    event: BattleEvent,
    condition: Option<Condition>,
    task: ConeTask,
) -> ConeEffect {
    ConeEffect {
        event,
        priority: 0,
        condition,
        task,
    }
}

pub(super) fn kind(kind: ActionKind) -> Option<Condition> {
    Some(Condition::ActionKind { kind })
}

pub(super) fn duration(event: BattleEvent, ticks: u32) -> Option<Lifetime> {
    Some(Lifetime {
        event,
        unit: TickUnit::Owner,
        ticks,
    })
}

pub(super) fn layered(
    max_stacks: u32,
    lifetime: Option<Lifetime>,
    properties: Vec<PropertyChange>,
) -> ConeTask {
    ConeTask::Status {
        local: "layers",
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: 1. },
        definition: ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks,
            lifetime,
            properties,
        },
    }
}

pub(super) fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: Expression::Constant { value: amount },
        target: Target::SelfUnit,
    }
}
pub(super) fn fixed_energy(amount: f64) -> Effect {
    Effect::Energy {
        amount,
        target: Target::SelfUnit,
    }
}

pub(super) fn limited_energy(
    id: LightConeId,
    scope: LimitScope,
    max_uses: u32,
    amount: f64,
) -> ConeTask {
    // 同一装备者的多条事件共享一份回能额度。
    ConeTask::Immediate(Effect::Limited {
        scope,
        key: group(id),
        max_uses,
        effects: vec![energy(amount)],
    })
}

pub(super) fn targets() -> Expression {
    Expression::Event {
        field: EventValue::TargetCount,
    }
}
pub(super) fn at_least(value: f64) -> Option<Condition> {
    Some(Condition::Compare {
        left: targets(),
        comparison: Comparison::GreaterEqual,
        right: Expression::Constant { value },
    })
}

pub(super) fn target_energy(cap: f64, per_target: f64) -> ConeTask {
    let count = Expression::Minimum {
        left: Box::new(targets()),
        right: Box::new(Expression::Constant { value: cap }),
    };
    ConeTask::Immediate(Effect::RegenerateEnergy {
        target: Target::SelfUnit,
        amount: Expression::Multiply {
            left: Box::new(count),
            right: Box::new(Expression::Constant { value: per_target }),
        },
    })
}

/// 绑定无需状态类别的光锥。带负面状态或概率判定的规则使用 [bind_with_status]。
pub fn bind_effects(
    effects: Vec<ConeEffect>,
    owner: UnitId,
    mut register: impl FnMut(&str, ModifierDefinition) -> Result<String, String>,
) -> Result<Vec<(i32, Trigger)>, String> {
    bind_with_status(effects, owner, |local, definition, status| {
        if status.is_some() {
            return Err(format!("{local} 需要登记状态规则，请使用 bind_with_status"));
        }
        register(local, definition)
    })
}

/// 为一个装备者登记所有状态与监听，保留优先级及配置顺序。
///
/// 同名状态要求定义、类别和概率一致。调用方在临时场景中登记，失败时撤销整件装配。
pub fn bind_with_status(
    effects: Vec<ConeEffect>,
    owner: UnitId,
    mut register: impl FnMut(&str, ModifierDefinition, Option<StatusRule>) -> Result<String, String>,
) -> Result<Vec<(i32, Trigger)>, String> {
    let mut states = std::collections::BTreeMap::<
        String,
        (ModifierDefinition, Option<StatusRule>, String),
    >::new();
    let mut bind = |local: &str, definition: ModifierDefinition, status: Option<StatusRule>| {
        if let Some((known, rule, id)) = states.get(local) {
            let fields = |r: StatusRule| (r.kind, r.dispellable, r.chance);
            if known != &definition || rule.map(fields) != status.map(fields) {
                return Err(format!("光锥状态 {local} 定义冲突"));
            }
            return Ok(id.clone());
        }
        let id = register(local, definition.clone(), status)?;
        states.insert(local.into(), (definition, status, id.clone()));
        Ok(id)
    };
    effects
        .into_iter()
        .map(|effect| Ok((effect.priority, effect.bind(owner, &mut bind)?)))
        .collect()
}

pub(super) fn scaled(value: Expression, factor: f64) -> Expression {
    Expression::Multiply {
        left: Box::new(value),
        right: Box::new(Expression::Constant { value: factor }),
    }
}
