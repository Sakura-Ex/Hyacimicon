//! 资源的取值范围绑定到持有者的原有字段。普通变量、局部编号和计数器共用该字段。
use crate::variables::ValueKey;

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
