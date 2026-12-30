//! 资源的取值范围绑定到持有者的原有字段。普通变量、局部编号和计数器共用该字段。
use super::{Target, TargetSide, UnitId};
use crate::{
    expression::Expression,
    variables::{ValueKey, VariableId},
};

/// 通过持有者访问的余额。具名变量和局部编号共用持有者的登记表。
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")
)]
pub enum UnitResource {
    /// 普通能量。即使有专属资源，也读取独立的普通能量槽。
    Energy,
    /// 专属终结技余额。按当前形态和状态解析上限。
    Ultimate,
    /// 持有者所在阵营共用的战技点。
    SkillPoints,
    /// 已有变量或参演者计数器。
    Variable {
        /// 持有者登记的字段名。
        key: ValueKey,
    },
    /// 持有者登记的局部变量。
    Local {
        /// 在持有者的布局中解析，须与登记字段匹配。
        id: VariableId,
    },
    /// 持有者现有的好活，包含临时授信。
    Banger,
}

/// 在表达式中定位一个余额。按阵营或全场共享的资源直接使用对应作用域。
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "scope", deny_unknown_fields, rename_all = "snake_case")
)]
pub enum Resource {
    /// 沿用当前表达式或效果的目标绑定。标量查询要求单个已绑定的单位。
    Target {
        /// 表达式中的自己指求值者，当前选人结果用 [Target::ContextTarget]。
        target: Target,
        /// 要访问的余额。
        kind: UnitResource,
    },
    /// 指定场景声明的实例，按 [Scenario::validate_declared_order](super::Scenario::validate_declared_order) 编号。
    Unit {
        /// 查询时须已入场。替换实例或新召唤物应使用当前绑定。
        unit: UnitId,
        /// 要访问的余额。
        kind: UnitResource,
    },
    /// 相对于求值者的阵营。
    SkillPoints {
        /// 阵营方向。
        side: TargetSide,
    },
    /// 全场共享笑点，包含临时授信。
    Punchlines,
}

/// 余额和实时端点。查询未声明的端点会返回错误。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum ResourceField {
    /// 当前余额，包含本次求值前已完成的变更。
    #[default]
    Amount,
    /// 有效下限。
    Minimum,
    /// 有效上限。
    Maximum,
}

impl Resource {
    /// 创建可用于公式和条件比较的余额读取表达式。
    ///
    /// ```
    /// use battle_core::{expression::Expression, model::*};
    /// let enemy = Resource::Target { target: Target::AbilityTarget, kind: UnitResource::Energy };
    /// let missing = Expression::Subtract {
    ///     left: Box::new(enemy.clone().read(ResourceField::Maximum)),
    ///     right: Box::new(enemy.read(ResourceField::Amount)),
    /// };
    /// assert!(matches!(missing, Expression::Subtract { .. }));
    /// ```
    pub fn read(self, field: ResourceField) -> Expression {
        Expression::Resource {
            resource: self,
            field,
        }
    }

    pub(crate) fn target(&self) -> Option<Target> {
        match self {
            Self::Target { target, .. } => Some(*target),
            _ => None,
        }
    }
}

/// 连续值使用有限浮点数。整数余额限制在能逐点表示的区间内。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum ResourceDomain {
    /// 有限的双精度数值。
    #[default]
    Real,
    /// 整数点数，余额和端点的绝对值最多为 2^53 − 1。
    Integer,
}

/// 自定义资源的余额上限。动态上限直接读取同一持有者的字段。
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(rename_all = "snake_case", deny_unknown_fields)
)]
pub enum ResourceMaximum {
    /// 固定上限。
    Fixed(f64),
    /// 该字段须有初值。上限下降时同步收紧余额，循环依赖在建场时报告。
    Variable(ValueKey),
}

/// 通过 [`Mechanics::resource_limits`](super::Mechanics::resource_limits) 约束已有字段。
///
/// 建场检查初值和端点，写入时按实时上限截断。与专属终结技余额共用字段时，
/// 实际范围取两者的交集。严格付款要求原数额可写，不能靠截断支付。
///
/// ```
/// use battle_core::model::{Mechanics, ResourceDomain, ResourceLimit, ResourceMaximum, UnitId};
/// let mut rules = Mechanics::default();
/// let owner = UnitId(0);
/// let fields = rules.dynamic_values.entry(owner).or_default();
/// fields.insert("stock".into(), 3.);
/// fields.insert("capacity".into(), 5.);
/// rules.resource_limits.entry(owner).or_default().insert("stock".into(), ResourceLimit {
///     domain: ResourceDomain::Integer,
///     minimum: 0.,
///     maximum: ResourceMaximum::Variable("capacity".into()),
/// });
/// assert_eq!(rules.dynamic_values[&owner][&"stock".into()], 3.);
/// ```
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ResourceLimit {
    /// 省略时按连续量处理。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub domain: ResourceDomain,
    /// 含端点，省略时为零。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub minimum: f64,
    /// 含端点，须不小于下限。
    pub maximum: ResourceMaximum,
}
