//! 将技能组装成执行者动作表中的条目。
//!
//! 把按结算顺序排列的 [`Effect`] 放入 [`Action::effects`]，再把动作加入 [`Unit::actions`]。
//! [`crate::engine::simulate`] 选招后按 [`Target`] 绑定目标，遇到分支时读取 [`Condition`]。
use super::*;
#[cfg(feature = "diagnostics")]
use crate::diagnostics::no_parameters;
use crate::elements::{DamageElement, Element};
use crate::expression::Expression;
use crate::variables::ValueKey;
use crate::weakness::{WeaknessElement, WeaknessSource};

mod semantics;
pub(crate) use semantics::{ActionTargets, BranchRole, EffectSemantics, EnemyTargets, RepeatRule};

/// 仅在对应盾层有效时提供。控制抵抗按持盾者的自然回合计时。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ShieldBonuses {
    /// 盾层生效期间增加的效果抵抗，`0.1` 表示 10%。
    pub effect_res: f64,
    /// 盾层生效期间增加的暴击伤害，`0.1` 表示 10%。
    pub crit_damage: f64,
    /// 零表示该盾不提供控制免疫。
    pub control_cooldown: u16,
    /// 仅盾的施加者本人可消耗控制免疫。
    pub self_only_control: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 伤害、治疗和护盾取基础量时使用的属性。
pub enum Scale {
    /// 以攻击力作为基础量。
    Attack,
    /// 以防御力作为基础量。
    Defense,
    /// 以生命上限作为基础量。
    MaxHp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 效果选择接收者的规则。
///
/// [`Self::AbilityTarget`] 沿用技能主目标。[`Effect::WithTargets`] 依次把选区成员绑定到
/// [`Self::ContextTarget`]，同一人的所有子效果共享该绑定。两个效果分别使用随机选择器时会各自选人。
///
/// 在队友命中的回调里，[`Self::EventSource`] 可指这次出手的队友，
/// [`Self::EventTarget`] 指本击受击者，[`Self::SelfUnit`] 指执行回调的单位。
/// 连携攻击期间，可用 [`Self::ActionCaster`] 引用发起完整动作的单位。
///
/// # 示例
///
/// 给两名敌人各扣除一次当前生命的四分之一。将子效果移出选人范围后，模拟返回错误。
///
/// ```
/// use battle_core::{engine::simulate, model::*};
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
/// # scene.waves[0].push(unit(battle_core::model::UnitId(2), 50.));
/// let cost = Effect::ConsumeHp {
///     cost: HpCost::Current { ratio: 0.25 }, minimum_hp: 1., target: Target::ContextTarget,
/// };
/// scene.allies[0].actions[0].effects = vec![Effect::WithEnemyTargets {
///     selection: EnemyTargetSelection::All, effects: vec![cost.clone()],
/// }];
/// let result = simulate(&scene, 7).unwrap();
/// assert_eq!(result.units.iter().filter(|u| u.hp == 750.).count(), 2);
///
/// scene.allies[0].actions[0].effects = vec![cost];
/// assert!(simulate(&scene, 7).unwrap_err().contains("context target"));
/// ```
pub enum Target {
    /// 主人当前在场的存活忆灵。
    OwnedMemosprite,
    /// 动作主目标当前在场的存活忆灵。施加状态时只选取这一次召唤的实例。
    AbilityTargetMemosprite,
    /// 当前忆灵所属的存活初始队员。
    MemospriteOwner,
    /// 当前敌方预留单位在本波的存活召唤者。取直接召唤者，与共享生命或是否继承弱点无关。
    /// 普通敌人、我方单位和已失去召唤者的部下没有对应目标。
    EnemySummoner,
    /// 事件来源对应的单位。可控召唤物攻击时取当前主人，忆灵攻击时取忆灵自身。
    /// 一次性召唤物的攻击来源是独立轴。它与计时条、倒计时一样，没有对应的战斗单位。
    /// 来源缺失或已倒下时，普通效果选不到目标。
    EventSource,
    /// 事件实际影响的单位。普通效果要求目标存活，退场清理按状态效果的约定处理。
    EventTarget,
    /// 当前完整动作的施放者。连携攻击切换实际出手者时仍指向原实例。
    ActionCaster,
    /// 逐目标执行时当前绑定的单位。离开选人范围后恢复外层绑定，普通效果缺少绑定时返回错误。
    ContextTarget,
    /// 读取动作或插入请求绑定的主目标。由 [`Effect::SelectNextEnemy`] 更新，
    /// [`Effect::ChoosePartyMember`] 只在子效果内绑定 [`Self::ContextTarget`]。
    /// 在扩散选区内仍指主目标，逐一作用于中心和邻位时用 [`Self::ContextTarget`]。
    AbilityTarget,
    /// 优先选择强制嘲讽来源，否则选择生命比例最低的可选敌人。
    EnemyLowestHp,
    /// 优先选择强制嘲讽来源，否则按嘲讽权重随机选敌。
    EnemyRandomTaunt,
    /// 优先选择强制嘲讽来源，否则等概率选择可选敌人。
    EnemyRandomUniform,
    /// 按阵位选择全部可选敌人，同排从左到右。状态条件检查其中任意一个。
    AllEnemies,
    /// 选择生命比例最低的存活友方，包含自身。
    AllyLowestHp,
    /// 按阵位选择全部可选友方，包含自身。同排从左到右。
    AllAllies,
    /// 仅用于添加和移除状态，覆盖初始参战队员，包含不可选及倒下者。
    ParticipantRoster,
    /// 仅用于施加我方全队光环。覆盖初始参战队员和在场友方实体，含界外忆灵，排除战斗事件。
    /// 光环结束时用 RevokeModifier 按来源撤销，避免遗漏暂离或倒下的持有者。
    TeamAuraRecipients,
    /// 仅用于写入敌方状态变量，包含当前在场的不可选敌人和等待转阶段的实例。
    EnemyField,
    /// 查询和施加时覆盖在场存活的敌人，包含不可选者。移除时还覆盖等待转阶段的敌人。
    EnemyAuraRecipients,
    /// 仅用于移除死亡事件目标自身的状态。
    DefeatedSelf,
    /// 选择当前效果执行者自身。
    SelfUnit,
}

/// 指向一个状态实例的具名变量。每次读写都按当前绑定的来源和持有者查找。
///
/// 只匹配持有者身上的非共享实例。找不到实例或同源同名实例有多个时返回错误。
/// 同一实例加层、续期时保留变量，替换或移除后重施从空值开始。
///
/// 例如，先施加 `mark`，再用以下效果把它的计数加一。首次读取用零作为初值。
///
/// ```
/// use battle_core::{expression::Expression, model::{Effect, ModifierVariable, Target}};
/// let count = ModifierVariable {
///     id: "mark".into(), key: "count".into(),
///     source: Target::SelfUnit, holder: Target::AbilityTarget,
/// };
/// let increment = count.set(Expression::Add {
///     left: Box::new(count.read_or(0.)),
///     right: Box::new(Expression::Constant { value: 1. }),
/// });
/// assert!(matches!(increment, Effect::SetModifierDynamicValue { variable, .. } if variable == count));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ModifierVariable {
    /// 施加状态的绑定单位。
    pub source: Target,
    /// 持有状态的绑定单位。
    pub holder: Target,
    /// 状态名称，与 [`Effect::AddModifier`] 一致。
    pub id: String,
    /// 实例内的非空变量键，与单位变量分开存储。
    pub key: ValueKey,
}

impl ModifierVariable {
    /// 读取当前值，尚未写入时返回错误。
    pub fn read(&self) -> Expression {
        Expression::ModifierDynamicValue {
            variable: Box::new(self.clone()),
            default: None,
        }
    }

    /// 仅当已定位的实例缺少该键时使用默认值。已有零值照常返回。
    pub fn read_or(&self, default: f64) -> Expression {
        Expression::ModifierDynamicValue {
            variable: Box::new(self.clone()),
            default: Some(default),
        }
    }

    /// 在效果执行者的上下文中求值一次，在唯一匹配的实例中定义或覆盖该键。
    /// 首次累加直接写入增量时，用 `read_or(0.)` 与增量组成 [`Expression::Add`]。
    /// 仅更新已有键时用 [`Self::set_if_defined`]。实例变量和单位同名变量各自存储。
    pub fn set(&self, value: Expression) -> Effect {
        Effect::SetModifierDynamicValue {
            variable: self.clone(),
            value,
        }
    }

    /// 先定位唯一实例。键存在时在执行者上下文中求值一次并覆盖，已有零值也参与更新。
    ///
    /// 缺键时跳过求值和写入。空键、实例缺失或不唯一、表达式求值失败均返回错误，保留原值。
    /// 允许首次定义时用 [`Self::set`]。两种写入都不触发单位持久变量的变化通知。
    pub fn set_if_defined(&self, value: Expression) -> Effect {
        Effect::SetModifierDynamicValueIfDefined {
            variable: self.clone(),
            value,
        }
    }
}

/// 指定目标角色需要调整的行动条。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AxisScope {
    /// 角色本体。
    Primary,
    /// 该角色的全部传统召唤物。
    Summons,
    /// 本体和全部传统召唤物。
    All,
}

/// 同一来源同一编号的护盾再次施加时如何合并。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum ShieldMode {
    /// 在旧盾上补足可用容量。新上限低于剩余盾量时保留旧值。
    Stack,
    /// 用封顶后的新盾量和新持续时间覆盖旧层。
    Replace,
    /// 比较旧盾余额与封顶后的新盾量，保留较大值。与叠加模式一样，持续时间取较长者。
    KeepStronger,
}

/// 主动耗血按受影响者自身的当前生命或生命上限计算，也可直接指定点数。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)
)]
pub enum HpCost {
    /// 逐个读取扣除前的当前生命。连续两次扣除一半会留下原值的四分之一，受最低保留值限制。
    Current { ratio: f64 },
    /// 按受影响者当前生命上限计算，`1.0` 表示全部生命上限。
    Max { ratio: f64 },
    /// 在执行者的环境中求值一次，所有目标使用相同的请求点数。
    Amount { value: Expression },
}

/// 弹射每段选取中心的规则。[`crate::expression::TargetContextField::PreviousHits`]
/// 记录当前单位在本次弹射中此前入选的次数，进入新一轮时继续累计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum BounceSelection {
    /// 首段命中动作主目标，后续段均匀随机。
    BoundFirst,
    /// 每段均匀随机，包括首段。
    Random,
    /// 每轮均匀无放回抽取，当前可选敌人均被选过后开始下一轮。
    RandomCycle,
    /// 首段命中动作主目标，后续优先在本次弹射中尚未选过的敌人中均匀抽取。
    /// 当前候选均已选过时，从全部候选中均匀抽取。
    PreferUnhit,
}

/// 代反击在出队时失去原攻击者后的目标处理方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum CounterFallback {
    /// 放弃这次反击。
    Cancel,
    /// 改选随机敌人。
    RandomEnemy,
}

/// 为一组子效果选择可选敌人。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EnemyTargetSelection {
    /// 按战斗顺序逐个处理全部可选敌人。
    All,
    /// 按 [`Target::EnemyRandomUniform`] 选择一名敌人。
    RandomUniform,
}

/// 敌方增援入场时从召唤者读取的项目。默认使用预留单位自己的配置。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct EnemyInheritance {
    /// 同时复制当前生命和生命上限。共享生命的部位按主体生命池同步。
    pub hp: bool,
    /// 用召唤者的自然弱点替换本次入场的自然弱点。召唤者须有明确的弱点表，允许为空。
    /// 临时植入、隐藏弱点、全弱点状态和元素抗性仍由各单位独立维护。
    pub natural_weaknesses: bool,
}

/// 召唤单位相对当前在场队列的插入点。每次入场后重排，下一项读取更新后的阵位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EnemyPlacement {
    /// 队首。
    First,
    /// 队尾。
    Last,
    /// 紧靠召唤者前方。
    BeforeCaster,
    /// 紧靠召唤者后方。
    AfterCaster,
    /// 离召唤者较近的一端，居中时靠后。
    NearestEnd,
    /// 在召唤者两侧人数较少的一侧排到最外端。两侧相同时先放队首。
    /// 每次入场重新计算，保留原有单位的相对顺序。
    KeepOnEdge,
    /// 紧靠召唤者，插到人数较少的一侧。两侧人数相同时插在召唤者后方。
    NearestAdjacent,
    /// 在本次事件中退场敌人的空位补入新单位，保留其余在场者的相对顺序。
    /// 事件目标未退场或已离开队列时返回错误。
    Vacated,
}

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
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct ModifierOptions {
    /// 可另选一名已绑定的存活单位作为施加者，决定命中属性、状态快照、叠层和事件来源。
    /// 在选人前解析，来源缺席时跳过整次施加。省略时沿用当前执行者。
    /// 目标、层数、概率表达式、变量初值和后续分支仍以本次效果执行者为准。
    pub source: Option<Target>,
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

// 同一份变体声明生成可订阅的类型。新增效果时不用同步维护名字表或处理分派分支。
macro_rules! define_effects {
    (
        $(#[$attr:meta])*
        pub enum Effect {
            $($(#[$doc:meta])* $kind:ident $({$($fields:tt)*})?),+ $(,)?
        }
    ) => {
        $(#[$attr])*
        pub enum Effect {
            $($(#[$doc])* $kind $({$($fields)*})?,)+
        }

        /// 供 [Lifecycle] 选择的效果类型。每个 [Effect] 变体对应一个同名类型。
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum EffectKind {
            $(#[doc = concat!("对应 [Effect::", stringify!($kind), "]。")] $kind,)+
        }

        impl Effect {
            /// 读取此任务的类型。参数、目标数量和实际命中次数均不影响类型。
            pub const fn kind(&self) -> EffectKind {
                match self { $(Self::$kind { .. } => EffectKind::$kind,)+ }
            }
        }

        impl EffectKind {
            /// 返回 [Trigger::action] 在效果时点上匹配的稳定名称。
            pub const fn name(self) -> &'static str {
                match self { $(Self::$kind => stringify!($kind),)+ }
            }

            pub(crate) fn from_name(name: &str) -> Option<Self> {
                match name { $(stringify!($kind) => Some(Self::$kind),)+ _ => None }
            }
        }
    };
}

define_effects! {
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)
)]
/// 按声明顺序执行的效果树，分支只携带各自所需参数。
///
/// 同一列表里，前一项触发的同步事件先结算，后一项能读到更新后的状态。
/// [`Self::Conditional`] 只执行选中的分支，[`Self::Repeat`] 在进入循环时确定次数。
/// [`Self::Request`] 把后续工作交给调度器，当前列表继续执行。
///
/// - 单体、扩散和群体用 [`TargetPattern::with_effects`]，需要筛选和空集处理时用 [`Self::WithFilteredTargets`]。
/// - 多段共用基础量用 [`Self::Damage`]，逐段逐人求值用 [`Self::DynamicDamage`]。
///   多项效果共用段号用 [`Self::AttackSegment`]，独立统计受击名单用 [`Self::AttackInstance`]。
/// - 借用其他单位的属性用 [`Self::ElementalDamageBy`]。需要指定附伤的出手者和面板时用
///   [`Self::AdditionalDamageBy`]，指定治疗者用 [`Self::HealBy`]。
/// - [`Self::AddModifier`] 引用场景的状态定义。按目标移除用 [`Self::RemoveModifier`]，
///   按施加者清理所有持有者用 [`Self::RevokeModifier`]。
/// - 按名字跨效果传值用 [`Self::SetDynamicValue`]，单次调用内共享临时值用 [`Self::WithDynamicScope`]。
///   固定回能用 [`Self::Energy`]，按能量恢复效率回能用 [`Self::RegenerateEnergy`]。
///   需要设定余额或读取溢出时用 [`Self::ChangeResource`]。
/// - [`Self::Advance`] 调整当前距离，[`Self::AdvanceNext`] 留到下次重排，
///   [`Self::RequestExtraTurn`] 单独申请额外回合。
///
/// # 示例
///
/// 执行者初始生命为 1000。先获得护盾，再耗血至下限，最后治疗 100 点。耗血保留护盾。
///
/// ```
/// use battle_core::{engine::simulate, model::*};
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
/// let target = Target::SelfUnit;
/// scene.allies[0].actions[0].effects = vec![
///     Effect::Shield {
///         scale: Scale::Defense, ratio: 0., flat: 80., max_total: 60.,
///         duration_turns: 2, target,
///     },
///     Effect::ConsumeHp { cost: HpCost::Max { ratio: 1. }, minimum_hp: 1., target },
///     Effect::Heal { scale: Scale::MaxHp, ratio: 0.1, flat: 0., target },
/// ];
/// let result = simulate(&scene, 7).unwrap();
/// let ally = result.units.iter().find(|u| u.id == battle_core::model::UnitId(0)).unwrap();
/// assert_eq!((ally.hp, ally.shield), (101., 60.));
/// ```
///
/// # 错误
///
/// 执行到非法参数、缺少必要绑定或引用未知动作的效果时，错误沿调用链返回。
/// 此前已经结算的效果可能已改变运行状态。修正输入后从原场景重新模拟。
pub enum Effect {
    /// 直接操作结束后，按记录顺序绑定当前目标并执行 on_each，再执行一次 on_complete。空批仍执行完成分支。
    ///
    /// 逐笔分支可用 [Condition::OutcomeIs] 判断当前结果。两个分支都可用 [OutcomeField::read] 读取整批统计。
    /// 嵌套回调返回后恢复外层回执。延迟任务需要的读数可事先保存到变量。
    /// 通过本对象的 [Lifecycle::on_start] 和 [Lifecycle::on_end] 订阅内层操作。
    /// 开始通知先于直接操作，结束通知在结果分支完成后派发。按类型监听时使用内层操作的 [EffectKind]。
    WithResult {
        /// 直接结算的资源、状态、驱散、治疗、护盾或伤害操作。建场时检查支持范围。
        effect: Box<Effect>,
        /// 按记录顺序执行，目标沿用记录中的生命版本。
        on_each: Vec<Effect>,
        /// 逐笔分支结束后在外层目标上下文执行一次。
        on_complete: Vec<Effect>,
    },
    /// 按已提交的伤害执行结果分支。需要沿用状态回调原有的生命检查时使用 [`Self::WithResult`]。
    ///
    /// 状态回调的执行者在本次命中的 [`BattleEvent::Hit`] 响应中复活时，
    /// 已提交的记录仍执行逐笔分支，随后执行一次完成分支。
    /// [`Condition::OutcomeSourceCurrent`] 仍检查操作开始时的生命，因此返回假。
    /// 接收者换命后，指向 [`Target::ContextTarget`] 的操作跳过原接收者。
    /// 结果分支结束后，外层回调继续按原生命检查执行资格。
    ///
    /// # 示例
    ///
    /// 按命中记录保存实扣值。订阅包装操作的结束事件时，仍使用内层伤害的事件。
    ///
    /// ```
    /// use battle_core::model::*;
    /// let hit = Effect::Damage {
    ///     scale: Scale::Attack, ratio: 1., flat: 0., hits: 1,
    ///     can_crit: false, target: Target::AllEnemies,
    /// };
    /// let end = hit.on_end();
    /// let operation = Effect::WithCommittedHit {
    ///     effect: Box::new(hit),
    ///     on_each: vec![Effect::SetDynamicValue {
    ///         key: "loss".into(), target: Target::ContextTarget,
    ///         value: OutcomeField::Actual.read(),
    ///     }],
    ///     on_complete: vec![],
    /// };
    /// assert_eq!(operation.on_end(), end);
    /// ```
    WithCommittedHit {
        /// 直接产生伤害回执的操作。建场时拒绝其他操作和直接套用的回执包装。
        effect: Box<Effect>,
        /// 沿用原接收者的生命和选区。执行者复活后跳过中断的记录。
        on_each: Vec<Effect>,
        /// 在外层目标上下文中读取整批统计，包括中断的记录。
        on_complete: Vec<Effect>,
    },
    /// 保留脚本中尚未绑定的操作。实际执行到这里时返回原始位置和操作名。
    /// 未选中的条件分支和没有触发的回调不会报错。
    PendingTask {
        /// 脚本源文件的逻辑路径。
        source: String,
        /// 相对源文件根节点的 JSON 指针。
        pointer: String,
        /// 原始任务类型或尚未解析的引用名。
        kind: String,
    },
    /// 在 BeforeFrontCharacterDamage 中抵挡本次攻击对事件目标的伤害。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    GuardAttackTarget,
    /// 按本次伤害的来源与目标结算派生真实伤害。
    EventSourceTrueDamage { amount: Expression },
    /// 将本人施加在退场目标上的状态转移给单个存活目标。
    TransferModifier { id: String, target: Target },
    /// 按敌人强度、当前生命降序重排本人施加的层数。退场时将事件目标
    /// 的层数按同一优先级依次填入其余持有者，超过实例上限的部分继续转移。
    /// 普通重排若超出目标的实例上限，在改动层数前报错。
    RedistributeModifier { id: String, from_exit: bool },
    /// 濒死时先清除可驱散负面，再按自身生命上限治疗自己。
    PreventDeathHeal { fraction: f64 },
    /// 濒死拦截时先解除负面，再按救援者生命上限的比例和固定值治疗。
    PreventDeathByHealer { ratio: f64, flat: f64 },
    /// 濒死时先按自身生命上限治疗自己，再清除可驱散负面。治疗读取驱散前的受疗修正。
    PreventDeathHealBeforeDispel { fraction: f64 },
    /// 在 [`BattleEvent::BeforeIncapacitation`] 中由执行者治疗本次归零的单位。
    /// 已获救的目标跳过本次效果。在其他窗口使用会报错。
    PreventDeathHealPoints {
        /// 在执行者上下文求值的非负基础点数，随后应用治疗和受疗加成。
        amount: Expression,
        /// 治疗结算后是否清除受疗者的可驱散负面状态。
        dispel_after: bool,
    },
    /// 按施放者表达式结算已确定数值的追加真实伤害。
    TrueDamage { amount: Expression, target: Target },
    /// 按结算前当前生命值造成真实伤害。
    FixedDamage { target: Target },
    /// 对目标造成按其当前生命上限计算的真实伤害。
    MaxHpTrueDamage { ratio: f64, target: Target },
    /// 启用同一主人指定动作的空闲召唤轴。立即行动或轴位已满时直接排队。
    DeploySingleUseSummon { action: String, immediate: bool },
    /// 令施放者唯一在场的常驻召唤物插入一次行动，保留自然行动距离。
    /// 同一召唤物已有待执行的续击时保留最早请求。其他即时行动各自排队。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ResumeSummon,
    /// 一次性召唤物的动作末尾标记。此类轴位初始待命，自身行动结束后退场。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    DismissSummon,
    /// 切换常驻召唤物在场状态，或令已在场的召唤物插入一次行动。
    ControlSummon {
        id: String,
        active: bool,
        immediate: bool,
    },
    /// 调用参演者的群攻规则，`technique` 指定是否按秘技处理。
    #[cfg_attr(feature = "diagnostics", serde(rename = "wolf_box"))]
    PerformerArea { technique: bool },
    /// 调用参演者的连续攻击规则。
    #[cfg_attr(feature = "diagnostics", serde(rename = "wolf_barrage"))]
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    PerformerSequence,
    /// 共享笑点。在万相期间同一余额按爽点使用。
    GainPunchlines { amount: f64 },
    /// 在执行者的变量环境计算增加量，沿用共享余额与笑点获得事件。
    GainDynamicPunchlines {
        /// 有限非负的笑点增加量。
        amount: Expression,
    },
    /// 从共享余额扣除至多指定数量的整点笑点，小数余额保留。
    SpendPunchlines {
        /// 希望扣除的点数。
        amount: u32,
        /// 将实际扣除量写入执行者的持久变量，未扣到时写入零。
        result: ValueKey,
    },
    /// 当前动作结束后以指定笑点发动额外时刻，保留共享余额和常规轴进度。
    /// 换波时撤销尚未开始的额外时刻。已经开始的时刻在新波次继续施放。
    ExtraMoment { punchlines: f64 },
    /// 将一批独立计时的好活当赏交给指定目标。
    GiveBanger { target: Target, amount: f64 },
    /// 以固定笑点插入目标的欢愉技。升格后指定星神时先强化施放者的欢愉技，
    /// 再由星神按指定比例均分前一动作的伤害。换波时撤销未开始的请求，已施放前置技能的联动继续压轴。
    RequestElation {
        target: Target,
        punchlines: f64,
        promoted_multiplier: f64,
        promoted_share: f64,
    },
    /// 重放当前施放者的终结技。无法重放时改为请求额外回合。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ReplayUltimateOrExtraTurn,
    /// 在 [`BattleEvent::BeforeActionCopy`] 窗口请求复制当前动作。多个请求合并为一次。
    /// 副本独立占用动作次数并结算效果，免除原动作费用。副本结束后，原施放者仍具备资格时才为原动作付款。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    CopyAction,
    /// 按自身或存活队友中最高的好活当赏结算欢愉附加伤害。
    ElationAdditionalDamage {
        element: Element,
        ratio: f64,
        target: Target,
        highest_banger: bool,
    },
    /// 将一段欢愉伤害的总倍率均分给当前可选敌人。
    SplitElationDamage { element: Element, ratio: f64 },
    /// 同 [`Self::SplitElationDamage`]，在攻击开始后对非空名单求一次总倍率。
    /// 按该段选定的全体敌人数量均分，途中退场的份额不再分配。各目标独立结算防御等乘区。
    DynamicSplitElationDamage {
        /// 本段的固定元素。
        element: Element,
        /// 执行者提供的非负有限总倍率，1 表示 100%。
        ratio: Expression,
    },
    /// 每次执行时读取一次欢愉倍率，每名目标使用同一倍率。直接命中在攻击开始回调后求值。
    ///
    /// 全体敌人均分一段总倍率用 [`Self::DynamicSplitElationDamage`]。自选名单时在
    /// [`Self::WithTargets`] 内对 [`Target::ContextTarget`] 使用 [`Expression::split_in_targets`]。
    /// 需要共用段号时用 [`Self::AttackSegment`] 包住选人效果。
    DynamicElationDamage {
        /// `None` 沿用执行者面板。指定单位时沿用 [`Self::ElationDamageBy`] 的存活检查与归属。
        source: Option<Target>,
        /// 每次执行解析一次元素。
        element: DamageElement,
        /// 在执行者上下文求值的非负有限倍率，1 表示 100%。
        ratio: Expression,
        /// 承受伤害的单位。
        target: Target,
        /// 启用时沿用 [`Self::ElationDamageBy`] 的附伤及收尾名单规则。
        additional: bool,
    },
    /// 将好活当赏发给执行者自身。
    GainBanger { amount: f64 },
    /// 增加常规时刻行动轴的速度。
    BoostMomentSpeed { amount: f64 },
    /// 按标准距离提前时刻行动轴，比例须在闭区间 `0..=1` 内。
    AdvanceMoment { fraction: f64 },
    /// 令使作为独立伤害来源，沿用所在追击的命中流程。
    EmanatorDamage { ratio: f64 },
    /// 按时刻基础量、倍率和实时欢愉度结算。
    ElationDamage {
        element: Element,
        ratio: f64,
        target: Target,
    },
    /// 使用绑定单位的欢愉度、好活、装备与暴击面板，攻击和来源标记仍归施放者。
    ///
    /// 附伤以 [Target::EventSource] 为面板时，出手也归事件来源。攻击收尾时，
    /// [Target::AllEnemies] 附伤按本次直接命中名单逐人结算。
    ElationDamageBy {
        /// 已绑定的面板提供者。退场后跳过本次效果。
        source: Target,
        /// 本段伤害的属性。
        element: Element,
        /// 相对于欢愉基础伤害的倍率。
        ratio: f64,
        /// 承受伤害的单位。
        target: Target,
        /// 启用时作为附加伤害结算。
        additional: bool,
    },
    /// 快照本时刻我方非真实伤害，向存活敌人均分。
    SplitMomentDamage { ratio: f64 },
    /// 向施放者登记的联动规则发送角色定义的事件。
    Linked { event: LinkSignal },
    /// 以执行者为主体，让选中的在场敌方同伴共用其生命，保留各自的阵位、行动轴和韧性。
    /// 本人和已加入同组的成员可重复选中。跨阵营、嵌套组及有独立阶段的成员会报错。
    /// 召唤时直接共享生命的部位可用 [`Mechanics::shared_hp_reserves`] 登记。
    ShareHp { target: Target },
    /// 激活施放者空闲的敌人声明，距离为标准距离乘 delay_ratio。继承生命时同时复制当前值与上限。
    SummonEnemy {
        /// 选取离召唤者较近的一端，居中时靠后。关闭时总在末尾入场。
        nearest_end: bool,
        inherit_hp: bool,
        delay_ratio: f64,
    },
    /// 按当前阵位放置施放者的首个空闲预留单位。适用于多个可互换的同类部下。
    SummonFirstAvailableEnemy {
        /// 根据每次召唤时的阵位决定插入点。
        position: EnemyPlacement,
        /// 同时继承召唤者的当前生命和上限。
        inherit_hp: bool,
        /// 初始行动距离与标准距离之比，须为非负有限数。
        delay_ratio: f64,
    },
    /// 激活同波中属于施放者的指定预留声明。已占用或满员时保留现场，越界时报错。
    SummonEnemyAt {
        /// 从零开始计数，包括已占用的声明。其他召唤者的声明不计入。
        reserve: usize,
        /// 相对当前队列的插入点。
        position: EnemyPlacement,
        /// 同时继承召唤者的当前生命和上限。
        inherit_hp: bool,
        /// 初始行动距离与标准距离之比，须为非负有限数。
        delay_ratio: f64,
    },
    /// 召唤敌人并按顺序对本次新实例执行创建效果。满员或预留位被占用时跳过整个节点。
    /// 完成继承、布阵和 [`BattleEvent::EnemyEntered`] 后，[`Target::ContextTarget`] 指向新实例，
    /// [`Target::SelfUnit`] 仍指向召唤者。子效果结束后恢复外层目标。
    SummonEnemyWith {
        /// 指定 [`Self::SummonEnemyAt`] 的零基预留编号，或用 `None` 选择首个空闲声明。
        reserve: Option<usize>,
        /// 相对当前队列的插入点。
        position: EnemyPlacement,
        /// 在入场事件前确定本次继承的项目。
        inherit: EnemyInheritance,
        /// 初始行动距离与标准距离之比，须为非负有限数。
        delay_ratio: f64,
        /// 每次召唤成功执行一次，空列表适用于仅需要继承的情形。
        on_created: Vec<Effect>,
    },
    /// 主人召唤指定忆灵。该忆灵仍在场时保留当前实例的状态。
    SummonMemosprite { id: UnitId },
    /// 按继承后的生命上限比例召唤忆灵。比例在零到一之间且大于零，入场监听可读到该生命值。
    SummonMemospriteAtHp { id: UnitId, fraction: f64 },
    /// 主人收回忆灵，或忆灵自行离场。
    DismissMemosprite { id: UnitId },
    /// 从闭区间等概率抽取一个整数，写入施放者的持久变量。
    RandomInteger { key: ValueKey, min: u32, max: u32 },
    /// 按施放者实时表达式进行一次固定概率判定，保留当前目标上下文。
    DynamicChance {
        probability: Expression,
        effects: Vec<Effect>,
    },
    /// 对每个目标独立判定，成功时绑定 ContextTarget。
    Chance {
        chance: Chance,
        target: Target,
        effects: Vec<Effect>,
    },
    /// 按状态顺序解除指定类别，数量按不同 ID 计算。
    Dispel {
        kind: StatusKind,
        count: Option<u16>,
        target: Target,
    },
    /// 解除最新可驱散状态，保留其他来源的同名状态。
    DispelLatest { kind: StatusKind, target: Target },
    /// 每个目标从最新可驱散实例开始移除。选中时固定该目标的实例序号，回调新施加的状态保留。
    DispelMatching {
        /// 先按类别筛选。负面效果包含控制。
        kind: StatusKind,
        /// 空列表接受全部候选，否则满足任一条件即可。同一实例最多计一次。
        any_of: Vec<DispelFilter>,
        /// 选人一次，各目标独立应用上限。
        target: Target,
        /// 允许已绑定的单个目标在生命归零后接受驱散。用于群体或随机选人时报错。
        include_defeated: bool,
        /// 在执行者环境求值一次，接受 0 到 10 000 的整数。省略时移除全部匹配实例。
        limit: Option<Expression>,
        /// 全部移除回调结束后，将实际移除的实例总数写入执行者变量。无移除时写零。
        count_key: Option<ValueKey>,
    },
    /// 按持有者和实例来源筛选后驱散。每名目标先按条件选出实例，再按安装序号从新到旧截取。
    /// 移除回调和计数时点同 [`Self::DispelMatching`]。例如，清除敌方施加的控制时，
    /// 用 [`DispelCategory::Status`] 指定控制类，并将 [`DispelOptions::source_side`] 设为 [`TargetSide::Opposing`]。
    DispelWith {
        /// 显式指定状态类别。
        category: DispelCategory,
        /// 空列表接受全部候选，否则满足任一条件即可。来源与持有者条件始终同时生效。
        any_of: Vec<DispelFilter>,
        /// 选人一次，各目标独立应用上限。
        target: Target,
        /// 在执行者环境求值一次。省略时移除全部匹配实例。
        limit: Option<Expression>,
        /// 全部移除回调结束后向执行者写入实际移除总数，含零。
        count_key: Option<ValueKey>,
        /// 控制驱散保护、来源、持有者条件及表现声明。
        options: Box<DispelOptions>,
    },
    /// 同一持有者、同一范围的相同 key 共享次数，执行前扣次。
    Limited {
        scope: LimitScope,
        key: u32,
        max_uses: u32,
        effects: Vec<Effect>,
    },
    /// 暂停敌方行动、敌方关联计时条和主动请求，轮次继续计时。
    SuspendEnemyActions {
        /// 有限且为正的实际 AV，重复施加保留剩余时间。
        duration_av: f64,
    },
    /// 暂停轮次轴自然推进。复活仍可扣除本轮余额，剩余暂停时间可以跨轮。
    SuspendCycleCountdown {
        /// 有限且为正的实际 AV，重复施加保留剩余时间。
        duration_av: f64,
    },

    /// 给单个已绑定的单位挂载 [`AbilityLifecycle`]。首次挂载时以调用者身份依次求值，
    /// 保存参数并执行初始化。重复挂载保留原参数，跳过求值和初始化。
    AddAbility {
        /// [`Mechanics::ability_lifecycles`] 中的名称。
        id: String,
        /// 明确的持有者，例如自身、事件目标或逐人选中的当前目标。
        target: Target,
        /// 能力帧的初始槽值。每个槽号只能指定一次，未提供的槽保持未赋值。
        #[cfg_attr(
            feature = "diagnostics",
            serde(default, skip_serializing_if = "Vec::is_empty")
        )]
        variables: Vec<(crate::variables::VariableId, Expression)>,
    },
    /// 解除单个已绑定单位的能力并执行 [`AbilityLifecycle::on_remove`]。
    /// 可以清理退场事件指向的原实例。已解除时跳过。
    RemoveAbility {
        /// 与挂载时相同的能力名称。
        id: String,
        /// 要解除能力的持有者。
        target: Target,
    },
    /// 执行者仍挂载此能力时，用挂载参数建立独立能力帧并执行子任务。
    /// 适用于另行触发的动作和回调，每次进入按当前挂载检查一次。
    /// 本次调用需要覆盖挂载参数时，在子任务开头用 [`Self::SetScopedDynamicValue`] 写入。
    WithAttachedAbility {
        /// 要读取的能力名称。
        id: String,
        /// 沿用本次调用的目标和事件，退出时释放临时帧。
        effects: Vec<Effect>,
    },
    /// 为本次调用建立独立的临时变量帧，正常返回或报错时均移除该帧。
    WithDynamicScope {
        /// 临时变量所属调用范围。
        scope: crate::dynamic_scope::DynamicScope,
        /// 依次执行的子效果。
        effects: Vec<Effect>,
    },
    /// 在执行者当前临时帧内写入变量。
    SetScopedDynamicValue {
        /// 临时变量所属调用范围。
        scope: crate::dynamic_scope::DynamicScope,
        /// 本帧内显式分配的槽号。不同帧可从零开始独立编号。
        id: crate::variables::VariableId,
        /// 先求值，再写入指定槽。重复写入会覆盖原值。
        value: Expression,
    },
    /// 依指定公式结算单段元素伤害。基础量为来源属性乘倍率加固定值。
    /// `AttackType::Dot` 配合默认公式且关闭暴击时，按即时持续伤害独立结算，跳过直击预告。
    /// 需要主动攻击并记录落点时使用 [Self::DotAttack]。
    /// 用 [Self::WithResult] 按原目标读取直击或即时持续伤害。分摊份额和监听器伤害各自结算。
    /// 非致死限制留下的余量计入 [OutcomeField::Overflow]，实扣为零的已提交命中仍为 [EffectStatus::Applied]。
    /// 需要把逐笔削韧计入本段时，将整个包装放入 [Self::AttackSegment]。
    /// 可指定任意元素，状态回调优先使用同元素的施加者快照。
    FormulaDamage {
        /// 设为 `true` 时，扣盾后最多将生命降到 1 点。原生命低于 1 点时保持原值。
        /// 分摊份额沿用这一限制，独立回调命中自行决定。常规命中传 `false`，诊断 JSON 可省略。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        nonlethal: bool,
        /// 计算基础量时读取的来源属性。
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: Expression,
        /// 基础量的固定加值。
        flat: Expression,
        /// 本次伤害的固定或随机元素规则。
        element: DamageElement,
        /// 本次命中类别。
        attack_type: AttackType,
        /// 基础量求值后的结算方式。
        final_formula: FinalFormulaType,
        /// 仅默认公式允许暴击。
        can_crit: bool,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 按关卡基础伤害结算的羁绊攻击。amount 已包含段权重和羁绊倍率。
    TraitDamage {
        element: Element,
        amount: f64,
        target: Target,
    },
    /// 按指定属性和命中类别结算一次元素伤害。需要削韧时另列削韧效果。
    ElementalDamage {
        /// 计算基础量时读取的来源属性。
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: Expression,
        /// 基础量的固定加值。
        flat: Expression,
        /// 本次伤害的固定或随机元素规则。
        element: DamageElement,
        /// 本次命中类别。
        attack_type: AttackType,
        /// 本次伤害是否抽取暴击。
        can_crit: bool,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 施放者发动一次普通元素命中，借用单个存活单位的实时面板。
    /// 攻击开始和逐目标伤害预览后复查面板提供者，已退场时跳过本击。倍率和固定值读取施放者变量。
    /// 元素、来源标记、暴击抽取和命中事件沿用施放者，削韧由后续效果独立指定。
    ElementalDamageBy {
        /// 在施放者的作用域内解析，提供基础属性、增伤、暴击与逐击加成。
        panel: Target,
        scale: Scale,
        ratio: Expression,
        flat: Expression,
        element: DamageElement,
        attack_type: AttackType,
        can_crit: bool,
        target: Target,
    },
    /// 对当前选中的目标结算必暴的攻击力附伤。固定暴伤取代攻击者面板，保留目标的暴伤易伤。
    CriticalAdditionalDamage {
        /// 伤害属性。
        element: Element,
        /// 施加者当前攻击力的倍率。
        ratio: f64,
        /// 本次暴击的额外伤害比例。
        crit_damage: f64,
    },
    /// 由监听者计算固定基础量，交给指定来源按其战斗属性结算一笔附伤。
    /// 保留外层的命中名单和段号，按 Pursued 分类。默认公式可暴击，其余公式跳过暴击。
    DerivedDamage {
        /// 存活的单一来源。未选中来源时跳过，不消耗随机数。
        source: Target,
        /// 在监听者与原目标上下文中求值的基础量。
        amount: Expression,
        /// 结算时使用的乘区组合。
        final_formula: FinalFormulaType,
        /// 按伤害来源的阵营选取接收者。
        target: Target,
    },
    /// 附加一笔元素伤害，沿用父攻击快照，保持段号和受击名单。
    AdditionalDamage {
        /// 设为 `true` 时，[`Target::ContextTarget`] 同时提供倍率和固定值所用的变量、伤害面板与出手身份。
        /// 缺少上下文目标时返回错误。需要保留执行者的变量时用 [`Self::AdditionalDamageBy`]。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        from_context: bool,
        /// 伤害基数使用的属性。
        scale: Scale,
        /// 基础属性的倍率。
        ratio: Expression,
        /// 基础量的固定加值。
        flat: Expression,
        /// 本次伤害的固定或随机元素规则。
        element: DamageElement,
        /// 用于伤害计算和监听器过滤的类别。
        attack_type: AttackType,
        /// 本次伤害是否抽取暴击。
        can_crit: bool,
        /// 效果目标选择器。
        target: Target,
        /// 是否额外派发 Hit，默认仅派发伤害结算。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        counts_as_hit: bool,
    },
    /// 分别指定附伤的出手者和实时面板。先在效果执行者的作用域内解析 `attacker`，
    /// 有出手者时再在同一作用域内解析 `panel`。两者在结算和伤害预览后都须存活。
    /// 倍率与固定值读取执行者变量。即使两者选中同一人，也按显式指定的单位结算，
    /// 跳过外层的状态面板快照，保留父攻击的编号、段号和命中名单。
    AdditionalDamageBy {
        /// 决定阵营、来源标记、随机流和伤害事件归属。
        attacker: Target,
        /// 提供基础属性、增伤、暴击和逐击加成。
        panel: Target,
        scale: Scale,
        ratio: Expression,
        flat: Expression,
        element: DamageElement,
        attack_type: AttackType,
        can_crit: bool,
        target: Target,
        /// 是否额外派发 Hit。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        counts_as_hit: bool,
    },
    /// 标记当前攻击组结束，供 [`BattleEvent::AfterAttack`] 监听。
    /// 后续附伤和削韧仍可计入整次攻击。[`BattleEvent::AttackCompleted`] 等到可能补充攻击的效果结束。
    /// [`Self::AttackInstance`] 在子效果结束时自行收尾。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AttackFinish,
    /// 沿用当前攻击的出手生命，失效后跳过整段。
    /// 让子效果共用一个攻击段。结束时分派一次 [`BattleEvent::AttackSegmentEnd`]。要让整个选区共用段号，
    /// 把 [`Self::WithTargets`] 放在段内。要让每位接收者各有一段，按相反顺序嵌套。
    AttackSegment { effects: Vec<Effect> },
    /// 在开始事件前重新绑定出手生命，各段共用这份绑定。
    /// 独立统计命中和受击名单。进入时分派 [`BattleEvent::AttackStart`]，退出时自动收尾并恢复外层攻击。
    /// 按组与按整次攻击统计的时点见 [`BattleEvent::AfterAttack`] 与 [`BattleEvent::AttackCompleted`]。
    AttackInstance { effects: Vec<Effect> },
    /// 联合攻击范围。各攻击保留自己的出手者和事件，伤害事件按目标累计整个范围的伤害。
    /// 同一列表内紧邻的 AttackInstance 和 LinkedAttackInstance 自动形成一组。
    JointAttack { effects: Vec<Effect> },
    /// 先完成子效果，再按致死顺序结算对方的濒死、救援、转阶段和退场。
    ///
    /// 每一击仍立即扣血和通知命中。原目标生命归零后，同范围后续伤害仍可命中，
    /// 击败归属取实际把生命扣至零的那一击。独立监听和自身耗血保持各自的结算时机。
    /// 需要跨攻击者累计伤害时，用 [`Self::JointAttack`] 明确声明攻击组。
    DeferDeathSettlement { effects: Vec<Effect> },
    /// 在当前命中（`root: false`）或最外层命中（`root: true`）结算完毕后执行子效果。
    ///
    /// 同次分摊共用一个边界，任务按登记顺序执行。事件读数、选人上下文和临时变量随任务保存，
    /// 持久变量和实时面板在执行时读取。参见 [`TargetSelection`] 中逐击为队友回能的示例。
    ///
    /// 命中参与者沿用本击发生时的生命版本，回调期间复活后再登记任务也沿用原记录。
    /// 执行前及每项子效果之间核对执行者、事件来源、目标、关联面板与共享生命池。
    /// 任一方复活、换阶段或改绑生命池时停止剩余任务。执行者还须存活，关联的召唤轴须仍有效。
    /// 事件目标归零时仍可读取登记的事件数据，子效果按各自的目标资格执行。
    ///
    /// 整次受击通知已离开命中边界时立即执行。其他上下文缺少命中边界时返回错误。
    AtHitEnd { root: bool, effects: Vec<Effect> },
    /// 主人或忆灵在自己的动作内让另一方立即发动一次独立攻击。
    LinkedAttackInstance {
        memosprite: UnitId,
        effects: Vec<Effect>,
    },
    /// 为子效果产生的伤害记录标记，供 [Condition::DamageTag] 精确匹配。
    /// 同一场景内由装配方给同一名称分配相同编号。嵌套范围优先使用内层标记。
    /// 监听器触发的新伤害独立声明标记，回到外层后继续使用原值。
    WithDamageTag { tag: u32, effects: Vec<Effect> },
    /// 在子效果内为来源的指定命中类别添加一个别名。
    WithAttackTypeAlias {
        /// 原技能声明的命中类别。
        original: AttackType,
        /// 命中条件也可匹配的类别。
        regarded_as: AttackType,
        /// 别名生效期间依次执行的效果。
        effects: Vec<Effect>,
    },
    /// 按首次命中顺序遍历不同目标，执行时跳过已退场者。队友在 AfterAttack 中读取收尾时的名单。
    /// [`Expression::split_in_targets`] 使用遍历前的完整名单长度。要先过滤，使用 [`Self::WithTargets`]
    /// 和 [`TargetArea::AttackTargets`]。
    ForEachAttackTarget {
        /// 通过 [`Target::ContextTarget`] 读取本次遍历的目标。
        effects: Vec<Effect>,
    },
    /// 将一个已绑定的在场单位记录到本场战斗的非空键。再次绑定同名键时替换旧值。
    /// 使用运行时单位编号，后续同一预留位的重召需要重新绑定。
    ///
    /// ```
    /// use battle_core::model::{Effect,Target};
    /// let name = "guard";
    /// let bind = Effect::BindNamedTarget { key: name.into(), target: Target::ContextTarget };
    /// let later = Effect::WithNamedTarget {
    ///     key: name.into(),
    ///     effects: vec![Effect::Energy { amount: 5., target: Target::ContextTarget }],
    ///     empty_effects: vec![],
    /// };
    /// assert!(matches!(bind, Effect::BindNamedTarget { .. }));
    /// assert!(matches!(later, Effect::WithNamedTarget { .. }));
    /// ```
    BindNamedTarget { key: ValueKey, target: Target },
    /// 解除指定名字与单位的绑定。重复解除同一个名字可安全跳过。
    ReleaseNamedTarget { key: ValueKey },
    /// 取出指定名字绑定的在场实例，含明确延后死亡范围里尚可继续命中的目标，临时设为 [`Target::ContextTarget`]，序号为 1。
    /// 找不到绑定或单位已经退场时，在原目标上下文执行一次 `empty_effects`。
    WithNamedTarget {
        key: ValueKey,
        effects: Vec<Effect>,
        empty_effects: Vec<Effect>,
    },
    /// 按 [`TargetSelection`] 固定名单，依次绑定 [`Target::ContextTarget`] 并执行子效果。
    /// 重复入选会执行多次。跳过失效位置时，后续序号和 [`Expression::split_in_targets`] 使用的分母保持不变。
    /// 嵌套选人结束后恢复外层绑定。需要逐段重新抽取时用 [`Self::DynamicBounce`]。
    WithTargets {
        selection: TargetSelection,
        effects: Vec<Effect>,
    },
    /// 先按条件过滤选区，再排序、限人数或随机抽取。无需条件时用 [`Self::WithTargets`]。
    ///
    /// 条件中的 [`Target::ContextTarget`] 指当前候选，`TargetIndex` 按选区遍历顺序从 1 起算。
    /// 名单在首个子效果前固定，执行时重新从 1 编号，跳过已死亡的目标。扩散沿用进入选区时的中心。
    /// 全体和命中名单可用 [`crate::model::TargetArea::AllIncludingPendingDeath`] 和
    /// [`crate::model::TargetArea::AttackTargetsIncludingPendingDeath`] 显式纳入待判定者。
    /// 条件求值失败时恢复外层目标并返回错误。[`TargetOrder::BreakBlast`] 暂不支持条件筛选。
    ///
    /// # 示例
    ///
    /// 随机为一个友方忆灵回能。场上没有忆灵时，施放者回复 5 点能量。
    ///
    /// ```
    /// use battle_core::{engine::simulate, model::*};
    /// # let unit = |id: UnitId, speed: f64| Unit {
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
    /// #     mechanics: Mechanics::default(), max_av: 125., max_actions: 1,
    /// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     allies: vec![unit(UnitId(0), 100.)], waves: vec![vec![unit(UnitId(1), 50.)]],
    /// # };
    /// let mut selection = TargetSelection::new(TargetSide::Friendly);
    /// selection.order = TargetOrder::Random;
    /// selection.count = Some(1);
    /// scene.allies[0].actions[0].effects = vec![Effect::WithFilteredTargets {
    ///     selection,
    ///     condition: Condition::IsSprite { target: Target::ContextTarget },
    ///     effects: vec![Effect::Energy { target: Target::ContextTarget, amount: 10. }],
    ///     empty_effects: vec![Effect::Energy { target: Target::SelfUnit, amount: 5. }],
    /// }];
    /// let result = simulate(&scene, 7).unwrap();
    /// assert_eq!(result.units.iter().find(|u| u.id == UnitId(0)).unwrap().energy, 5.);
    /// ```
    WithFilteredTargets {
        /// 复用选区和抽取规则，随机池仅剩一人时直接选中。
        selection: TargetSelection,
        /// 施放者对选区内每个候选求值一次。
        condition: Condition,
        /// 逐人绑定选中目标并执行。
        effects: Vec<Effect>,
        /// 选中名单为空时，在外层选人上下文中执行一次。
        empty_effects: Vec<Effect>,
    },
    /// 按 `key` 选择动态值最高的敌人，子效果用 [`Target::ContextTarget`] 读取。
    /// 在终结技顶层设置 `manual: true` 可在启动后逐段点名，省略点名时按当时的候选选择。
    WithScoredEnemy {
        key: ValueKey,
        manual: bool,
        effects: Vec<Effect>,
    },
    /// 逐个绑定敌人，对同一敌人执行完全部子效果后再处理下一个。
    WithEnemyTargets {
        /// 执行首个子效果前确定候选名单。
        selection: EnemyTargetSelection,
        /// 轮到时仍存活的候选人通过 [`Target::ContextTarget`] 传给子效果。
        effects: Vec<Effect>,
    },
    /// 先按发数有放回地均匀抽取敌人，再执行起手攻击，最后依次命中预选目标。
    /// 已失效的落点跳过，所有段与起手共用一次攻击。
    PreselectedVolley {
        /// 在起手前求值一次，允许 0 至 255 发。
        count: Expression,
        /// 即使发数为零也执行一次的起手效果。
        opening: Vec<Effect>,
        /// 每发以 ContextTarget 绑定原目标。
        effects: Vec<Effect>,
    },
    /// 进入弹射时求值一次段数，须为 1 至 255 的整数。每段开始时按 [`BounceSelection`] 确定一个落点，
    /// 所有子效果共用该 [`Target::ContextTarget`]。要求固定起手时，首段主目标失效会结束弹射。
    /// 要在起手前抽完全部落点，使用 [`Self::PreselectedVolley`]。
    DynamicBounce {
        hits: Expression,
        selection: BounceSelection,
        /// 每次重复命中的系数，取值为 0 至 1。子效果通过
        /// [`Expression::TargetContext`]
        /// 读取累乘结果，将 `field` 设为
        /// [`TargetContextField::RepeatFactor`](crate::expression::TargetContextField::RepeatFactor)。
        repeat_factor: f64,
        effects: Vec<Effect>,
    },
    /// 选择一名我方可选参战角色，子效果通过 [`Target::ContextTarget`] 读取，保留原主目标。
    /// 回合动作顶层可暂停选人。省略点名时按施放者的目标评分选择。
    ChoosePartyMember {
        /// 无候选时跳过的子效果。
        effects: Vec<Effect>,
    },
    /// 在回合动作顶层开启[分段窗口](crate::decision::DecisionPoint::SegmentTarget)，更新 [`Target::AbilityTarget`]。
    /// 省略点名时优先使用 [`AutoActionRule::segment_target`]，未配置时按 `target` 重选。
    /// 本段无人可选或点名在开始响应中失效时，清空原主目标并继续后续效果。
    SelectNextEnemy {
        /// 仅接受最低生命比例、按嘲讽权重随机或均匀随机三种单敌选择器。
        target: Target,
    },
    /// 从存活的命中目标中随机绑定一个。队友在 AfterAttack 中使用收尾时的名单，
    /// 攻击者还可选取自己在收尾回调中追加命中的目标。
    RetargetAttackRandom {
        /// 依次执行的子效果。
        effects: Vec<Effect>,
        /// 没有合适的存活已命中目标时执行的效果。
        empty_effects: Vec<Effect>,
    },
    /// 排除天然弱点后按权重选取一种属性并施加对应状态。总权重为零时跳过抽取。
    ImplantRandomWeakness {
        /// 接收弱点的单个单位。
        target: Target,
        /// 每项登记一个不同属性的单弱点修饰器，按声明顺序抽取。建场时检查重复、缺失和权重上限。
        modifiers: Vec<String>,
        /// 每个尚未拥有的属性的权重。
        missing_weight: u32,
        /// 每个已由临时状态提供的属性的权重。
        attached_weight: u32,
    },
    /// 按定义施加或刷新状态。一次施加的所有接收者共用施加前求得的普通属性值和治疗面板。
    /// 按接收者重算时，用 [`Self::WithTargets`] 逐人执行本效果。取值时机见 [`crate::modifiers::PropertyChange`]。
    AddModifier {
        /// 所属对象的稳定标识。
        id: String,
        /// 本次施加或当前持有的状态层数。
        stacks: Expression,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 给每个接收者施加状态，按 [`ModifierOptions`] 初始化变量并执行本次判定的分支。
    /// 选人、快照和命中沿用 [`Self::AddModifier`]。跳过的目标不执行任何分支。
    /// [`Target::ContextTarget`] 在初值与结果回调中均指本次接收者。
    ApplyModifier {
        /// 已登记的状态名。
        id: String,
        /// 选人前读取一次的施加层数。
        stacks: Expression,
        /// 本次施加的目标。
        target: Target,
        /// 每次施加可以采用不同的参数。
        options: Box<ModifierOptions>,
    },
    /// 给已有的本地状态逐实例加层，保留原来源、快照和寿命。找不到时跳过。
    AddModifierStacks {
        id: String,
        amount: u32,
        from_any_source: bool,
        target: Target,
    },
    /// 撤销当前施加者在各实体上留下的指定状态。按来源下标匹配，包含
    /// 不可选、已阵亡和暂时离场的持有者。其他来源、共享状态和独立召唤轴不受影响。
    /// 同一来源需要分别关闭多个效果时，应给它们分配不同的状态 ID。
    RevokeModifier {
        /// 撤销该来源下此 ID 的所有层数。
        id: String,
    },
    /// 清除选中单位上所有来源的技能和击破持续伤害，保留其他状态。
    /// 忽略常规驱散限制。先引爆再消耗时，在 Detonate 后使用同一绑定目标。
    RemoveDots { target: Target },
    /// 按状态 ID 和来源范围移除状态。EventTarget 可以清理待转阶段的原事件目标。
    RemoveModifier {
        /// 所属对象的稳定标识。
        id: String,
        /// 为 true 时移除该 ID 的全部来源。
        from_any_source: bool,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 移除触发当前状态响应的那一份状态，并结算共享镜像、回能和移除通知。
    ///
    /// 持有者和安装实例在收集响应时确定。联动出手和命中末尾任务沿用这份身份。
    /// 同源叠层和续期保留身份。原实例已被替换、移除或持有者换命时跳过。
    /// 场景监听和普通动作没有绑定实例，执行此效果时跳过。
    ///
    /// # 示例
    ///
    /// 将此响应登记在受击者的状态上，每份状态各自消耗一次。
    ///
    /// ```
    /// use battle_core::model::{BattleEvent, Effect, ModifierTrigger};
    /// let response = ModifierTrigger {
    ///     event: BattleEvent::Hit,
    ///     effects: vec![Effect::RemoveSelfModifier],
    /// };
    /// assert!(matches!(response.effects.as_slice(), [Effect::RemoveSelfModifier]));
    /// ```
    RemoveSelfModifier,
    /// 按当前条件选择一个效果分支。
    Conditional {
        /// 决定执行分支的条件。
        condition: Condition,
        /// 条件成立时依次执行的效果。
        then_effects: Vec<Effect>,
        /// 条件不成立时依次执行的效果。
        else_effects: Vec<Effect>,
    },
    /// 每轮执行前重新判断条件。达到显式上限后不再求值。
    RepeatWhile {
        /// 首次和每次循环体执行完毕后，读取当时的战斗状态。
        condition: Condition,
        /// 入口只求值一次，取 0 至 10 000 的整数。省略时若一万轮后仍未退出则报错。
        max_count: Option<Expression>,
        /// 每轮依次执行的效果。
        effects: Vec<Effect>,
    },
    /// 在入口求值一次，次数须为 0 至 10 000 的整数。零次跳过循环体，越界或含小数时返回错误。
    Repeat {
        /// 循环入口求值一次的执行次数。
        count: Expression,
        /// 依次执行的子效果。
        effects: Vec<Effect>,
    },
    /// 修改本场次共享阶段的进入门槛，保留累计值。达标后按原优先级请求进入。
    SetSharedPhaseThreshold {
        /// 已登记的阶段名称。
        key: String,
        /// 正整数，不超过进度状态的层数上限及 10000。
        threshold: u32,
    },
    /// 立即清空指定共享阶段的进度，取消待执行切换并设置成员状态。
    /// 设为生效时从头计时。当前没有存活成员时阶段保持关闭。
    /// 同一状态重复设置不会重发进出事件。
    SetSharedPhase {
        /// 已在 [Mechanics::shared_phases] 登记的阶段名。
        key: String,
        /// 为真时让当前存活成员全部进入阶段，为假时让成员全部退出。
        active: bool,
    },
    /// 排定独立行动。重复安排覆盖旧排期，取消不触发动作。
    ScheduleEvent {
        /// 引用场景中的独立事件。
        id: String,
        /// 标准距离的倍数。零表示就绪，None 表示取消。
        delay: Option<f64>,
    },
    /// 创建或重设执行者的关联计时条。相同实例、相同键始终复用一个轴位。
    ///
    /// `remaining_av` 在执行效果时求值。正值从现在重新计时，零值取消且不触发到期。
    /// 续时可读取同名变量，加上延长量后再次设置。计时期间直接写该变量会报错。
    /// 变身倒计时占用的槽位由变身维护。用同一槽位设置或取消纯计时条都会报错。
    /// 速度只负责将 AV 换算成观测距离，召唤物拉条对计时条无效。
    ///
    /// 归零时派发 [BattleEvent::TimerExpired]。用 [Trigger] 的 `subject` 匹配主人，
    /// 用 `action` 匹配键名。此效果创建的计时条静默到期，保留已回答的插入窗口。
    SetTimer {
        /// 专用动态变量键，计时期间可读取剩余 AV。
        key: ValueKey,
        /// 在行动条上显示的固定速度。
        speed: f64,
        /// 每次从当前时刻重新计时，零表示取消。
        remaining_av: Expression,
    },
    /// 保留剩余路程，按新速度更新执行者的关联计时条及同名剩余行动值。
    /// 已取消或到期的计时条保持原状。
    SetTimerSpeed {
        /// 与 [Self::SetTimer] 使用同一键。
        key: ValueKey,
        /// 在执行者的变量环境中计算的正数，包含当前全部加速层数。
        speed: Expression,
    },
    /// 将执行者本人的自然行动距离置零，包括先前累积的延后距离。
    /// 本次就绪排到先前就绪的单位之前，当前已开始的回合照常收尾。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ActImmediately,
    /// 将选中单位的自然行动距离直接置零，抵消全部延后。独立的召唤物轴和计时条保持原进度。
    /// 同批按归零前的行动顺序排列，后一次归零排到前一次之前。已开始的回合照常收尾。
    MakeTargetReady {
        /// 选择要立即行动的单位，跳过没有自然行动轴的目标。
        target: Target,
    },
    /// 按标准行动距离的倍数设置目标自然轴的剩余距离。当前正在执行的回合和下回合预存量保持原状。
    /// 比原距离短时检查提前权限，比原距离长时检查延后权限。零沿用 [Self::MakeTargetReady] 的同刻顺序。
    SetActionDistance {
        /// 有限非负比例，允许超过一轮。表达式在施放者环境中求值。
        fraction: Expression,
        /// 没有自然行动轴的目标跳过。独立召唤轴和计时条保持原进度。
        target: Target,
    },
    /// 记录执行者当前实例的属性总值峰值。第一次登记立即取值，再登记保留历史。
    /// 每批写入在通知前按同一份面板更新存活实例的峰值。峰值影响速度、生命上限或其他属性时，
    /// 重新计算到面板稳定，再保留本批结果。依赖循环导致结果无法稳定时返回错误。
    /// 用 [crate::expression::FieldValue::AttributePeak] 在该实例的表达式中读取。
    TrackAttributePeak {
        /// 使用与属性表达式 Read::Total 相同的单位和统计范围。
        stat: crate::mechanics::attributes::Attribute,
    },
    /// 以执行者自身为目标，在本人的变量环境中求值并写入已登记的局部槽位。
    /// 与按共享键写入自身一样，暂离时跳过，零血待结算且本人是事件目标时仍可写入。
    SetLocalVariable {
        /// 执行者装配时分配的局部编号。
        id: crate::variables::VariableId,
        /// 写入前计算的数值，可读取该槽位的旧值。
        value: Expression,
    },
    /// 给唯一匹配的状态实例赋值。用 [`ModifierVariable::read`] 在表达式内读取旧值。
    /// 求值或定位失败时保留旧值。
    SetModifierDynamicValue {
        /// 来源和持有者均相对效果执行者解析。
        variable: ModifierVariable,
        /// 在执行者的上下文中求值一次。
        value: Expression,
    },
    /// 按 [`ModifierVariable::set_if_defined`] 更新唯一匹配实例中已有的键。
    SetModifierDynamicValueIfDefined {
        /// 来源和持有者均相对效果执行者解析。
        variable: ModifierVariable,
        /// 仅当键存在时在执行者的上下文中求值。
        value: Expression,
    },
    /// 按余额逐笔求值并结算。单位定位绑定 [`Target::ContextTarget`]，金额由 [`Target::SelfUnit`] 求值。
    /// 逐人处理时保留选定名单的原序号与总数，轮到每人时复查接收资格。
    /// 同一效果选到同阵营多人时，战技点只按首个有效接收者计算一次。按阵营和全场定位时保留外层目标。
    /// 每笔通知结束后执行 `on_result`，实际变化为零时也执行。用 [`ResourceChangeField::read`] 读取本笔快照，
    /// 用 [`Resource::read`] 查询通知后的余额。嵌套写入结束后恢复外层快照。
    ChangeResource {
        /// 与 [Expression::Resource] 共用的定位，单位目标也可选择多人。
        resource: Resource,
        /// 增加、扣除或设值。普通能量使用固定点数。
        operation: ResourceOperation,
        /// 每个有效余额按当前状态计算一次。
        amount: Expression,
        /// 结算后的子效果。需跨动作保留的值可以用 [Self::SetDynamicValue] 保存。
        #[cfg_attr(feature = "diagnostics", serde(default, skip_serializing_if = "Vec::is_empty"))]
        on_result: Vec<Effect>,
    },
    /// 按接收者的变量环境计算并按共享键写入持久变量。
    /// 直接传入 [`Expression::Event`] 时，首位接收者写入前读取一次，整份名单共用该值。
    /// 变量、属性和组合表达式逐人求值，后续接收者可读到前一次写入及其回调的结果。
    SetDynamicValue {
        /// 接收者的持久变量键。
        key: ValueKey,
        /// 要写入、计算或应用的数值。
        value: Expression,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 常规回能。在执行者上下文求值一次，再乘各接收者当前的能量恢复效率。
    ///
    /// 逐击回能用基础点数乘本击倍率作为 `amount`。按伤害后回能的模拟约定，
    /// 将单段 [Self::FormulaDamage] 和本效果依次放入 [Self::WithTargets]，
    /// 两者共用 [Target::ContextTarget]。每次执行都重读倍率，回能时重新检查目标存活。
    /// 若命中回调可能改写倍率且两项需要共用同一值，
    /// 可在 [Self::WithDynamicScope] 内用 [Self::SetScopedDynamicValue] 保存命中前的值。
    /// 若施放者也按段回能，在逐目标循环外指定 [Target::ActionCaster]，
    /// 并从 [Action::energy_gain] 中扣除已分配的份额。
    ///
    /// `amount` 是非负的基础点数。表达式求值失败或结果为负时，本次回能报错。
    /// 接收者按当前上限入账。非零请求触发 [BattleEvent::EnergyChanged]，
    /// 以接收者为主体，执行者为来源。
    /// 固定点数用 [Self::DynamicEnergy]，带来源标签的固定点数用 [Self::TaggedEnergy]。
    ///
    /// ```
    /// use battle_core::{expression::Expression as E, model::{Effect, Target}};
    ///
    /// let key = battle_core::variables::ValueKey::from("weight");
    /// let amount = E::Multiply {
    ///     left: E::Constant { value: 8. }.into(),
    ///     right: E::Variable { key: key.clone() }.into(),
    /// };
    /// assert_eq!(amount.evaluate(&|k| (k == &key).then_some(0.25))?, 2.);
    /// let gain = Effect::RegenerateEnergy { amount, target: Target::ContextTarget };
    /// # Ok::<(), String>(())
    /// ```
    RegenerateEnergy { amount: Expression, target: Target },
    /// 按点数增减每个存活目标的专属余额，结果限制在零至当前上限之间。
    /// 每个存活目标都须配置资源。绑定动态变量时，按限幅后的实际变化更新面板并触发奖励。
    UltimateResource { amount: Expression, target: Target },
    /// 有专属资源时补至当前施放门槛，其余目标补满普通能量。
    /// 保留超额余额，施放仍须满足角色形态和状态限制。
    ActivateUltimate { target: Target },
    /// 补满目标的当前专属终结技资源，普通能量角色沿用激活终结技的回能规则。
    FillUltimate { target: Target },
    /// 敌人本人暂离阵列或按原下标返回。保留生命、状态与行动轴，满员时返回报错。
    SetEnemyFormation { present: bool },
    /// 按执行者阵营增减共享战技点，表达式给出有符号整数。实际增减受上限和余额限制。
    /// [`BattleEvent::SkillPointsGained`] 取实得量，[`BattleEvent::SkillPointsRestored`] 取含溢出的恢复请求量。
    SkillPoints { amount: Expression },
    /// 指定战技点余额所属的阵营。按该侧上限和余额截断，事件主体和来源仍为执行者。
    /// 修改对方余额时，扣点不计入参战角色的回合消费。
    TeamSkillPoints {
        /// 相对于执行者的阵营。`Friendly` 与 [`Self::SkillPoints`] 相同。
        side: TargetSide,
        /// 在执行者上下文中求值，正整数恢复，负整数扣除，零跳过。
        amount: Expression,
    },
    /// 设置来源对共享战技点上限的非负整数加值。零表示撤销，同组只取最大值。
    SkillPointCapacity { group: u32, amount: Expression },
    /// 恢复共享战技点，将超出当前上限的部分累加至施放者的储备。
    RecoverSkillPoints {
        /// 本次尝试恢复的点数。
        amount: u8,
        /// 角色组装时登记的储备变量键。
        reserve: ValueKey,
        /// 多次溢出合计可保留的点数。
        cap: u8,
    },
    /// 在回合结束监听中逐点消耗储备，补回本方战技点。
    /// 本次最多补回开始时的缺口。每点先扣储备，处理变量回调，再按当前上限恢复 1 点。
    /// 回调期间已补满时，这一点计入恢复请求量，已扣的储备保持不变。
    RefillSkillPoints {
        /// 扣减监听者名下的储备变量。
        reserve: ValueKey,
    },
    /// 带来源标签的固定能量增减。标签随本次结算传给 [`EventFlag::EnergyTag`]。
    /// 即使请求为零也派发 [`BattleEvent::EnergyChanged`]。读取实收与溢出见 [`Self::Energy`]。
    /// 按能量上限计算时，用 [Self::WithTargets] 逐人绑定 [Target::ContextTarget]。
    ///
    /// ```
    /// use battle_core::{expression::Expression, model::{BattleEvent, Condition, Effect, EventFlag, Target, Trigger, UnitId}};
    /// let grant = Effect::TaggedEnergy {
    ///     amount: Expression::Constant { value: 8.0 },
    ///     target: Target::AbilityTarget,
    ///     tag: 42,
    /// };
    /// let trigger = Trigger::new(UnitId(1), BattleEvent::EnergyChanged, vec![Effect::Conditional {
    ///     condition: Condition::EventFlag { flag: EventFlag::EnergyTag(42) },
    ///     then_effects: vec![Effect::Energy { amount: 2., target: Target::SelfUnit }],
    ///     else_effects: vec![],
    /// }]);
    /// ```
    TaggedEnergy {
        /// 在执行者上下文求值的有符号点数，按固定值结算。
        amount: Expression,
        /// 能量接收者，也是 [BattleEvent::EnergyChanged] 的主体。
        target: Target,
        /// 场景分配的能量来源标识。零也是有效标识。
        tag: u32,
    },
    /// 在执行者的变量环境中求值一次，再按 [`Self::Energy`] 结算每位接收者的固定能量变化。
    DynamicEnergy {
        /// 按所属效果解释的数值或变化量。
        amount: Expression,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 与 [`Self::Damage`] 共用每段选定的名单和命中检查，逐目标读取来源属性、倍率和固定加值。
    /// 使用 [`Target::ContextTarget`] 时沿用外层名单的序号与人数。
    DynamicDamage {
        scale: Scale,
        ratio: Expression,
        flat: Expression,
        hits: u8,
        can_crit: bool,
        target: Target,
    },
    /// 每段先复查攻击开始时绑定的生命，再确定一次元素，按 [`Self::DynamicDamage`] 的选人和求值规则结算。
    DynamicElementalDamage {
        scale: Scale,
        ratio: Expression,
        flat: Expression,
        hits: u8,
        element: DamageElement,
        attack_type: AttackType,
        can_crit: bool,
        target: Target,
    },
    /// 活着出手的单位倒下或换命后，保留已完成的命中，跳过同段剩余目标和后续段。
    /// 各段共用初始基础量，每段按 `target` 选择受击者。
    /// 选定后新增的禁选在下次选人时生效，同段逐人检查能否继续命中。按攻击力计算时，
    /// [`crate::modifiers::Property::HitAttackAddedRatio`] 的变化仍在命中前回调结束后逐击计入。
    /// 倍率和固定值也要逐目标读取时，用 [`Self::DynamicDamage`]。
    Damage {
        /// 首次结算前读取一次的来源属性，各段共用计算出的基础量。
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: f64,
        /// 基础量的固定加值。
        flat: f64,
        /// 采用同一基础量的命中次数。
        hits: u8,
        /// 本次伤害是否抽取暴击。
        can_crit: bool,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 在扣血或保命回调内将受影响者的生命提高至指定比例，不套用治疗加成。
    RestoreEventHp { fraction: f64 },
    /// 在扣血或保命回调内将受影响者的生命提高至指定点数，受可回复上限约束。
    RestoreEventHpPoints { amount: f64 },
    /// 临时实体在无法战斗前恢复生命并请求收尾。
    PreventFormDeath { heal_ratio: f64 },
    /// 清空目标在本场战斗中累计的实际损血。
    ResetHpLoss { target: Target },
    /// 本人直接进入无法战斗，跳过代偿、濒死保命和死亡触发，保留系统复活。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ForceDefeatSelf,
    /// 按生命上限的比例设置生命，`fraction` 范围为 `0..=1`，结果受可回复上限约束。
    /// 下降按耗血处理，上升直接恢复。需要应用治疗加成时用 [`Self::Heal`]。
    SetHpFraction { fraction: f64, target: Target },
    /// 绕过护盾和伤害倍率主动耗血。扣除量和 `minimum_hp` 都须有限且非负。
    /// 下限为零时允许归零，高于当前生命时保留原值。[`BattleEvent::HpConsumed`] 按实际扣除量通知。
    ConsumeHp {
        cost: HpCost,
        minimum_hp: f64,
        target: Target,
    },
    /// 将在场忆灵的生命同步为指定正值。按可恢复上限截断，跳过耗血与治疗结算。
    SetMemospriteHp { amount: Expression, target: Target },
    /// 按点数为在场的补给型忆灵恢复生命，仅触发生命变化，跳过治疗加成和治疗事件。
    SupplyMemospriteHp { amount: Expression, target: Target },
    /// 在执行者的变量环境中求一次基础治疗量。逐人结算时重读治疗加成和受治疗量加成。
    DynamicHeal { amount: Expression, target: Target },
    /// 指定一名治疗者，由其提供治疗加成并作为 [`BattleEvent::Heal`] 的主体。
    /// 执行者仍负责计算基础量和选择受疗者。共享生命时，受治疗量加成和自疗关系按直接目标判断，
    /// 直接目标与生命池持有者都须允许治疗。回复量按生命池的缺口截断，治疗事件的目标为生命池持有者。
    HealBy {
        /// 用于治疗加成和治疗事件的单一绑定单位。
        healer: Target,
        /// 加成前的治疗量。
        amount: Expression,
        /// 接受治疗的单位。
        target: Target,
    },
    /// 按来源属性计算基础治疗量，再按接收者的可回复上限结算。
    /// 正常治疗满血目标时仍派发 [`BattleEvent::Heal`]。
    Heal {
        /// 计算基础量时读取的来源属性。
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: f64,
        /// 基础量的固定加值。
        flat: f64,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 计算护盾并按容量和持续时间叠加。
    Shield {
        /// 计算基础量时读取的来源属性。
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: f64,
        /// 基础量的固定加值。
        flat: f64,
        /// 按目标现有个人盾总量计算剩余容量，包含开场盾和分层盾。已有盾量超过上限时，本次新增量为零。
        max_total: f64,
        /// 在持有者普通回合开始时递减，零表示不限回合。
        duration_turns: u16,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 按施加者与编号建立队伍共享盾层。全队在场成员优先消耗同一份容量，
    /// 剩余伤害再扣个人盾。新成员入场时继承现有容量。
    /// 同源同编号再次施放时覆盖，施加者死亡或永久离场时移除。
    /// 盾量净增加时，以施加者为主体派发一次获盾事件。破盾事件按最终耗尽盾层的受击者派发一次。
    ///
    /// ```
    /// use battle_core::{expression::Expression, model::Effect};
    /// let effect = Effect::TeamShield { key: 7, amount: Expression::Constant { value: 120. } };
    /// assert!(matches!(effect, Effect::TeamShield { key: 7, .. }));
    /// ```
    TeamShield {
        /// 同一施加者名下的盾层编号。
        key: u32,
        /// 护盾量加成前的非负盾量，施加时求值。
        amount: Expression,
    },
    /// 按施加者与编号独立计时和封顶，表达式给出加成前的盾量。
    /// [`ShieldMode`] 决定合并后的余额与持续时间。仅盾量净增加时派发 [`BattleEvent::ShieldGained`]，
    /// [`EventValue::ShieldAmount`] 给出增加量。盾量或上限为零时跳过本次施加。
    LayeredShield {
        /// 同一施加者名下区分盾层的编号。
        key: u32,
        /// 同一持有者再次获得该层时的合并规则。
        mode: ShieldMode,
        amount: Expression,
        /// 施加时求值的最终上限，含护盾量加成。
        max_total: Expression,
        duration_turns: u16,
        target: Target,
    },
    /// 按固定点数增减能量，余额限制在零与目标的能量上限之间。
    /// 非零请求即使没有改变余额也会派发 [`BattleEvent::EnergyChanged`]。
    /// 用 [`EventValue::RequestedEnergy`]、[`EventValue::EnergyDelta`] 和 [`EventValue::EnergyOverflowAmount`]
    /// 分别读取请求量、实际增减和上溢量。普通能量上限为零且使用专属资源时，保留请求量供监听转换，
    /// 实际变化与上溢量均为零。需要按恢复效率回能时用 [`Self::RegenerateEnergy`]。
    Energy {
        /// 按所属效果解释的数值或变化量。
        amount: f64,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 设置当前速度并保留行动距离。
    Speed {
        /// 要写入、计算或应用的数值。
        value: f64,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 逐目标调整行动距离。正在执行的轴在本回合重排时生效，其他轴立即生效。
    AdvanceByTurn {
        /// 标准行动距离的比例，负数表示延后。
        fraction: f64,
        target: Target,
    },
    /// 将距离提前量累计到下次普通回合重排。
    AdvanceNext {
        /// 以标准行动距离为基数的提前比例，负值表示延后。
        fraction: f64,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 覆盖目标下次普通回合结束时的重排距离。当前距离保持不变。
    /// 后续 [`Self::AdvanceNext`] 从新距离继续调整。按相对原排期的变化检查提前或延后权限。
    SetNextTurnDistance {
        /// 在执行者上下文求值。1 表示标准距离，0 表示立即就绪。负值或距离溢出时报错。
        ratio: Expression,
        target: Target,
    },
    /// 主动攻击造成持续伤害，记录攻击目标，保留持续伤害的事件分类。
    DotAttack {
        element: Element,
        ratio: f64,
        target: Target,
    },
    /// 立即结算一次攻击力倍率的持续伤害。
    InstantDot {
        element: Element,
        ratio: f64,
        target: Target,
    },
    /// 每次执行时重新读取施加者的攻击力倍率，随后对选中目标结算即时持续伤害。
    DynamicInstantDot {
        element: Element,
        ratio: Expression,
        target: Target,
    },
    /// 延长目标身上所有同属性技能和击破持续伤害的剩余回合。
    ExtendDot {
        element: Element,
        turns: u32,
        target: Target,
    },
    /// 按倍率提前结算已有持续伤害，可限定属性。
    Detonate {
        ratio: f64,
        element: Option<Element>,
        target: Target,
    },
    /// 从目标的技能与击破持续伤害中等概率、不放回抽取至多 count 个状态，各结算一次。
    DetonateRandom { count: u32, target: Target },
    /// 退出击破并清空附属韧性。主韧性数值保持原值，仅状态切换时通知 BreakEnded。
    ExitBreakState { target: Target },
    /// 为目标设置一个隐藏弱点。首次同属性命中时公开，传入 None 清除。
    SetHiddenWeakness {
        target: Target,
        element: Option<Element>,
    },
    /// 只重置主韧性数值。每次接受重置后通知 ToughnessRecovered。
    ResetToughness {
        target: Target,
        value: ToughnessReset,
        /// 当前韧性为零时跳过重置。
        forbid_when_empty: bool,
        /// 忽略作用在目标上的队伍锁韧。
        skip_team_lock: bool,
    },
    /// 按单条韧性上限的比例扣减当前值，供重置监听使用，不触发攻击或击破。
    ReduceToughnessRatio { target: Target, ratio: Expression },
    /// 将剩余主韧性条数恢复到装配值，保留当前韧性数值。
    ResetToughnessBars { target: Target },
    /// 直接进入击破，跳过剩余主韧性条，不附加属性伤害。可显式忽略锁韧。
    TriggerBreak { target: Target, ignore_lock: bool },
    /// 扣除韧性，降至零时触发击破事件。
    Toughness {
        /// 按所属效果解释的数值或变化量。
        amount: f64,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 逐目标计算原始扣韧量，跳过弱点和效率判定。耗尽时保留击破事件。
    DynamicToughness { amount: Expression, target: Target },
    /// 按属性逐目标削韧。最后一条主韧性耗尽时进入击破并派发击破事件。
    ///
    /// 4.8 纯削韧的模拟约定省略命中、伤害、属性异常和超击破，具体适用条件待核。
    /// 按弱点判定时须登记自然弱点，空列表表示没有自然弱点。需要属性击破伤害时使用
    /// [`Self::DynamicElementalToughness`]，无属性的原始扣韧使用 [`Self::DynamicToughness`]。
    ElementalToughnessOnly {
        /// 逐目标计算的非负基础量，单位与目标韧性相同。
        amount: Expression,
        /// 在遍历目标前解析一次。读取单位属性时需提供已绑定的单体和战斗身份。
        element: DamageElement,
        /// 未匹配弱点时保留的比例，取 0 到 1，与来源状态取较高值。
        ignore_weakness: f64,
        /// `Some` 与来源的弱点击破效率加算，`Some(0.)` 沿用来源效率，`None` 跳过效率。
        efficiency: Option<f64>,
        /// 本段的削韧对象，计算基础量时逐个绑定为 [`Target::ContextTarget`]。
        target: Target,
    },
    /// 逐目标按当前韧性状态结算指定倍率的击破伤害，削韧由单独的效果决定。
    AdditionalBreakDamage {
        element: Element,
        ratio: Expression,
        break_damage: BreakDamage,
        target: Target,
    },
    /// 由施放者选择目标并逐人读取倍率，按指定出手者和面板结算额外击破伤害。
    /// 两个来源均须绑定存活单体，在伤害预览后再次复查。目标的韧性与击破状态保持原值。
    AdditionalBreakDamageBy {
        /// 伤害事件与来源限定的易伤按此单位判断。
        attacker: Target,
        /// 击破特攻、穿透、增伤和逐击加成取自此单位。
        panel: Target,
        element: Element,
        ratio: Expression,
        break_damage: BreakDamage,
        target: Target,
    },
    /// 每段按目标计算基础削韧量，再结算弱点、效率及击破。
    DynamicElementalToughness {
        amount: Expression,
        hits: u8,
        element: Element,
        #[cfg_attr(feature = "diagnostics", serde(default))]
        ignore_weakness: f64,
        #[cfg_attr(feature = "diagnostics", serde(default))]
        efficiency: f64,
        #[cfg_attr(
            feature = "diagnostics",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        super_break: Option<f64>,
        break_damage: BreakDamage,
        target: Target,
    },
    /// 逐目标施加固定属性削韧，不受弱点击破效率影响。
    /// 施放者选择目标，单体来源 source 提供削韧表达式的属性、击破归属及超击破状态。
    /// amount 使用与目标韧性相同的单位，ContextTarget 绑定本次接收者。
    FixedElementalToughness {
        source: Target,
        amount: Expression,
        element: Element,
        /// 非对应弱点时保留的削韧比例，1 表示强制全额削韧。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        ignore_weakness: f64,
        break_damage: BreakDamage,
        target: Target,
    },
    /// 逐目标检查弱点，按基础削韧量和当前效率结算。
    ElementalToughness {
        amount: f64,
        element: Element,
        /// 仅在弱点不匹配时使用，0 表示要求匹配，1 表示全额。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        ignore_weakness: f64,
        /// 此次动作额外的弱点击破效率，和来源状态加算。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        efficiency: f64,
        /// 本段独立超击破倍率，0.5 表示 50%。通常要求已击破，结界可允许提前转化。
        #[cfg_attr(
            feature = "diagnostics",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        super_break: Option<f64>,
        break_damage: BreakDamage,
        target: Target,
    },
    /// 已组装的虚数削韧。目标韧性归零时结算一次虚数弱点击破伤害。
    ImaginaryToughness {
        /// 本次削韧量。
        amount: f64,
        /// 此效果的虚数击破伤害参数。
        break_damage: ImaginaryBreakDamage,
        /// 本次削韧的目标选择器。
        target: Target,
    },
    /// 将战技声明为当前回合内的准备输入。放在效果列表首位，按次选择目标、付款并执行后续效果。
    /// 结算后复查原施放者与回合资格，符合条件时继续选招。次数按本回合的准备输入单独累计，
    /// 施放和动作复制事件留给最终动作。
    /// 这类战技的回能和回点由效果给出，动作自身的两项收益均填零。
    PrepareSkill {
        /// 每个自然或额外回合可以选择本输入的次数，至少一次。免耗和返还战技点均占用次数。
        max_uses_per_turn: u8,
        /// 为真时，战技免耗也按原价通知战技点消耗监听。实际余额仍按实付值扣除。
        count_free_sp: bool,
    },
    /// 完成本次动作和插队后，在当前自然或额外回合重新选招。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ContinueTurn,
    /// 登记后续终结技、额外回合、额外战技、追击或插入效果。
    /// 请求按 [`RequestKind`] 在执行者当前动作表中筛选同名动作。入队后保留选中的槽位，
    /// 执行前复查权限、费用和目标。换表时撤销旧表的预选，未选招的额外回合使用新表。
    /// 纯效果的申请示例见 [`Self::request_insert_effects`]。
    Request {
        /// 决定走回合队列还是能力队列的请求类别。
        kind: RequestKind,
        /// 填写动作标识。仅 [`RequestKind::ExtraTurn`] 可以填 `None`，在回合开始后选招。
        /// 具名请求找不到相应种类时返回错误。动作效果中给本人预选的终结技、额外回合和追击
        /// 在建场时检查名称和种类。额外战技、纯效果和由事件或选人决定执行者的请求在执行时检查。
        action: Option<String>,
        /// 一般用于选择执行者。纯效果和额外战技由本人执行，前者用此字段选择一个主目标，
        /// 后者用 [`Target::SelfUnit`] 或 [`Target::ContextTarget`] 指定选人方式。
        target: Target,
    },
    /// 本人施放对敌额外战技的副本时，再申请一次同一战技，优先攻击当前主目标。
    /// 每个副本限一次。再次申请的战技仍可被复制，其副本不能继续申请。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    RequestExtraSkillFromCopy,
    /// 申请本人一个到时再选招的额外回合。优先级仅属于这次请求。
    /// 同一角色从连击、交权等来源取得的其他回合各自排队。
    RequestExtraTurn { priority: InsertActionPriority },
    /// 申请本人可选招的额外回合。出队时若施放者仍存活但无法行动或没有可选敌人，
    /// 改为给本人叠加一层指定状态。后续何时消耗状态并补发回合由内容层决定。
    RequestExtraTurnOrSave {
        /// 本次申请使用的插队优先级。
        priority: InsertActionPriority,
        /// 已登记的待补回合状态，叠层上限由其定义控制。
        modifier: String,
    },
    /// 为指定队员申请额外回合。临时资源在该回合开始时发放，结束时回收。
    RequestElationTurn {
        /// 执行额外回合的队员。
        target: Target,
        /// 本次申请的插队优先级。
        priority: InsertActionPriority,
        /// 临时资源额度和升格后的保留比例。
        bonus: ElationTurnBonus,
    },
    /// 将目标按实际结算顺序登记到本人指定的有序监听。省略目标时直接申请复查。
    RequestOrdered {
        action: String,
        target: Option<Target>,
    },
    /// 清空本人的指定有序监听及其等待请求，不影响其他动作。
    CancelOrdered { action: String },
    /// 申请免费追加本人的群体战技。传统召唤物使用主人的战技。
    /// 动作名须唯一，战技能量费用为零，且无需绑定主目标。可用直接攻击、[`Self::AdditionalDamage`]、
    /// [`Self::AdditionalDamageBy`] 或 [`Self::DerivedDamage`] 覆盖全部普通敌人。
    /// 顶层给 [`Target::AllAllies`] 或 [`Target::TeamAuraRecipients`] 施加状态也符合范围要求。
    /// 单凭 [`Action::target_pattern`] 返回群体无法确定资格，例如仅有全体 [`Self::TrueDamage`] 时会被拒绝。
    RequestAreaSkill { action: String },
    /// 本人同名追击最多保留一个待执行请求。
    RequestUniqueFollowUp {
        action: String,
        /// 继承队友攻击的主目标，失效时随机选敌。默认在出队时按原策略选敌。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        inherit_primary: bool,
    },
    /// 主人请求指定忆灵追击，或该忆灵请求主人追击。执行者在出队时选择主目标。
    RequestLinkedFollowUp { memosprite: UnitId, action: String },
    /// 队友攻击敌人后，本人追击该次攻击的主目标；出队时没有可用主目标则随机选敌。
    /// 分组追击继承本组最后命中的主目标，完整攻击追击继承已命中的起始主目标。
    RequestFollowUpOnAllyAttack { action: String },
    /// 本人完整攻击命中后继承其主目标追击，出队时目标失效则随机改选。
    RequestFollowUpOnOwnAttack { action: String },
    /// 前台受击收尾时由后台角色登记对攻击者的反击。
    RequestCounterOnAllyAttacked {
        action: String,
        on_invalid: CounterFallback,
        /// 仅新请求成功入队后执行，可在下一次独立攻击前扣除充能。
        #[cfg_attr(
            feature = "diagnostics",
            serde(default, skip_serializing_if = "Vec::is_empty")
        )]
        on_queued: Vec<Effect>,
    },
    /// 前台目标受击收尾时由前台角色反击，包括本人受击。
    RequestFrontCounterOnAllyAttacked {
        action: String,
        on_invalid: CounterFallback,
        /// 仅新请求成功入队后执行。
        #[cfg_attr(
            feature = "diagnostics",
            serde(default, skip_serializing_if = "Vec::is_empty")
        )]
        on_queued: Vec<Effect>,
    },
    /// 登记一次有主目标的追击。出队时若没有可用的指定目标，随机选择敌人。
    RequestReactiveFollowUp {
        /// 施放者已登记的追击动作。
        action: String,
        /// 优先攻击当前事件的来源。关闭时直接随机选敌。
        prefer_source: bool,
    },
    /// 在 `AfterBeingAttacked` 中申请对实际攻击者发动追击。
    RequestCounter {
        /// 受击者动作表中以绑定主目标命中的追击标识。
        action: String,
    },
    /// 在本人永久退场的反应中申请免费追击。
    RequestDeathRattle {
        /// 退场者动作表中的免费追击标识。
        action: String,
    },
    /// 本人永久退场时申请无主目标的免费追击。由动作自行选择范围，允许同阵营击杀。
    RequestUntargetedDeathRattle {
        /// 退场者动作表中的免费追击标识。
        action: String,
    },
    /// 将主人和召唤物的行动距离置零，保留下回合的提前量。
    /// 同组按主人、传统召唤物、忆灵排列。主人正在行动时，由首条可提前的召唤轴领队。
    /// 直接选中且随主人就绪的忆灵只排一次。
    AdvanceWithSummons {
        /// 选择主人，单独选中忆灵时仅调整该忆灵。
        target: Target,
        /// 按声明编号排除主人及其召唤物，也可以单独排除一只忆灵。
        excluded: Vec<UnitId>,
        /// 整批排定后，按选人顺序给直接选中且自然轴成功就绪的单位施加一层状态。
        /// 重复入选逐次处理，沿用各次选人的序号。每次施加前复查接收者是否存活。
        after: Option<String>,
    },
    /// 按角色选择一组行动条，立即调整剩余距离。
    AdvanceAxes {
        /// 标准距离的比例，负数表示延后。
        fraction: f64,
        /// 选择行动条所属角色。
        target: Target,
        /// 调整范围。
        scope: AxisScope,
    },
    /// 立即调整当前剩余行动距离。直接群体提前，或在 [`Self::WithTargets`]、
    /// [`Self::WithFilteredTargets`] 内对 [`Target::ContextTarget`] 单独执行本效果时，整份名单作为一批。
    /// 重复入选每次都调整距离。到零的轴按首次调整前的排期排序，每条轴入队一次。
    /// 选区内有多项子效果时，逐人按声明顺序执行。
    Advance {
        /// 以标准行动距离为基数的提前比例，负值表示延后。
        fraction: f64,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 数值条件采用的比较运算。
pub enum Comparison {
    /// 两侧数值相等。
    Equal,
    /// 两侧数值不相等。
    NotEqual,
    /// 左侧大于右侧。
    Greater,
    /// 左侧大于或等于右侧。
    GreaterEqual,
    /// 左侧小于右侧。
    Less,
    /// 左侧小于或等于右侧。
    LessEqual,
}

impl Comparison {
    pub(crate) fn test(self, left: f64, right: f64) -> bool {
        match self {
            Self::Equal => left == right,
            Self::NotEqual => left != right,
            Self::Less => left < right,
            Self::LessEqual => left <= right,
            Self::Greater => left > right,
            Self::GreaterEqual => left >= right,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)
)]
/// 使用当前动作、命中上下文和变量判断的条件树。
///
/// 在 [`Effect::Conditional`] 执行到该条件时求值。筛选完整技能用 [`Self::ActionKind`]，
/// 筛选伤害事件里的单次命中用 [`Self::HitAttackType`]。需要事件来源或受击名单时，
/// 将判断放到提供这些信息的监听器内。[`Self::All`] 和 [`Self::Any`] 只求值到结果确定为止，
/// 已执行的表达式报错时会中断判断。
///
/// # 示例
///
/// 首波普攻在仍有可选敌人时回能。用取反条件排除第二波及以后的波次。
///
/// ```
/// use battle_core::{engine::simulate, model::*};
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
/// scene.allies[0].actions[0].effects = vec![Effect::Conditional {
///     condition: Condition::All { conditions: vec![
///         Condition::ActionKind { kind: ActionKind::Basic },
///         Condition::HasSelectableEnemy,
///         Condition::Not { condition: Box::new(Condition::AfterFirstWave) },
///     ] },
///     then_effects: vec![Effect::Energy { amount: 15., target: Target::SelfUnit }],
///     else_effects: vec![],
/// }];
/// let result = simulate(&scene, 7).unwrap();
/// assert_eq!(result.units.iter().find(|u| u.id == battle_core::model::UnitId(0)).unwrap().energy, 15.);
/// ```
pub enum Condition {
    /// 在逐笔回调中检查当前记录的结算状态。
    OutcomeIs { status: crate::model::EffectStatus },
    /// 在逐笔或完成分支中检查操作开始时的执行者是否仍以原生命和出场身份存活。
    /// 已提交的回执保持有效。需要执行者延续的后续效果应在执行前检查此条件。
    OutcomeSourceCurrent,
    /// 目标是当前持有者的忆灵。
    OwnedSprite { target: Target },
    /// 目标是任意在场忆灵。
    IsSprite { target: Target },
    /// 检查单个绑定实例当前的生命状态。缺少事件单位、尚未入场或暂离时均不匹配。
    /// 群体选择器或选区外的 [`Target::ContextTarget`] 会报错。按实例比较可组合
    /// [`Self::Compare`] 与 [`Expression::Instance`]，先检查状态再读取编号。
    TargetLife {
        /// 绑定别名沿用各自的解析规则，如 [`Target::OwnedMemosprite`] 只返回当前存活忆灵。
        target: Target,
        /// 本次判断要求的状态。
        state: UnitLifeState,
    },
    /// 两个绑定目标是同一个存活单位。独立轴没有单位实例时返回假。
    SameUnit { left: Target, right: Target },
    /// 两个绑定的存活单位具有 [`Mechanics::enemy_reserves`] 登记的直接召唤关系。
    /// 重召实例沿用原声明。可配合 [`Effect::WithFilteredTargets`] 逐个筛选部下。
    EnemySummonedBy {
        /// 被召唤的敌人。
        summon: Target,
        /// 直接召唤者。
        summoner: Target,
    },
    /// 目标是已登记的阵容角色。
    IsCharacter { target: Target },
    /// 匹配规则角色编号。
    CharacterIs { target: Target, character: u32 },
    /// 将目标战斗事件的配置编号与当前执行者上下文中的表达式精确比较。
    ///
    /// [`BattleEvent::BeforeSkillUse`] 和 [`BattleEvent::ActionEnd`] 用 [`Target::EventSource`]
    /// 查询实际施放的具名事件，含传统召唤物、独立排期和开场事件。按实例限制另用
    /// [`Trigger::subject`]。普通单位、无来源或未登记编号时返回假，跳过表达式。
    /// 有编号时透传求值错误，有限小数按原值比较。
    BattleEventId {
        /// 单体绑定。召唤轴自身用 [`Target::SelfUnit`]，完整动作的施放者用 [`Target::ActionCaster`]。
        target: Target,
        /// 固定编号使用 [`Expression::Constant`]，变量等表达式每次检查时重新求值。
        id: Expression,
    },
    /// 匹配绑定单位当前战斗身份的命途。未登记命途时不匹配。
    PathIs { target: Target, path: BattlePath },
    /// 阵容中存在另一名同命途队员。
    SharesPath { target: Target },
    /// 登记的开战者。
    IsOpener { target: Target },
    /// 当前来源的战斗属性。
    CombatElement { target: Target, element: Element },
    /// 目标持有与效果来源战斗属性相同的弱点。
    MatchesSourceWeakness { target: Target },
    /// 当前动作的主要施放对象类型。
    Audience { audience: SkillAudience },
    /// 当前动作是场景确认的强化普攻。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EnhancedBasic,
    /// 单个绑定目标拥有存活忆灵或在场传统召唤轴。直接选中忆灵时也成立。
    HasSummon { target: Target },
    /// 除当前回合外，没有其他已到达行动点的敌方行动轴。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    NoReadyEnemy,
    /// 监听者是已绑定的友方主目标，或在直接辅助选区中有机会入选。
    /// 施放前按当前阵列和分数判断，保留并列及随机候选，实际执行效果时才抽取。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    SkillTargetsSelf,
    /// 敌方行动暂停时成立。轮次是否暂停由 [Self::CycleCountdownSuspended] 判断。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EnemyTimelineSuspended,
    /// 轮次自然推进暂停时成立。检查两项同时暂停可用 [Self::All] 组合两个条件。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    CycleCountdownSuspended,
    /// 当前回合持有者与判断者同阵营。额外回合优先于被打断的自然回合，
    /// 召唤物按主人判断，回合之间为假。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    CurrentActorInTeam,
    /// 当前回合内我方阵容角色实付的战技点达到指定值。插入动作计入所属回合，
    /// 嵌套额外回合单独累计，回合之间为假。
    TurnRosterSpentAtLeast {
        /// 最低实付点数，代付和免耗部分不计入。
        amount: u32,
    },
    /// 当前能量或战技点事件涉及监听者所在阵营的资源，包括对方引起的变动。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventResourceInTeam,
    /// 检查绑定单位在场景中的固定阵营。单位倒下后仍保留原阵营。
    /// 没有对应单位或绑定到独立开场事件时，两种阵营都返回假。
    OnBattleSide {
        /// 逐击时用 [Target::SelfUnit] 指实际攻击者，[Target::ContextTarget] 指受击者。
        target: Target,
        /// 与 [UnitResult::ally] 一致，玩家方填真，敌方填假。
        ally: bool,
    },
    /// 按当前阵列检查绑定的存活实例。独立敌方阵列分别计数，换位后重新读取。
    /// 缺席、生命归零、后援和界外均不匹配。重召后旧绑定仍指向原实例。
    /// 普通查询沿用已有绑定。传入群体目标或在逐目标范围外读取 [Target::ContextTarget] 时返回错误。
    AtTeamPosition {
        /// 单体绑定。筛选候选用 [Target::ContextTarget]，逐击绑定同 [Self::OnBattleSide]。
        target: Target,
        /// 场景固定阵营，玩家方填真，敌方填假，独立开场事件不属于任一侧。
        ally: bool,
        /// 仅在这排内比较，敌方阵列使用 [BattleRow::Front]。
        row: BattleRow,
        /// 按实际格或有序位置匹配。
        position: TeamPosition,
    },
    /// 同阵营单位，含自身和后台，排除独立战斗事件。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventSourceInTeam,
    /// 事件来自同阵营角色、忆灵或传统召唤物。传统召唤物按主人阵位判断。
    AlliedSource {
        // 传统召唤轴沿用主人阵位，忆灵按自身阵位检查。
        row: Option<BattleRow>,
    },
    /// 指定单位或其召唤主人持有当前监听者施加的状态时成立。
    OwnerHasModifier {
        // 召唤轴和忆灵按主人查询，来源限定为当前监听者。
        target: Target,
        id: String,
    },
    /// 事件来源为对方单位，排除独立战斗事件和没有单位来源的轴。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventSourceIsEnemy,
    /// 当前逐目标作用域的接收者是事件来源。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ContextTargetIsEventSource,
    /// 可选前台友方中至少一人的生命比例不高于阈值，包含忆灵。
    FrontHpAtMost { fraction: f64 },
    /// 仍有生命比例不高于阈值的前台友方，包含暂不可选者与忆灵。
    /// 用于保留待处理的治疗机会，实际选人仍须检查可选性。
    LivingFrontHpAtMost { fraction: f64 },
    /// 指定排是否存在满足生命比例条件的存活阵容角色。排除忆灵和独立战斗事件。
    /// 对照当前生命与生命上限乘以阈值，精确区分小于和小于等于。
    RosterHp {
        row: BattleRow,
        comparison: Comparison,
        fraction: f64,
        /// 间接治疗可显式纳入处于不可选状态但仍在原格的角色。
        include_unselectable: bool,
    },
    /// 按事件来源的实时阵位筛选，可限定为阵容角色。
    EventSourceOnRow { row: BattleRow, roster_only: bool },
    /// 事件目标与监听者同阵营，包含本人和忆灵。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventTargetInTeam,
    /// 事件目标是参战阵容中的角色，含正在结算致命伤的角色。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventTargetIsCharacter,
    /// 当前选人作用域里的目标属于参战阵容，排除忆灵和独立战斗事件。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ContextTargetIsCharacter,
    /// 当前正执行一个完整动作，包括其事件回调。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    InAction,
    /// 事件目标是精英或首领。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventTargetElite,
    /// 事件目标是首领。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventTargetBoss,
    /// 普通敌方单位，排除精英和首领。
    IsNormalEnemy { target: Target },
    /// 目标身上存在可解除的负面状态，含控制和击破。
    HasDispellableDebuff { target: Target },
    /// 目标持有负值的速度百分比或固定速度修饰器。
    Slowed { target: Target },
    /// 按事件实际受影响单位的实时阵位筛选，包含忆灵。
    EventTargetOnRow { row: BattleRow },
    /// 当前持有者具备发起追加攻击的权限。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    CanFollowUp,
    /// 角色存活、可行动且未受控制，独立于追加攻击权限。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    CanRescue,
    /// 事件来源是与监听者同阵营的其他单位，排除本人。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EventSourceIsTeammate,
    /// 本队角色、忆灵或其召唤物对敌方造成的伤害，包含真实伤害。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    TeamDamageToEnemy,
    /// 队友本次攻击命中过敌人，含在本次攻击中退场的目标。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AllyAttackHitEnemy,
    /// 完整攻击内至少一组命中过敌人，包含当前监听者自己的攻击。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    TeamAttackHitEnemy,
    /// 本次攻击至少一次命中计作追击，跨攻击组保留到完整收尾。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AttackIncludesFollowUp,
    /// 本次攻击的命中名单中至少有一个处于弱点击破状态的敌人。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AttackHitBrokenEnemy,
    /// 本次攻击的命中名单中至少有一个受到减防的敌人。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AttackHitDefenseDownEnemy,
    /// 当前命中属于追加攻击，包含同时视作追加攻击的其他动作。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    IncomingFollowUp,
    /// 当前自然回合由本单位名下的召唤物发起。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    OwnSummonTurn,
    /// 当前动作由我方忆灵或其他队员的传统召唤物施放。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    OtherAlliedSummonAction,
    /// 本组攻击命中过持有指定来源标记的目标。按命中时的状态判断，目标随后阵亡仍计入。
    GroupHitOwnedModifier { id: String, follow_up: bool },
    /// 敌方整次攻击命中了存活的前台目标，包含忆灵。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EnemyAttackHitFront,
    /// 敌方整次攻击命中过前台阵容角色，忆灵单独受击时不成立。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    EnemyAttackHitFrontCharacter,
    /// 当前收尾事件的实际命中名单包含监听者。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AttackHitSelf,
    /// 当前收尾的攻击由其他单位发起。传统召唤物按本次攻击记录的主人判断。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AttackFromOtherUnit,
    /// 检查本次结算的持续伤害属性，含引爆和击破持续伤害。
    DotElement { element: Element },
    /// 与 HasModifier 使用相同的目标范围，匹配任意来源的技能或击破持续伤害。
    HasDot { element: Element, target: Target },
    /// 直接检查事件目标携带的持续伤害，允许查询刚退场的目标。
    EventTargetHasDot { element: Element },
    /// 当前波次为第二波或之后。首领转阶段与敌人补位不会改变波次。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AfterFirstWave,
    /// 当前至少有一个可选敌人，排除等待转阶段和尚未补位的单位。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    HasSelectableEnemy,
    /// 敌方仍有存活单位，包含暂时不可选的敌人，排除零血等待转阶段者。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    HasLivingEnemy,
    /// 当前角色登记为欢愉命途参演者且已升格，可供常规动作、天赋和监听器查询。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ElationPromoted,
    /// 场景已安装阿哈时刻，可以接收笑点。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    HasAhaMoment,
    /// 判断者正以额外回合模式施放当前动作。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ExtraTurn,
    /// 判断者当前的好活当赏大于零。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    HasBanger,
    /// 单体目标已登记可独立触发的欢愉技。
    HasElationSkill { target: Target },
    /// 当前动作的绑定主目标就是条件持有者。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AbilityTargetIsSelf,
    /// 主目标是当前在场的忆灵。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AbilityTargetIsMemosprite,
    /// 当前动作是免除消耗的终结技。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    IsFreeUltimate,
    /// 本次施放者已有排队中的重放或替代额外回合。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    HasPendingReplay,
    /// 当前累计量足以支付同名在队追击和下一次追击。取消排队会释放对应额度。
    CanFundFollowUp {
        action: String,
        available: Expression,
        cost: u32,
    },
    /// 当前目标持有监听者施加的指定护盾。
    HasShield { target: Target, key: u32 },
    /// UnitAttacked 对应的首次受击前仍有监听者施加的指定护盾。
    AttackedWithShield { key: u32 },
    /// 当前护盾事件的来源内编号。
    ShieldKey { key: u32 },
    /// 当前 BuffApplied 或 DebuffApplied 事件写入了指定状态，含刷新及击破状态。
    AppliedModifier { id: String },
    /// 当前 BuffApplied 或 DebuffApplied 事件写入的状态属于此 ReplaceGroup 组。
    AppliedModifierGroup { group: u32 },
    /// 当前 ModifierRemoved 事件移除了指定状态。
    RemovedModifier { id: String },
    /// 当前 ModifierRemoved 事件移除了指定 ReplaceGroup 组中的状态。
    RemovedModifierGroup { group: u32 },
    /// 严格比较事件目标当前生命与生命上限的比例。
    EventHpBelow { fraction: f64 },
    /// 从当前事件的结算结果检查指定标记。
    EventFlag { flag: EventFlag },
    /// 检查绑定主目标当前的天然弱点与附加弱点。
    AbilityTargetHasWeakness {
        /// 判断时目标须具备的弱点属性。
        element: Element,
    },
    /// 检查逐目标作用域中当前目标的有效弱点。命中加成始终检查本击受击者。
    ContextTargetHasWeakness {
        /// 判断时目标须具备的弱点属性。
        element: Element,
    },
    /// 按来源检查绑定单体的弱点。用 [`Self::Not`] 对整个判断取反，读取错误会向上传递。
    /// 目标已倒下或未绑定时返回假。缺少逐目标作用域或传入群体选择器时报错。
    /// 逐击加成中的两个单位均限于攻击者和本击受击者。
    HasWeakness {
        /// 要检查的单位。筛选候选人时使用 [`Target::ContextTarget`]。
        target: Target,
        /// 固定元素或提供战斗属性的单位。
        element: WeaknessElement,
        /// 选择天然弱点或当前有效弱点。
        source: WeaknessSource,
    },
    /// 读取自身、主目标、当前目标或事件双方的实时弱点击破状态。
    ToughnessBroken { target: Target },
    /// 当前敌方人数低于指定容量且施放者有空闲预留位。
    CanSummonEnemy { capacity: usize },
    /// 与 [Effect::SummonEnemyAt] 共用编号和占位检查，另限制本次可容纳的在场人数。
    CanSummonEnemyAt { reserve: usize, capacity: usize },
    /// 查询单个目标的行动权限，包含存活与行动轴暂停检查。控制状态可另用 HasStatusKind 判断。
    CanAct { target: Target },
    /// 绑定目标的行动轴是否正持有自然回合。插入动作沿用被打断的轴。
    IsTurnOwner { target: Target },
    /// 查询单个存活目标的状态类别，包含不可驱散、击破和共享状态。负面类别包含控制。
    HasStatusKind { target: Target, kind: StatusKind },
    /// 本次前台攻击命中过持有指定状态的敌人，含此次攻击击倒的目标。
    FrontAttackHitModifier { id: String },
    /// 队友本次攻击曾命中持有指定状态的敌人，含后台、忆灵及队友召唤物。
    TeammateAttackHitModifier { id: String },
    /// 敌人当前血条已经归零，等待本次动作结束后转阶段，且仍持有指定状态。
    PhasingEnemyHasModifier { id: String },
    /// 指定组内存在本地状态。组号对应 [crate::modifiers::StackMode::ReplaceGroup]。
    HasModifierGroup { group: u32, target: Target },
    /// 指定单体仍持有本监听者施加的持续伤害，包括击破状态和死亡结算中的原目标。
    HasOwnDot { target: Target },
    /// 当前施放的是所属单位登记的助战技。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    AssistSkill,
    /// 单个绑定实例是否仍挂载指定能力。可用于插入请求的执行前复查。
    /// 未挂载或事件缺少该单位时返回假。
    HasAbility {
        /// 挂载时使用的能力名称。
        id: String,
        /// 查询持有者的运行实例。
        target: Target,
    },
    /// 检查目标是否持有指定状态。选取全体敌人时，任一可选敌人持有即成立。
    HasModifier {
        /// 所属对象的稳定标识。
        id: String,
        /// 执行时用于选取接收者的规则。
        target: Target,
    },
    /// 检查目标上的非共享状态是否由指定单位施加。零层实例仍算持有。
    /// 持有者沿用 [Self::HasModifier] 的选区。来源按原单位身份匹配，即使它已经倒下。
    /// 事件或动作没有对应单位时返回假。来源需要选人或在逐目标作用域外读取当前目标时返回错误。
    HasModifierFrom {
        /// 要查找的状态标识。
        id: String,
        /// 状态持有者，直接查询所选单位自身。
        target: Target,
        /// 已绑定的单个施加者。逐击加成中可用实际攻击者或受击者。
        source: Target,
    },
    /// 查询本次死亡的单位在 [`BattleEvent::Death`] 派发前持有的状态，含零层实例。
    ///
    /// 4.8 模拟约定在救援和转阶段判定之后、死亡事件计时和监听之前记录。
    /// 本次 Death、EnemyDefeated、Kill 和 DeathRattle 的直接回调共用记录。
    /// 其他事件、复活和排队执行的亡语动作中返回假。嵌套死亡结束后恢复外层记录。
    /// 要同时接受实时状态，用 [`Self::Any`] 组合 [`Self::HasModifier`] 或 [`Self::HasModifierFrom`]。
    HadModifierBeforeDeath {
        /// 要查找的状态标识。未登记的状态返回假。
        id: String,
        /// 绑定到本次死亡实例的单体，通常为 [`Target::EventTarget`]。
        target: Target,
        /// `None` 匹配任意来源，含共享镜像。`Some` 按施加者实例匹配非共享状态。
        /// 绑定缺失时返回假，选人规则或缺少作用域的 [`Target::ContextTarget`] 返回错误。
        source: Option<Target>,
    },
    /// 仅在 AfterBeingAttacked 中，当前目标的屏障实际抵挡了本组伤害时成立。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    TriggeredBlockDamage,
    /// 当前事件关联的待结算或已结算伤害带有 [Effect::WithDamageTag] 指定的编号。
    /// 事件没有伤害记录或伤害没有标记时返回 false。
    DamageTag { tag: u32 },
    /// 检查当前事件所关联的命中类别。
    HitAttackType {
        /// 本次命中类别。
        attack_type: AttackType,
    },
    /// 对两侧表达式求值后按指定运算比较。
    Compare {
        /// 左侧表达式。
        left: Expression,
        /// 两侧数值使用的比较运算。
        comparison: Comparison,
        /// 右侧表达式。
        right: Expression,
    },
    /// 检查当前完整动作类别。
    ActionKind {
        /// 要匹配的完整动作类别。
        kind: ActionKind,
    },
    /// 匹配当前完整动作的 [Action::id]。可与目标及状态条件组合。
    /// 取施放时绑定的动作定义。没有正在执行的动作时返回假。
    ActionName {
        /// 精确匹配的动作名。
        name: String,
    },
    /// 当前动作由额外战技请求触发，完整动作类别仍为战技。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    ExtraSkill,
    /// 当前正在执行复制得到的动作。用于区分副本和随后执行的原动作。
    #[cfg_attr(feature = "diagnostics", serde(deserialize_with = "no_parameters"))]
    CopiedAction,
    /// 对单个条件取反。
    Not {
        /// 决定执行分支的条件。
        condition: Box<Condition>,
    },
    /// 按声明顺序检查，遇到假值即停止。空列表为真。
    All {
        /// 按顺序短路求值的条件列表。
        conditions: Vec<Condition>,
    },
    /// 按声明顺序检查，遇到真值即停止。空列表为假。
    Any {
        /// 按顺序短路求值的条件列表。
        conditions: Vec<Condition>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 完整动作的技能类别，参与选招与请求合法性判断。
pub enum ActionKind {
    /// 普通回合或额外回合可选择的普攻。
    Basic,
    /// 普通回合或额外回合可选择的战技。
    Skill,
    /// 进入插入回合时先支付费用的终结技。
    Ultimate,
    /// 在完整动作边界调度、直接执行的追击。
    FollowUp,
    /// 等待插入窗口的纯效果定义，无行动收支和施放事件。由 [Action::insert_effects] 构造。
    InsertEffects,
    /// 独立时刻调度的欢愉技。
    Elation,
}

impl ActionKind {
    pub(super) const TURN_ACTIONS: &'static [Self] = &[Self::Basic, Self::Skill];

    /// 普通回合与额外回合可直接选择的动作。
    pub(crate) fn is_turn_action(self) -> bool {
        Self::TURN_ACTIONS.contains(&self)
    }

    /// 普攻、战技和终结技共用主动施放的主目标限制。
    pub(crate) fn is_active(self) -> bool {
        self.is_turn_action() || self == Self::Ultimate
    }
}

/// 元素命中的最终伤害公式。攻击类型独立决定事件分类。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum FinalFormulaType {
    /// 常规攻击，可应用输出加成、暴击及目标承伤修正。
    #[default]
    Default,
    /// 基础量直接进入阻挡、分摊和护盾结算。
    ByBaseDamage,
    /// 仅应用防御、抗性、易伤、减伤和韧性修正。
    ByPureDamage,
}

/// 单次命中的分类。一个完整动作可以包含多种命中，动作类别见 [`ActionKind`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AttackType {
    /// 普通直接命中。
    Direct,
    /// 技能内部标记的追加命中。
    Pursued,
    /// 由战斗事件插入的命中。
    Insert,
    /// 按秘技分类的命中。
    Maze,
    /// 持续伤害。定时结算时不登记攻击受击者。
    Dot,
    /// 按终结技分类的命中。
    Ultimate,
    /// 使用已确定的伤害量，跳过常规伤害乘区。
    TrueDamage,
    /// 按欢愉伤害分类的命中。
    Elation,
}

/// 保留已组装虚数削韧的输入名称。
pub type ImaginaryBreakDamage = BreakDamage;

/// 场景提供的七属性击破基础参数。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct BreakDamage {
    /// 来源单位等级对应的正数击破系数。
    pub level_multiplier: f64,
    /// 组装后的非负击破特攻，`1.0` 表示 100%。
    pub break_effect: f64,
    /// 公式的正数 `StanceUnit`，与目标配置的最大韧性单位相同。
    pub stance_unit: f64,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 一次技能的费用、有序效果和完成收益。
///
/// 用 [`Self::target_pattern`] 查询技能范围，用 [`SkillAudience`] 表示施放对象。
/// 例如友方扩散的主目标是一名队友，子效果可同时作用于其邻位。
/// 要查看当前操作可提交的主目标，使用 [`crate::engine::BattleSession::legal_primary_targets`]。
/// 正常施放先结清费用，再派发 [`BattleEvent::ActionStart`]。完成攻击和动作收益结算后派发 [`BattleEvent::ActionEnd`]。
/// 要按动作名监听起止，见 [`Lifecycle`]。
///
/// # 示例
///
/// 例如，以下普攻命中两次，完成时回复一个战技点。
///
/// ```
/// use battle_core::model::{Action, ActionKind, Effect, Scale, Target};
///
/// let basic = Action {
///     id: "strike".into(), kind: ActionKind::Basic,
///     sp_cost: 0, sp_gain: 1, energy_cost: 0., energy_gain: 0.,
///     effects: vec![Effect::Damage {
///         scale: Scale::Attack, ratio: 0.5, flat: 0., hits: 2,
///         can_crit: true, target: Target::AbilityTarget,
///     }],
/// };
/// assert_eq!(basic.sp_gain, 1);
/// assert_eq!(basic.effects.len(), 1);
/// ```
pub struct Action {
    /// 执行者动作表中的标识。纯插入效果的标识须非空白，且与同表所有其他动作区分。
    pub id: String,
    /// 完整动作的技能类别。
    pub kind: ActionKind,
    /// 动作开始前扣除的战技点。
    pub sp_cost: u8,
    /// 动作完成且执行者存活时获得的战技点。
    pub sp_gain: u8,
    /// 动作开始前扣除的能量。
    pub energy_cost: f64,
    /// 动作完成且执行者存活时的常规回能基础量。
    pub energy_gain: f64,
    /// 依次执行的子效果。
    pub effects: Vec<Effect>,
}

impl Action {
    /// 创建一项在完整动作之间结算的纯插入能力。
    ///
    /// 将返回值加入执行者的 [`Unit::actions`]，再用 [`Effect::request_insert_effects`]
    /// 或持续监听申请。插入能力沿用申请绑定的 [`Target::AbilityTarget`]，依次执行
    /// `effects`，保留原动作计数。需要改变资源时将变化写入效果列表。
    ///
    /// # 示例
    ///
    /// ```
    /// use battle_core::model::{Action, ActionKind, Effect, Target};
    ///
    /// let supply = Action::insert_effects("supply", vec![
    ///     Effect::Energy { amount: 10., target: Target::AbilityTarget },
    /// ]);
    /// assert_eq!(supply.kind, ActionKind::InsertEffects);
    /// assert_eq!((supply.sp_cost, supply.sp_gain), (0, 0));
    /// assert_eq!((supply.energy_cost, supply.energy_gain), (0., 0.));
    /// ```
    ///
    /// # 校验时机
    ///
    /// 构造时原样保存标识和效果列表。建场时检查标识是否为空白、是否与同一动作表中的
    /// 其他条目重名，以及战技点和能量的四项收支是否全为零。任一检查失败都会返回错误。
    pub fn insert_effects(id: impl Into<String>, effects: Vec<Effect>) -> Self {
        Self {
            id: id.into(),
            kind: ActionKind::InsertEffects,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects,
        }
    }

    /// 检查动作类型，且施放时没有战技点或能量收支。
    pub(crate) fn resource_free_as(&self, kind: ActionKind) -> bool {
        self.kind == kind
            && self.sp_cost == 0
            && self.sp_gain == 0
            && self.energy_cost == 0.
            && self.energy_gain == 0.
    }
    /// 纯插入效果使用具名的专用动作。
    pub(crate) fn valid_insert_effects(&self) -> bool {
        !self.id.trim().is_empty() && self.resource_free_as(ActionKind::InsertEffects)
    }

    pub(crate) fn next_target_segment(&self, from: usize) -> Option<usize> {
        if self.kind != ActionKind::Ultimate {
            return None;
        }
        self.effects[from..]
            .iter()
            .position(Effect::is_manual_segment)
            .map(|offset| from + offset)
    }
}

impl Effect {
    /// 构造以执行者本人为主目标的纯效果请求。
    ///
    /// `action` 填写本人动作表中 [`Action::insert_effects`] 创建的能力标识。
    /// 需要指定其他主目标时，使用 [`Self::Request`] 和 [`RequestKind::InsertEffects`]。
    ///
    /// # 执行顺序
    ///
    /// 1. 执行请求时先查动作表，再检查权限和目标。权限不足、没有目标或无法锁定时跳过。
    ///    同一执行者的同一能力在队列中只保留首份申请及其目标。成功入队后通知
    ///    [`BattleEvent::InsertEffectsQueued`]。
    /// 2. 在可调度的插入窗口按能力优先级处理，同级按入队顺序处理。出队时复查权限和绑定目标，
    ///    通过后通知 [`BattleEvent::InsertEffectsStart`]。开始监听执行完后再次检查。
    /// 3. 检查失败或开始监听撤销请求时通知 [`BattleEvent::InsertEffectsAbort`]。
    ///    通过检查后依次执行子效果，恢复外层目标，再通知 [`BattleEvent::InsertEffectsFinish`]。
    ///
    /// # 示例
    ///
    /// 普攻连续申请两次同一能力，随后将能量补至 100。动作结束后插入能力扣除一次 10 点能量。
    ///
    /// ```
    /// use battle_core::{engine::simulate, model::*};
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
    /// let actions = &mut scene.allies[0].actions;
    /// actions.push(Action::insert_effects("spend", vec![
    ///     Effect::Energy { amount: -10., target: Target::AbilityTarget },
    /// ]));
    /// actions[0].effects = vec![
    ///     Effect::request_insert_effects("spend"),
    ///     Effect::request_insert_effects("spend"),
    ///     Effect::Energy { amount: 100., target: Target::SelfUnit },
    /// ];
    /// let result = simulate(&scene, 7).unwrap();
    /// assert_eq!(result.actions, 1);
    /// assert_eq!(result.units.iter().find(|u| u.id == battle_core::model::UnitId(0)).unwrap().energy, 90.);
    ///
    /// scene.allies[0].actions[0].effects = vec![Effect::request_insert_effects("missing")];
    /// assert!(simulate(&scene, 7).unwrap_err().contains("unknown inserted effect action"));
    /// ```
    ///
    /// # 错误
    ///
    /// 构造请求时保存标识，执行到请求时才查找能力。标识不存在或指向普通动作会返回错误。
    /// 手写请求遗漏标识或实际选中多个目标也会报错。子效果执行出错时恢复外层目标并向上传递错误，
    /// 此前的结算可能已生效，且本次插入跳过完成和中止通知。修正配置后从原场景重新模拟。
    pub fn request_insert_effects(action: impl Into<String>) -> Self {
        Self::Request {
            kind: RequestKind::InsertEffects,
            action: Some(action.into()),
            target: Target::SelfUnit,
        }
    }
}

/// 主韧性写入方式。数值使用引擎韧性单位，逐目标计算，结果不超过单条上限。
///
/// ```
/// use battle_core::model::{Effect, Target, ToughnessReset};
/// let effects = [
///     Effect::ExitBreakState { target: Target::SelfUnit },
///     Effect::ResetToughness { target: Target::SelfUnit, value: ToughnessReset::Full,
///         forbid_when_empty: false, skip_team_lock: false },
/// ];
/// ```
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum ToughnessReset {
    /// 恢复到单条上限。
    Full,
    /// 直接写入指定值。
    Set(Expression),
    /// 在当前值上增加指定量。
    Add(Expression),
}
