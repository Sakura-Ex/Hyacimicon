//! 用 [`Expression`] 描述动作、效果和动态属性在求值时需要的数值。
//!
//! 装配时将完整变量名转为 [`ValueKey`]。求值时，[`Expression::evaluate`]
//! 将节点中的数字键借给查询函数，同一个键可用于多次求值。
//! 查询返回 `None` 表示缺值，默认值只用于本次计算。
//!
//! ```
//! use battle_core::{expression::Expression, variables::ValueKey};
//!
//! let key = ValueKey::from("stacks");
//! let stacks = Expression::VariableOrDefault { key: key.clone(), default: 1.0 };
//! let bonus = Expression::Multiply {
//!     left: Box::new(stacks),
//!     right: Box::new(Expression::Constant { value: 5.0 }),
//! };
//! assert_eq!(bonus.evaluate(&|_| None).unwrap(), 5.0);
//! assert_eq!(bonus.evaluate(&|candidate| (candidate == &key).then_some(0.0)).unwrap(), 0.0);
//! ```
//!
//! 临时变量另用 [`Expression::evaluate_with_scopes`] 提供查询。涉及局部编号、属性、
//! 生命、事件或目标时，把表达式交给战斗引擎。使用位置决定求值单位和读取时机。
//!
//! - [`crate::model::Effect::SetDynamicValue`] 按接收者求值，直接传入的事件字段在本批首次写入前读取。
//! - [`crate::model::Effect::DynamicDamage`] 逐段逐人求值。读取名单序号或弹射次数见 [`TargetContextField`]。
//! - 用 [`crate::model::Resource::read`] 查询实时余额或端点，用 [`crate::model::ResourceChangeField::read`] 读取本笔结算结果。
//! - 状态在施加、查询属性和结算命中时使用不同的数值，见 [`crate::modifiers::PropertyChange`]。
#[cfg(feature = "diagnostics")]
use crate::diagnostics::no_parameters;
use crate::{
    dynamic_scope::DynamicScope,
    mechanics::attributes::{Attribute, Read},
    model::{BattleRow, Target, TargetSide},
    variables::{ValueKey, VariableId},
};

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)
)]
/// 由常量、变量和算术运算构成的动态数值树。
///
/// 每次求值都重新查询各节点。每个节点的结果都须有限，遇到错误立即停止。
/// 二元运算先算左侧再算右侧，除法先检查分母。
///
/// 带 `target` 的读取要求能解析到一个单位，例如 [`Target::SelfUnit`]、
/// [`Target::AbilityTarget`] 或 [`Target::ContextTarget`]。群体选择器或缺失的绑定会报错。
pub enum Expression {
    /// 读取当前直接操作的结算回执。
    Outcome { field: crate::model::OutcomeField },
    /// 用 [`crate::model::ResourceChangeField::read`] 在 [`crate::model::Effect::ChangeResource`] 的 `on_result` 中读取快照。
    /// 嵌套写入返回后恢复外层快照。缺少结果上下文时求值报错。
    ResourceChange {
        /// 需要保存或参与计算的字段。
        field: crate::model::ResourceChangeField,
    },
    /// 用 [`crate::model::Resource::read`] 查询当前余额或端点。条件比较和伤害公式共用当前求值环境。
    Resource {
        /// 目标、阵营或全场共享余额。
        resource: crate::model::Resource,
        /// 省略时读取当前值。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        field: crate::model::ResourceField,
    },
    /// 命中加成中先判断条件，成立才计算每层数值，否则取零。
    /// 支持 All、Any、Not、Compare、Slowed、HasDot、HasModifierGroup、HasModifierFrom、
    /// OnBattleSide、ContextTargetHasWeakness 和 HasWeakness。
    /// SelfUnit 指攻击者，ContextTarget 指本击目标。
    When {
        /// 条件中的比较沿用本击的数值读取范围。
        condition: Box<crate::model::Condition>,
        /// 条件成立时计算的表达式。
        value: Box<Self>,
    },
    /// 读取命中实例或目标上与攻击者有关的数据。
    Hit {
        /// 本击提供的只读数据。
        field: HitValue,
    },
    /// 取战斗中的实例编号加 1。只要仍有绑定，就能比较待结算或退场实例。
    /// 同一位置重召会取得新编号。仅比较存活单位时用 [`crate::model::Condition::SameUnit`]。
    Instance { target: Target },
    /// 读取当前阵营、在场单位或求值者的基础面板。
    Field {
        /// 需要读取的数据。
        field: FieldValue,
    },
    /// 两侧满足条件时取 1，否则取 0。可与实时属性转化相乘。
    Test {
        /// 左侧表达式。
        left: Box<Expression>,
        /// 与条件树共用的比较运算。
        comparison: crate::model::Comparison,
        /// 右侧表达式。
        right: Box<Expression>,
    },
    /// 从当前事件或攻击快照读取数值，所需上下文缺失时返回错误。
    Event {
        /// 当前事件应提供的数值项。
        field: crate::model::EventValue,
    },
    /// 读取当前求值单位的属性。
    Attribute {
        /// 要读取的属性。
        stat: Attribute,
        /// 默认取基本区，[`Read::Total`] 同时计入额外区。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        read: Read,
    },
    /// 读取表达式来源、动作主目标或当前选中目标的属性。
    TargetAttribute {
        /// 属性所属的绑定单位。
        target: Target,
        /// 要读取的属性。
        stat: Attribute,
        /// 默认取基本区，[`Read::Total`] 同时计入额外区。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        read: Read,
    },
    /// 读取已绑定单位的生命值，无需重新选人。
    TargetHealth {
        /// 生命或护盾所属的绑定单位。
        target: Target,
        /// 读取当前值、上限或累计量。
        field: TargetHealthField,
    },
    /// 读取当前专属终结技资源上限，包含提拔和状态扩容，目标未配置该资源时返回错误。
    TargetMaxUltimateResource {
        /// 资源所属的绑定单位。
        target: Target,
    },
    /// 读取目标当前持有的专属终结技资源。
    TargetUltimateResource {
        /// 资源所属的绑定单位。
        target: Target,
    },
    /// 读取已绑定队员的好活余额，包含当前额外回合可用的临时份额。
    TargetBanger {
        /// 本次读取的队员。
        target: Target,
    },
    /// 读取已绑定单位当前的普通能量。
    TargetEnergy {
        /// 普通能量所属的绑定单位。
        target: Target,
    },
    /// 读取已绑定目标的能量上限。
    TargetMaxEnergy {
        /// 提供普通能量上限的绑定单位。
        target: Target,
    },
    /// 读取一个单位的技能槽或费用。先解析目标，再按 [SkillSelector] 确定技能。
    ///
    /// 在 [crate::model::Effect::SetDynamicValue] 中，[Target::SelfUnit] 指写入接收者。
    /// 跨单位保存本次施放的费用时可指定 [Target::ActionCaster]。目标或技能无法唯一
    /// 确定时求值失败，本次接收者的变量保持原值。
    ///
    /// [crate::model::Effect::WithNamedTarget] 绑定单位后可用 [Target::ContextTarget]
    /// 读取其技能。将结果交给 [crate::model::Effect::SetScopedDynamicValue] 可保存到调用帧，
    /// 交给 [crate::model::ModifierVariable::set] 可保存到指定状态实例。
    TargetSkillProperty {
        /// 持有技能的单个单位。
        target: Target,
        /// 由装配方明确选择具名槽或正在施放的技能。
        skill: SkillSelector,
        /// 从该技能读取的数值。
        property: SkillProperty,
    },
    /// 按来源、持有者和状态名读取唯一非共享实例的变量。
    ModifierDynamicValue {
        /// 来源和持有者均相对当前求值单位解析。
        variable: Box<crate::model::ModifierVariable>,
        /// 仅在实例存在且键尚未写入时使用。`None` 表示缺值时报错。
        default: Option<f64>,
    },
    /// 读取求值单位施加的首个匹配的非共享状态层数，缺失时取零。
    ModifierStacks {
        /// 状态标识。
        id: String,
        /// 承受状态的绑定单位。
        target: Target,
    },
    /// 对一个持有者身上的同名非共享实例做聚合。每次求值都读取当前实例。
    /// 倍率用 [`Self::Multiply`] 在聚合后计算，再将结果写到调用方选定的变量。
    /// 只取求值者施加的首个实例层数时用 [`Self::ModifierStacks`]。
    ModifierAggregate {
        /// 承受状态的单个绑定单位。
        target: Target,
        /// 状态标识。
        id: String,
        /// `Some` 限定单个已绑定的施加者，`None` 汇总所有来源。
        source: Option<Target>,
        /// 要读取的实例字段和聚合方式。
        operation: ModifierAggregation,
    },
    /// 求值单位含状态加成的幸运一击率，缺少货币战争面板时返回错误。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    LuckyHitRate,
    /// 读取求值方当前的在场单位数，跳过独立战斗事件。
    TeamCount {
        /// 为真时只计在场忆灵和活动中的传统召唤轴。
        summons_only: bool,
    },
    /// 按阵营和排统计持有指定互斥组状态的在场存活单位。每个持有者只计一次，包含暂不可选单位。
    ModifierGroupCount {
        /// 与 StackMode::ReplaceGroup 的组号一致。
        group: u32,
        /// 相对求值单位选择阵营。
        side: TargetSide,
        /// 只计入该排的单位。
        row: BattleRow,
    },
    /// 同阵营存活且有护盾的目标数，每个目标只计一次。
    ShieldedAllyCount {
        /// 为真时跳过求值单位自身。
        exclude_self: bool,
        /// 为真时仅统计前排。
        front_only: bool,
    },
    /// 读取目标剩余的主韧性条数，含当前条。
    TargetToughnessBars { target: Target },
    /// 读取已绑定目标的当前韧性，ratio 为真时返回其占韧性上限的比例。
    TargetToughness {
        /// 韧性所属的绑定单位。
        target: Target,
        /// 为假时取绝对值。为真时零韧性直接返回零，非零时须有有效上限。
        ratio: bool,
    },
    /// 读取目标当前的弱点种类数，天然和临时弱点按属性去重。
    WeaknessCount { target: Target },
    /// 读取目标的韧性上限，已击破时仍可读取。未配置上限时返回错误。
    TargetMaxToughness {
        /// 提供韧性上限的绑定单位。
        target: Target,
    },
    /// 读取绑定目标的持久变量，未写入时返回给定初值。
    TargetVariable {
        /// 先解析绑定单位，再查询该单位的持久变量表。
        target: Target,
        /// 由完整变量名（含装配前缀）生成的数字键。
        key: ValueKey,
        /// 仅在已找到单位但变量缺值时使用，已有的零值会保留。
        default: f64,
    },
    /// 读取当前选人或命中的上下文。
    TargetContext {
        /// 当前选人、命中或弹射步骤提供的字段。
        field: TargetContextField,
    },
    /// 入场生命上限，独立于战斗中的上限修正。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    InitialMaxHp,
    /// 求值单位当前的生命上限，含战斗中的修正。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    MaxHp,
    /// 求值单位当前可恢复到的生命上限。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    RecoverableHpCap,
    /// 求值单位累计损失的生命量。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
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
    /// 按数字键读取单位持久变量。
    Variable {
        /// 求值单位的持久变量键，缺值时返回错误。
        key: ValueKey,
    },
    /// 读取单位持久变量，尚未写入时使用指定初值。
    VariableOrDefault {
        /// 求值单位的持久变量键。
        key: ValueKey,
        /// 仅在缺值时使用，已有的零值会保留。
        default: f64,
    },
    /// 读取求值单位最内层匹配帧的临时槽。该槽未写入时直接报错，外层同号槽被遮蔽。
    ScopedVariable {
        /// 临时变量所属调用范围。
        scope: DynamicScope,
        /// 由本帧的写入效果和读取表达式共用的槽号。
        id: VariableId,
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
        /// 分母有效且非零时才求值的分子。
        left: Box<Self>,
        /// 优先求值的分母，正零和负零均会触发错误。
        right: Box<Self>,
    },
    /// 取两侧数值的较小值。
    ///
    /// 限幅累加时先用 [`Self::Add`] 计算旧值加增量。有下限时用 [`Self::Maximum`]
    /// 取和与下限的较大值。有上限时再用本节点取当前结果与上限的较小值。
    /// 每次在原作用域中求值并写回一次，持久变量的监听器只观察最终变化。
    /// 装配时应核对下限不高于上限。若执行时两者交叉，按此顺序计算会得到上限。
    Minimum {
        /// 先求值的候选项。
        left: Box<Self>,
        /// 左侧求值成功后参与比较的候选项。
        right: Box<Self>,
    },
    /// 取两侧数值的较大值。
    Maximum {
        /// 左侧表达式。
        left: Box<Self>,
        /// 右侧表达式。
        right: Box<Self>,
    },
    /// 向下取整，例如 `-1.2` 得到 `-2.0`。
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

/// [`Expression::ModifierAggregate`] 的聚合方式。同源的独立实例逐个参与计算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum ModifierAggregation {
    /// 求实际层数之和。空集合的和为零。
    SumStacks,
    /// 取各实例当前层数上限的最大值，包含施加时覆盖的上限。空集合没有最大值，求值报错。
    MaxStackLimit,
}

/// [Expression::TargetSkillProperty] 的技能来源。装配时应先确认脚本的读取目标和技能键。
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum SkillSelector {
    /// 按 [crate::model::Action::id] 精确匹配目标当前动作表。空白、缺失或重名时报错。
    /// 每次读取都使用当前形态和阶段的动作表，技能无需处于可施放状态。
    Named(String),
    /// 读取目标正在施放的单位技能，沿用施放时的槽和定义。
    /// 目标并非当前施放者、没有施放或动作没有单位技能槽时返回错误。
    Current,
}

/// 目标技能的数值属性。费用读取沿用战斗规则，读取过程中保留资源和抵扣层数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum SkillProperty {
    /// 技能在所属动作表内从零开始的下标。跨表比较当前动作身份用 [FieldValue::ActionIdentity]。
    /// 外部编号与本表顺序的对应关系由装配方核对。
    SlotIndex,
    /// 此刻正常施放所需的战技点，计入免耗和强化普攻抵扣。支付后读取会按剩余状态重算。
    SkillPointCost,
    /// 动作定义的普通能量需求 [crate::model::Action::energy_cost]，单位为点。
    /// 专属终结技资源门槛和本次实际支付量另行结算。
    EnergyCost,
}

/// 命中加成专用数据。布尔量成立时取 1，否则取 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum HitValue {
    /// 提供本条加成的实例层数。
    Stacks,
    /// 目标的负面状态数量。
    DebuffCount,
    /// 目标当前的持续伤害实例数，含击破持续伤害。叠层和多种属性别名只计一次。
    DotCount,
    /// 目标是否仍有禁锢标记或虚数击破禁锢。仅减速或推迟行动不计。
    Imprisoned,
    /// 目标是否处于减防状态。
    DefenseDown,
    /// 目标指定组的状态是否由攻击者施加。
    MarkedByAttacker(u32),
    /// 目标是否仍有攻击者施加的弱点。
    WeaknessByAttacker,
}

/// 读取场景进度、在场单位和求值者的面板。基础属性来自入场面板，缺失时报错。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum FieldValue {
    /// 当前动作定义在本场的身份，无施放时为 0。只供场内相等性比较，禁止持久化或按编号匹配技能。
    ActionIdentity,
    /// 本场从 1 开始的施放编号。跨段及插入返回后保持不变，无施放时读取报错。
    CastId,
    /// 技能快照所关联的攻击编号。首次出手前读取报错。
    SkillAttackId,
    /// 技能快照中的行为标记位。
    SkillFlags,
    /// 技能快照的初始名单长度，后续阵亡或召唤均保留原值。
    SkillTargetCount,
    /// 引起当前插入的施放编号。请求来自施放之外时读取报错。
    InsertCastId,
    /// 触发当前插入的攻击实例编号。无关联攻击时读取报错。
    InsertAttackId,
    /// 阿哈时刻正在进行时取 1。
    InMoment,
    /// 当前波次，从 1 开始。清场动作的余段仍读旧波次，新波敌人入场通知前递增。
    CurrentWave,
    /// 场景配置的总波数。与 [`Self::CurrentWave`] 比较可判断末波。
    /// 同波补位、召唤和转阶段均沿用原波次。
    TotalWaves,
    /// 玩家侧当前存活的参战角色数，双方读取同一结果。包含不可选者、后援和界外角色。
    /// 变身实体代原主计一次，暂离者、忆灵和独立召唤轴不计入。
    /// 按阵营统计全部单位时用 [`Expression::TeamCount`] 或 [`Self::EnemyCount`]。
    LivingCharacters,
    /// 本方参战阵容内指定命途的人数。
    PathCount(crate::model::BattlePath),
    /// 在场、存活的对方单位数。
    EnemyCount,
    /// 我方有护盾的存活阵容角色数。
    ShieldedCharacters,
    /// 当前战技点上限。
    SkillPointCap,
    /// 尚未消耗的笑点。
    Punchlines,
    /// 求值单位尚未到期的好活当赏总量。未持有时返回零，与全队笑点分开。
    Banger,
    /// 当前实例从 [crate::model::Effect::TrackAttributePeak] 登记起的最高属性总值。
    /// 尚未登记就读取时返回错误。读取本身不更新记录。
    AttributePeak(Attribute),
    /// 基础攻击力。
    BaseAttack,
    /// 基础防御力。
    BaseDefense,
    /// 基础速度。
    BaseSpeed,
}

/// 目标当前的生命数据。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum TargetHealthField {
    /// 当前尚可吸收的全部护盾量。
    Shield,
    /// 当前生命值，护盾另计。
    Hp,
    /// 战斗中经修正的生命上限。
    MaxHp,
    /// 当前可恢复到的生命上限。
    RecoverableHpCap,
    /// 目标累计损失的生命量。
    AccumulatedHpLoss,
}

/// 目标和命中序号从 1 开始，距离以同排站位格数计。
///
/// 需要当前目标和选人上下文。缺少字段所需的主目标、命中或弹射信息时返回错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum TargetContextField {
    /// 当前目标是主目标时返回 1，否则返回 0。
    IsPrimary,
    /// 筛选时按候选顺序从 1 编号，子效果按排序和抽取后的顺序重新从 1 编号。
    /// 重复入选分别编号，跳过失效目标时保留其位置。
    TargetIndex,
    /// 本次选定的名单长度，含重复抽取。选人条件中尚无此值。
    /// 按名单分摊倍率见 [`Expression::split_in_targets`]。
    SelectionCount,
    /// 动态伤害或削韧效果中当前段的序号。整次攻击累计的命中数用 [`crate::model::EventValue::HitIndex`]。
    HitIndex,
    /// 本轮弹射的段号，从 1 开始。
    BounceIndex,
    /// 本次弹射此前选中当前实例的次数。无放回抽取开始新一轮时继续累计，重召的实例单独计数。
    PreviousHits,
    /// repeat_factor 的 PreviousHits 次方，首次命中为 1。
    RepeatFactor,
    /// 主目标锚点与当前目标的槽位差绝对值，要求双方同阵营、同排且都有队列站位。
    Distance,
}

/// 变量在当前求值单位内的寻址方式。
#[derive(Clone, Copy)]
pub(crate) enum VariableRef<'a> {
    /// 按装配时分配的编号直接访问槽位。
    Local(VariableId),
    /// 借用节点中的数字键访问变量或资源。
    Key(&'a ValueKey),
    /// 按临时作用域和帧内槽号读取。
    Scoped(DynamicScope, VariableId),
}

#[derive(Clone, Copy)]
pub(crate) struct HealthValues {
    pub initial_max_hp: f64,
    pub max_hp: f64,
    pub recoverable_hp_cap: f64,
    pub accumulated_hp_loss: f64,
}

impl Expression {
    /// 建场时遍历所有分支，包括运行时可能短路的分支。这里只检查读取范围，
    /// 算术与属性求值留到命中筛选通过后执行。
    pub(crate) fn validate_hit(&self) -> Result<(), String> {
        use crate::model::Condition;

        fn check_target(target: Target) -> Result<(), String> {
            match target {
                Target::SelfUnit | Target::ContextTarget => Ok(()),
                _ => Err(format!("unsupported hit target {target:?}")),
            }
        }

        fn check_condition(condition: &Condition) -> Result<(), String> {
            match condition {
                Condition::All { conditions } | Condition::Any { conditions } => {
                    conditions.iter().try_for_each(check_condition)
                }
                Condition::Not { condition } => check_condition(condition),
                Condition::Compare { left, right, .. } => {
                    left.validate_hit()?;
                    right.validate_hit()
                }
                Condition::ContextTargetHasWeakness { .. } => Ok(()),
                Condition::HasWeakness {
                    target, element, ..
                } => {
                    check_target(*target)?;
                    if let crate::weakness::WeaknessElement::Unit(provider) = element {
                        check_target(*provider)?;
                    }
                    Ok(())
                }
                Condition::HasModifierFrom { target, source, .. } => {
                    check_target(*target)?;
                    check_target(*source)
                }
                Condition::OnBattleSide { target, .. }
                | Condition::AtTeamPosition { target, .. }
                | Condition::Slowed { target }
                | Condition::HasDot { target, .. }
                | Condition::HasModifierGroup { target, .. } => check_target(*target),
                _ => Err("unsupported condition in hit bonus".into()),
            }
        }

        match self {
            Self::Resource { resource, .. } => resource.target().map_or(Ok(()), check_target),
            Self::Constant { value } if value.is_finite() => Ok(()),
            Self::Hit { .. }
            | Self::Attribute {
                stat: Attribute::Speed | Attribute::CritDamage | Attribute::BreakEffect,
                ..
            } => Ok(()),
            Self::TargetHealth {
                target,
                field: TargetHealthField::Hp | TargetHealthField::MaxHp,
            }
            | Self::TargetEnergy { target }
            | Self::TargetMaxEnergy { target }
            | Self::WeaknessCount { target } => check_target(*target),
            Self::When { condition, value } => {
                check_condition(condition)?;
                value.validate_hit()
            }
            Self::Add { left, right }
            | Self::Subtract { left, right }
            | Self::Multiply { left, right }
            | Self::Divide { left, right }
            | Self::Minimum { left, right }
            | Self::Maximum { left, right }
            | Self::Test { left, right, .. } => {
                left.validate_hit()?;
                right.validate_hit()
            }
            Self::Floor { value } | Self::Negate { value } => value.validate_hit(),
            _ => Err("unsupported expression in hit bonus".into()),
        }
    }

    /// 将总倍率或总点数除以当前选定的目标数。每人使用完整数值时直接传原表达式。
    ///
    /// [`WithTargets`](crate::model::Effect::WithTargets) 和
    /// [`WithFilteredTargets`](crate::model::Effect::WithFilteredTargets) 按筛选、排序和抽取后的
    /// 名单计数。指定 [`TargetArea::AttackTargets`](crate::model::TargetArea::AttackTargets)
    /// 可取攻击收尾时仍可选的命中者。[`ForEachAttackTarget`](crate::model::Effect::ForEachAttackTarget)
    /// 则按取出的原命中名单计数，包含随后跳过的目标。
    ///
    /// [`DynamicDamage`](crate::model::Effect::DynamicDamage) 和
    /// [`DynamicElementalDamage`](crate::model::Effect::DynamicElementalDamage) 每段重新选人，
    /// [`Target::ContextTarget`] 沿用外层名单。嵌套选人结束后恢复外层分母。
    ///
    /// 按模拟约定，空名单跳过逐人求值，中途退场的份额不再分配。分子逐次求值，
    /// 需要固定总量时先用 [`SetScopedDynamicValue`](crate::model::Effect::SetScopedDynamicValue) 保存。
    /// 缺少名单时求值报错。累计去重人数另见 [`EventValue::TargetCount`](crate::model::EventValue::TargetCount)。
    ///
    /// # 示例
    ///
    /// ```
    /// use battle_core::{expression::Expression, model::{Effect, Target}};
    /// let total = Expression::Constant { value: 120. };
    /// let hit = Effect::TrueDamage {
    ///     amount: total.split_in_targets(),
    ///     target: Target::ContextTarget,
    /// };
    /// let group = Effect::ForEachAttackTarget { effects: vec![hit] };
    /// assert!(matches!(group, Effect::ForEachAttackTarget { .. }));
    /// ```
    pub fn split_in_targets(self) -> Self {
        Self::Divide {
            left: Box::new(self),
            right: Box::new(Self::TargetContext {
                field: TargetContextField::SelectionCount,
            }),
        }
    }

    /// 用已有算术节点构造完整档数。低于起点取零，达到上限后保持上限。
    /// 起点和步长与输入值使用同一单位。
    pub fn capped_steps(self, base: u16, step: std::num::NonZeroU16, cap: u8) -> Self {
        let constant = |value| Box::new(Self::Constant { value });
        let excess = Self::Subtract {
            left: Box::new(self),
            right: constant(f64::from(base)),
        };
        let steps = Self::Floor {
            value: Box::new(Self::Divide {
                left: Box::new(excess),
                right: constant(f64::from(step.get())),
            }),
        };
        Self::Minimum {
            left: Box::new(Self::Maximum {
                left: constant(0.),
                right: Box::new(steps),
            }),
            right: constant(f64::from(cap)),
        }
    }

    /// 构造读取求值单位基本区属性的表达式。需要额外区时用 [`Self::Attribute`] 指定 [`Read::Total`]。
    pub fn attribute(stat: Attribute) -> Self {
        Self::Attribute {
            stat,
            read: Read::default(),
        }
    }
    /// 用 `lookup` 逐次查询以数字键标识的持久变量并计算结果。
    ///
    /// 每访问一个具名变量节点就查询一次，使用相同键的节点也各自查询。缺值时仅
    /// [`Self::VariableOrDefault`] 可使用默认值。临时变量、局部编号和战斗数据在此入口不可用。
    /// 缺值、非有限结果或除零时返回错误。可修正输入后重新求值，已执行的回调副作用会保留。
    ///
    /// ```
    /// # use battle_core::{expression::Expression, variables::ValueKey};
    /// let cap = ValueKey::from("cap");
    /// let ratio = Expression::Divide {
    ///     left: Box::new(Expression::Variable { key: "hp".into() }),
    ///     right: Box::new(Expression::Variable { key: cap.clone() }),
    /// };
    /// let error = ratio.evaluate(&|key| {
    ///     assert_eq!(key, &cap);
    ///     Some(0.0)
    /// }).unwrap_err();
    /// assert_eq!(error, "dynamic division by zero");
    /// ```
    pub fn evaluate(&self, lookup: &impl Fn(&ValueKey) -> Option<f64>) -> Result<f64, String> {
        self.evaluate_with_scopes(lookup, &|_, _| None)
    }
    /// 用 `lookup` 查询持久变量，用 `scoped` 按调用范围和帧内槽号查询临时变量。
    ///
    /// 调用方提供当前求值单位的两种查询。临时查询返回 `None` 时直接报错，
    /// 不回退到持久变量。其余求值顺序和错误与 [`Self::evaluate`] 相同。
    /// 局部编号需要持有者布局，[`Self::LocalVariableOrDefault`] 在此入口也会报错。
    ///
    /// ```
    /// use battle_core::{dynamic_scope::DynamicScope, expression::Expression, variables::{ValueKey, VariableId}};
    ///
    /// let count = ValueKey::from("count");
    /// let delta = Expression::Subtract {
    ///     left: Box::new(Expression::Variable { key: count.clone() }),
    ///     right: Box::new(Expression::ScopedVariable {
    ///         scope: DynamicScope::Ability,
    ///         id: VariableId::new(0),
    ///     }),
    /// };
    /// let saved = |key: &ValueKey| (key == &count).then_some(5.0);
    /// let current = |scope, id| {
    ///     (scope == DynamicScope::Ability && id == VariableId::new(0)).then_some(2.0)
    /// };
    /// assert_eq!(delta.evaluate_with_scopes(&saved, &current).unwrap(), 3.0);
    /// assert!(delta.evaluate(&saved).is_err());
    /// ```
    pub fn evaluate_with_scopes(
        &self,
        lookup: &impl Fn(&ValueKey) -> Option<f64>,
        scoped: &impl Fn(DynamicScope, VariableId) -> Option<f64>,
    ) -> Result<f64, String> {
        self.evaluate_in(
            &mut (),
            &|_, variable| match variable {
                VariableRef::Scoped(scope, id) => Ok(scoped(scope, id)),
                VariableRef::Key(key) => Ok(lookup(key)),
                VariableRef::Local(id) => Err(format!(
                    "local variable {} requires owner context",
                    id.index()
                )),
            },
            None,
            &|_, node| {
                Err(match node {
                    Self::Attribute { .. } => "attribute requires combat context",
                    Self::Event { .. } => "event value requires damage context",
                    Self::Hit { .. } | Self::When { .. } => "hit expression requires hit context",
                    _ => "target expression requires combat context",
                }
                .into())
            },
        )
    }

    /// 子表达式沿用同一持有者。查询失败直接返回错误，只有成功查询到空值时才允许取默认值。
    /// 递归时逐节点借用同一上下文。目标读取可以完成本次动作的首次绑定。
    pub(crate) fn evaluate_in<C>(
        &self,
        state: &mut C,
        lookup: &impl Fn(&C, VariableRef<'_>) -> Result<Option<f64>, String>,
        health: Option<&HealthValues>,
        read: &impl Fn(&mut C, &Self) -> Result<f64, String>,
    ) -> Result<f64, String> {
        let mut eval = |child: &Self| child.evaluate_in(state, lookup, health, read);
        let hp = || health.ok_or("health value requires combat context");
        let value = match self {
            Self::Constant { value } => *value,
            Self::Test {
                left,
                comparison,
                right,
            } => f64::from(comparison.test(eval(left)?, eval(right)?)),
            Self::InitialMaxHp => hp()?.initial_max_hp,
            Self::MaxHp => hp()?.max_hp,
            Self::RecoverableHpCap => hp()?.recoverable_hp_cap,
            Self::AccumulatedHpLoss => hp()?.accumulated_hp_loss,
            Self::LocalVariable { id } => lookup(state, VariableRef::Local(*id))?
                .ok_or_else(|| format!("unresolved local variable {}", id.index()))?,
            Self::LocalVariableOrDefault { id, default } => {
                lookup(state, VariableRef::Local(*id))?.unwrap_or(*default)
            }
            Self::Variable { key } => lookup(state, VariableRef::Key(key))?
                .ok_or_else(|| format!("unresolved dynamic key {key}"))?,
            Self::VariableOrDefault { key, default } => {
                lookup(state, VariableRef::Key(key))?.unwrap_or(*default)
            }
            Self::ScopedVariable { scope, id } => lookup(state, VariableRef::Scoped(*scope, *id))?
                .ok_or_else(|| format!("unresolved {scope:?} dynamic slot {}", id.index()))?,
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
            _ => read(state, self)?,
        };
        if !value.is_finite() {
            return Err("nonfinite dynamic expression result".into());
        }
        Ok(value)
    }
}
