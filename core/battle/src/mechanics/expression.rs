//! 计算动态数值。持久变量按求值单位的局部编号或显式名称读取，临时变量从调用帧读取。
use crate::{
    dynamic_scope::DynamicScope,
    mechanics::attributes::{Attribute, Read},
    model::Target,
    variables::VariableId,
};

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)
)]
/// 由常量、变量和算术运算构成的动态数值树。
pub enum Expression {
    Event {
        field: crate::model::EventValue,
    },
    /// 读取施加者的属性，默认排除额外区。
    Attribute {
        stat: Attribute,
        #[cfg_attr(feature = "diagnostics", serde(default))]
        read: Read,
    },
    /// 读取表达式来源、动作主目标或当前选中目标的属性。
    TargetAttribute {
        target: Target,
        stat: Attribute,
        #[cfg_attr(feature = "diagnostics", serde(default))]
        read: Read,
    },
    /// 读取已绑定单位的生命值，无需重新选人。
    TargetHealth {
        target: Target,
        field: TargetHealthField,
    },
    /// 已绑定单位的专属终结技资源。
    TargetUltimateResource {
        target: Target,
    },
    /// 读取已绑定单位当前的普通能量。
    TargetEnergy {
        target: Target,
    },
    /// 读取已绑定目标的能量上限。
    TargetMaxEnergy {
        target: Target,
    },
    /// 读取表达式来源施加于目标的状态层数，缺失时取零。
    ModifierStacks {
        id: String,
        target: Target,
    },
    /// 当前货币战争面板的幸运一击率，含状态加成。
    LuckyHitRate,
    /// 同阵营存活且有护盾的目标数，每个目标只计一次。
    ShieldedAllyCount {
        exclude_self: bool,
        front_only: bool,
    },
    /// 读取已绑定目标的当前韧性，ratio 为真时返回其占韧性上限的比例。
    TargetToughness {
        target: Target,
        ratio: bool,
    },
    /// 读取目标的韧性上限，已击破时仍可读取。未配置上限时返回错误。
    TargetMaxToughness {
        target: Target,
    },
    /// 读取绑定目标的持久变量，未写入时返回给定初值。
    TargetVariable {
        target: Target,
        key: String,
        default: f64,
    },
    /// 读取当前选人或命中的上下文。
    TargetContext {
        field: TargetContextField,
    },
    /// 入场生命上限，独立于战斗中的上限修正。
    InitialMaxHp,
    MaxHp,
    RecoverableHpCap,
    AccumulatedHpLoss,
    /// 直接返回有限常量。
    Constant {
        /// 要写入、计算或应用的数值。
        value: f64,
    },
    /// 按当前求值单位的局部编号读取持久变量。编号未登记或尚无值时返回错误。
    LocalVariable {
        /// 装配时由持有者分配的编号。
        id: VariableId,
    },
    /// 仅当已登记的槽位为空时使用默认值。未登记的编号仍返回错误。
    LocalVariableOrDefault {
        /// 装配时由持有者分配的编号。
        id: VariableId,
        /// 槽位为空时参与计算的数值。
        default: f64,
    },
    /// 按名称读取单位持久变量。
    Variable {
        /// 单位或临时作用域中的变量名。
        key: String,
    },
    /// 读取单位持久变量，尚未写入时使用指定初值。
    VariableOrDefault {
        key: String,
        default: f64,
    },
    /// 读取最内层匹配调用帧中的临时变量。
    ScopedVariable {
        /// 临时变量所属调用范围。
        scope: DynamicScope,
        /// 单位或临时作用域中的变量名。
        key: String,
    },
    /// 计算两侧之和。
    Add {
        /// 左侧表达式。
        left: Box<Self>,
        /// 右侧表达式。
        right: Box<Self>,
    },
    /// 计算左侧减右侧。
    Subtract {
        /// 左侧表达式。
        left: Box<Self>,
        /// 右侧表达式。
        right: Box<Self>,
    },
    /// 计算两侧乘积。
    Multiply {
        /// 左侧表达式。
        left: Box<Self>,
        /// 右侧表达式。
        right: Box<Self>,
    },
    /// 计算左侧除以右侧，分母为零时返回错误。
    Divide {
        /// 左侧表达式。
        left: Box<Self>,
        /// 右侧表达式。
        right: Box<Self>,
    },
    /// 取两侧数值的较小值。
    Minimum {
        left: Box<Self>,
        right: Box<Self>,
    },
    /// 取两侧数值的较大值。
    Maximum {
        /// 左侧表达式。
        left: Box<Self>,
        /// 右侧表达式。
        right: Box<Self>,
    },
    /// 向下取整。
    Floor {
        /// 要写入、计算或应用的数值。
        value: Box<Self>,
    },
    /// 对数值取负。
    Negate {
        /// 要写入、计算或应用的数值。
        value: Box<Self>,
    },
}

/// 目标当前的生命数据。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum TargetHealthField {
    /// 当前尚可吸收的全部护盾量。
    Shield,
    Hp,
    MaxHp,
    RecoverableHpCap,
    AccumulatedHpLoss,
}

/// 目标和命中序号从 1 开始，距离以同排站位格数计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum TargetContextField {
    IsPrimary,
    TargetIndex,
    HitIndex,
    /// 本轮弹射的段号，从 1 开始。
    BounceIndex,
    /// 本轮弹射此前选中当前目标实例的次数。
    PreviousHits,
    /// repeat_factor 的 PreviousHits 次方，首次命中为 1。
    RepeatFactor,
    Distance,
}

/// 持久变量在当前求值单位内的寻址方式。
#[derive(Clone, Copy)]
pub(crate) enum VariableRef<'a> {
    /// 按装配时分配的编号直接访问槽位。
    Local(VariableId),
    /// 按场景指定的名称访问变量或资源。
    Named(&'a str),
}

pub(crate) enum TargetValue<'a> {
    Variable(Target, &'a str, f64),
    Attribute(Target, Attribute, Read),
    Health(Target, TargetHealthField),
    UltimateResource(Target),
    Energy(Target),
    MaxEnergy(Target),
    LuckyHitRate,
    ShieldedAllyCount {
        exclude_self: bool,
        front_only: bool,
    },
    ModifierStacks(Target, &'a str),
    Toughness(Target, bool),
    MaxToughness(Target),
    Context(TargetContextField),
}

#[derive(Clone, Copy)]
pub(crate) struct HealthValues {
    pub initial_max_hp: f64,
    pub max_hp: f64,
    pub recoverable_hp_cap: f64,
    pub accumulated_hp_loss: f64,
}

impl Expression {
    pub fn attribute(stat: Attribute) -> Self {
        Self::Attribute {
            stat,
            read: Read::default(),
        }
    }
    /// 使用名称查询计算表达式。局部编号需要持有者上下文，缺少上下文时返回错误。
    pub fn evaluate(&self, lookup: &impl Fn(&str) -> Option<f64>) -> Result<f64, String> {
        self.evaluate_with_scopes(lookup, &|_, _| None)
    }
    /// 分别查询具名持久变量与临时调用帧。此入口没有持有者布局，无法解析局部编号。
    pub fn evaluate_with_scopes(
        &self,
        lookup: &impl Fn(&str) -> Option<f64>,
        scoped: &impl Fn(DynamicScope, &str) -> Option<f64>,
    ) -> Result<f64, String> {
        self.evaluate_in(
            &|variable| match variable {
                VariableRef::Named(key) => Ok(lookup(key)),
                VariableRef::Local(id) => Err(format!(
                    "local variable {} requires owner context",
                    id.index()
                )),
            },
            scoped,
            &|_, _| Err("attribute requires combat context".into()),
            None,
            &|_| Err("event value requires damage context".into()),
            &|_| Err("target expression requires combat context".into()),
        )
    }

    /// 子表达式沿用同一持有者。查询失败直接返回错误，只有成功查询到空值时才允许取默认值。
    pub(crate) fn evaluate_in(
        &self,
        lookup: &impl Fn(VariableRef<'_>) -> Result<Option<f64>, String>,
        scoped: &impl Fn(DynamicScope, &str) -> Option<f64>,
        attribute: &impl Fn(Attribute, Read) -> Result<f64, String>,
        health: Option<HealthValues>,
        event: &impl Fn(crate::model::EventValue) -> Result<f64, String>,
        target_value: &impl Fn(TargetValue<'_>) -> Result<f64, String>,
    ) -> Result<f64, String> {
        let eval = |child: &Self| {
            child.evaluate_in(lookup, scoped, attribute, health, event, target_value)
        };
        let hp = || health.ok_or("health value requires combat context");
        let value = match self {
            Self::Constant { value } => *value,
            Self::Attribute { stat, read } => attribute(*stat, *read)?,
            Self::TargetAttribute { target, stat, read } => {
                target_value(TargetValue::Attribute(*target, *stat, *read))?
            }
            Self::TargetHealth { target, field } => {
                target_value(TargetValue::Health(*target, *field))?
            }
            Self::LuckyHitRate => target_value(TargetValue::LuckyHitRate)?,
            Self::ShieldedAllyCount {
                exclude_self,
                front_only,
            } => target_value(TargetValue::ShieldedAllyCount {
                exclude_self: *exclude_self,
                front_only: *front_only,
            })?,
            Self::TargetUltimateResource { target } => {
                target_value(TargetValue::UltimateResource(*target))?
            }
            Self::TargetEnergy { target } => target_value(TargetValue::Energy(*target))?,
            Self::TargetMaxEnergy { target } => target_value(TargetValue::MaxEnergy(*target))?,
            Self::ModifierStacks { id, target } => {
                target_value(TargetValue::ModifierStacks(*target, id))?
            }
            Self::TargetMaxToughness { target } => {
                target_value(TargetValue::MaxToughness(*target))?
            }
            Self::TargetToughness { target, ratio } => {
                target_value(TargetValue::Toughness(*target, *ratio))?
            }
            Self::TargetContext { field } => target_value(TargetValue::Context(*field))?,
            Self::TargetVariable {
                target,
                key,
                default,
            } => target_value(TargetValue::Variable(*target, key, *default))?,
            Self::InitialMaxHp => hp()?.initial_max_hp,
            Self::MaxHp => hp()?.max_hp,
            Self::RecoverableHpCap => hp()?.recoverable_hp_cap,
            Self::AccumulatedHpLoss => hp()?.accumulated_hp_loss,
            Self::Event { field } => event(*field)?,
            Self::LocalVariable { id } => lookup(VariableRef::Local(*id))?
                .ok_or_else(|| format!("unresolved local variable {}", id.index()))?,
            Self::LocalVariableOrDefault { id, default } => {
                lookup(VariableRef::Local(*id))?.unwrap_or(*default)
            }
            Self::Variable { key } => lookup(VariableRef::Named(key))?
                .ok_or_else(|| format!("unresolved dynamic key {key}"))?,
            Self::VariableOrDefault { key, default } => {
                lookup(VariableRef::Named(key))?.unwrap_or(*default)
            }
            Self::ScopedVariable { scope, key } => scoped(*scope, key)
                .ok_or_else(|| format!("unresolved {scope:?} dynamic key {key}"))?,
            Self::Add { left, right } => eval(left)? + eval(right)?,
            Self::Subtract { left, right } => eval(left)? - eval(right)?,
            Self::Multiply { left, right } => eval(left)? * eval(right)?,
            Self::Divide { left, right } => {
                let denominator = eval(right)?;
                if denominator == 0.0 {
                    return Err("dynamic division by zero".into());
                }
                eval(left)? / denominator
            }
            Self::Negate { value } => -eval(value)?,
            Self::Floor { value } => eval(value)?.floor(),
            Self::Minimum { left, right } => eval(left)?.min(eval(right)?),
            Self::Maximum { left, right } => eval(left)?.max(eval(right)?),
        };
        if !value.is_finite() {
            return Err("nonfinite dynamic expression result".into());
        }
        Ok(value)
    }
}
