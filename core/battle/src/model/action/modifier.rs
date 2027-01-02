//! 仅本次施加使用的层数、选人和分支参数。
use super::*;

/// 本次状态施加成功后，如何立即消耗一次有限寿命。
///
/// 这是脚本显式选择的模拟顺序。施加通知结束后，按安装序号找到原实例，
/// 在 [`ModifierOptions::on_success`] 前步进。移除或替换后重施的实例保留自己的计数。
/// 归零时先结清移除和回调，仍按施加成功处理。后续自然计时沿用 [`crate::modifiers::Lifetime`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum LifetimeStep {
    /// 直接扣一次计数，跳过周期效果。
    ClockOnly,
    /// 先按当前层数结算一次回合治疗和技能持续伤害，再扣一次计数。
    /// 此次结算独立于自然回合，受击治疗仍由受击触发。独立召唤轴缺少受击单位，
    /// 对该轴的持续伤害请求周期结算会在写入前报错。
    ResolvePeriodic,
}

/// 需要新层数时读取哪个值。重施已有加层状态仍按 [ModifierOptions::stack_increment] 处理。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum InitialStacks {
    /// 读取 [Effect::ApplyModifier] 的 `stacks`。[Effect::apply_modifier] 默认提供一层。
    #[default]
    Declared,
    /// 使用本次动态增量作为新建层数。需要加层模式和显式增量，表达式只求值一次。
    Increment,
}

#[cfg(feature = "diagnostics")]
fn uses_declared_stacks(initial: &InitialStacks) -> bool {
    *initial == InitialStacks::Declared
}

pub(super) fn one_stack() -> Expression {
    Expression::Constant { value: 1. }
}

impl Effect {
    /// 按默认一层构造 [Effect::ApplyModifier]。重建剩余层数时可改用动态增量。
    ///
    /// ```
    /// use battle_core::{expression::Expression, model::*};
    /// let rebuild = Effect::apply_modifier("mark", Target::SelfUnit, ModifierOptions {
    ///     initial_stacks: InitialStacks::Increment,
    ///     stack_increment: Some(Expression::Variable { key: "remaining".into() }),
    ///     skip_nonpositive_initial: true,
    ///     ..Default::default()
    /// });
    /// assert_eq!(rebuild.kind(), EffectKind::ApplyModifier);
    /// ```
    pub fn apply_modifier(id: impl Into<String>, target: Target, options: ModifierOptions) -> Self {
        Self::ApplyModifier {
            id: id.into(),
            stacks: one_stack(),
            target,
            options: Box::new(options),
        }
    }
}

/// 在一次状态施加中，给各接收者传参并按实际判定选择后续效果。
///
/// 面板、计时和层数的长期规则由 [`crate::modifiers::ModifierDefinition`] 提供。
/// 同一状态从不同技能施加时，可以选择不同的初值、刷新参数和后续任务。
/// 初始层数、上限、增量和计时在选人前求值一次。需要逐目标计算时，先在外层绑定目标。
/// [`crate::modifiers::StackMode::ExtendBySource`] 续期时沿用原层数与上限，剩余计数加一。
/// 不传参数也不关心结果时，用 [`Effect::AddModifier`]。
///
/// ```
/// use battle_core::{expression::Expression, model::*};
/// let charge = ModifierVariable {
///     id: "mark".into(), key: "charge".into(),
///     source: Target::SelfUnit, holder: Target::ContextTarget,
/// };
/// let mark = Effect::ApplyModifier {
///     id: charge.id.clone(), stacks: Expression::Constant { value: 1. },
///     target: Target::AllEnemies,
///     options: Box::new(ModifierOptions {
///         variables: vec![(charge.key.clone(), Expression::Constant { value: 2. })],
///         on_success: vec![Effect::DynamicEnergy { target: Target::SelfUnit, amount: charge.read() }],
///         ..Default::default()
///     }),
/// };
/// assert!(matches!(mark, Effect::ApplyModifier { target: Target::AllEnemies, .. }));
/// ```
///
/// # 按余量重建并恢复叠层通知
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
/// use battle_core::{expression::Expression, modifiers::{ModifierDefinition, StackMode}};
/// scene.mechanics.modifier_definitions.insert("mark".into(), ModifierDefinition {
///     stack_mode: StackMode::AddBySource, max_stacks: 4, lifetime: None, properties: vec![],
/// });
/// let apply = |options| Effect::apply_modifier("mark", Target::SelfUnit, options);
/// for value in [0., -2.] {
///     scene.allies[0].actions[0].effects = vec![apply(ModifierOptions {
///         initial_stacks: InitialStacks::Increment, skip_nonpositive_initial: true,
///         stack_increment: Some(Expression::Constant { value }), ..Default::default()
///     })];
///     assert!(simulate(&scene, 1)?.units[0].modifiers.is_empty());
/// }
/// let mark = ModifierKey::new("mark");
/// for event in [mark.on_add(), mark.on_stack()] {
///     scene.mechanics.register_trigger(Trigger::new(UnitId(0), event, vec![
///         Effect::Energy { target: Target::SelfUnit, amount: 1. },
///     ]));
/// }
/// scene.allies[0].actions[0].effects = vec![
///     apply(ModifierOptions { silent: true, ..Default::default() }), apply(Default::default()),
/// ];
/// let result = simulate(&scene, 1)?;
/// assert_eq!(result.units[0].modifiers[0].stacks, 2);
/// assert_eq!(result.units[0].energy, 1.);
/// # Ok::<(), String>(())
/// ```
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct ModifierOptions {
    /// 可另选一名已绑定的存活单位作为施加者，决定命中属性、状态快照、叠层和事件来源。
    /// 在选人前解析，来源缺席时跳过整次施加。省略时沿用当前执行者。
    /// 目标、层数、概率表达式、变量初值和后续分支仍以本次效果执行者为准。
    pub source: Option<Target>,
    /// 允许写入场上待判死的接收者。使用原绑定或显式群体，跳过已结清死亡的实例。
    /// 两种取值均保留归零损血响应和变身暂离期间的自身写入。名单中已换命者跳过。
    /// 例如在 [Effect::OpenDeathWindow] 与 [Effect::CloseDeathWindow] 之间给原目标添加标记。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "std::ops::Not::not")
    )]
    pub include_pending_death: bool,
    /// 跳过本次成功写入的新增、刷新、叠层、分类与成功通知。
    /// 仍执行即时寿命步进、实际移除通知和本次 `on_success`。后续施加独立选择。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "std::ops::Not::not")
    )]
    pub silent: bool,
    /// 新建或替换实例使用的初始层数来源。默认读效果声明的层数。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "uses_declared_stacks")
    )]
    pub initial_stacks: InitialStacks,
    /// 首次层数为非正整数时跳过新建、替换和本次判定分支，保留已有实例。
    /// 已有加层或续期实例仍按自身规则处理。默认拒绝非正的初值。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "std::ops::Not::not")
    )]
    pub skip_nonpositive_initial: bool,
    /// 实例层数上限，须为正整数。省略时从状态定义读取。
    pub max_stacks: Option<Expression>,
    /// 加层模式重施时的整数增量，范围为 -10 000 至 10 000。省略时按初始层数增加。
    /// 零表示保留层数并按本次上限截断。负值要求目标已有匹配实例且扣减后仍有层数。
    pub stack_increment: Option<Expression>,
    /// 限时状态的初始或刷新计数，须为正整数。计时事件和扣减对象沿用定义。
    pub duration_ticks: Option<Expression>,
    /// 对本次新建、刷新或续期的实例立即步进一次。省略时仅按原事件计时。
    /// 常驻定义缺少计时事件，显式请求步进会在选人前报错。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    pub lifetime_step: Option<LifetimeStep>,
    /// 本次固定概率或基础概率，免疫检查通过后逐个接收者求值一次。
    /// 省略时沿用状态定义。显式提供时替换原概率，仍由原有命中与抵抗逻辑判定。
    pub chance: Option<Chance<Expression>>,
    /// 成功时先绑定接收者，再求值全部参数，写入后才通知状态监听。
    /// 键不能为空或重复。同一实例刷新时保留未指定的键，替换会清空旧值。
    pub variables: Vec<(ValueKey, Expression)>,
    /// 写入、刷新或同源续期，并处理完状态监听后执行。
    pub on_success: Vec<Effect>,
    /// 基础概率判定未命中或触发成组免控保护时，先对当前接收者执行，再执行 `on_failure`。
    /// 固定概率未命中和直接免疫仅执行失败分支。两条分支共用本次判定结果。
    pub on_resisted: Vec<Effect>,
    /// 免疫、抵抗或概率判定失败时执行。旧状态继续保留。
    pub on_failure: Vec<Effect>,
}
