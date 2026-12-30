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

/// 增减使用非负点数，设值使用目标余额。三种操作都按当前端点结算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum ResourceOperation {
    /// 申请增加指定点数。
    Add,
    /// 申请扣除指定点数，最低扣到下限。
    Subtract,
    /// 直接指定目标余额，可传负值。
    Set,
}

/// 每笔结算的快照字段，在 [Effect::ChangeResource](super::Effect::ChangeResource) 的结果列表中读取。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum ResourceChangeField {
    /// 本笔变更前的余额。
    Before,
    /// 本笔入账后的余额，保留通知前的值。
    After,
    /// 增减取有符号请求量，设值取目标余额。
    Requested,
    /// 实际余额变化量，扣除时为负。
    Actual,
    /// 高于上限的部分，取非负点数。
    Overflow,
    /// 低于下限的缺口，取非负点数。
    Underflow,
}

impl ResourceChangeField {
    /// 读取当前结算结果。可以直接参与下一笔计算，也可以用变量保存到后续动作。
    ///
    /// 满能量时再申请 8 点，记录当笔未能入账的 8 点。
    ///
    /// ```
    /// use battle_core::{engine::simulate, expression::Expression, model::*};
    /// # let unit = |id: battle_core::model::UnitId, speed: f64| Unit {
    /// #     id, initial_hp: 1000., initial_energy: 0., max_energy: 100., revival: None,
    /// #     stats: Stats {
    /// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed, taunt: 1.,
    /// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
    /// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0.,
    /// #         vulnerability: 0., damage_reduction: 0., independent_multiplier: 1.,
    /// #         toughness_broken: true, healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
    /// #     },
    /// #     actions: vec![Action {
    /// #         id: "basic".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
    /// #         energy_cost: 0., energy_gain: 0., effects: vec![],
    /// #     }],
    /// # };
    /// # let mut scene = Scenario {
    /// #     mechanics: Mechanics::default(), max_av: 125., max_actions: 10,
    /// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     allies: vec![unit(battle_core::model::UnitId(0), 100.)], waves: vec![vec![unit(battle_core::model::UnitId(1), 50.)]],
    /// # };
    /// scene.allies[0].initial_energy = 100.;
    /// scene.max_actions = 1;
    /// scene.allies[0].actions[0].effects = vec![Effect::ChangeResource {
    ///     resource: Resource::Target { target: Target::SelfUnit, kind: UnitResource::Energy },
    ///     operation: ResourceOperation::Add,
    ///     amount: Expression::Constant { value: 8. },
    ///     on_result: vec![Effect::SetDynamicValue {
    ///         target: Target::ContextTarget, key: "excess".into(),
    ///         value: ResourceChangeField::Overflow.read(),
    ///     }],
    /// }];
    /// let result = simulate(&scene, 7).unwrap();
    /// let hero = result.units.iter().find(|u| u.id == UnitId(0)).unwrap();
    /// assert_eq!((hero.energy, hero.dynamic_values[&"excess".into()]), (100., 8.));
    /// ```
    pub fn read(self) -> Expression {
        Expression::ResourceChange { field: self }
    }
}

/// 只把脚本能读的六个标量随作用域保存。费用来源和内部存储类型留在结算层。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ResourceReceipt {
    pub before: f64,
    pub after: f64,
    pub requested: f64,
    pub actual: f64,
    pub overflow: f64,
    pub underflow: f64,
}

impl ResourceReceipt {
    pub(crate) fn value(self, field: ResourceChangeField) -> f64 {
        match field {
            ResourceChangeField::Before => self.before,
            ResourceChangeField::After => self.after,
            ResourceChangeField::Requested => self.requested,
            ResourceChangeField::Actual => self.actual,
            ResourceChangeField::Overflow => self.overflow,
            ResourceChangeField::Underflow => self.underflow,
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
