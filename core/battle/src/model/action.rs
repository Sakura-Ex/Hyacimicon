//! 动作、效果树与条件的输入定义。
use super::*;

/// 仅在对应盾层有效时提供。控制抵抗按持盾者的自然回合计时。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ShieldBonuses {
    pub effect_res: f64,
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
/// 效果取得存活目标的规则及绑定时机。
pub enum Target {
    /// 主人当前在场的存活忆灵。
    OwnedMemosprite,
    /// 动作主目标当前在场的存活忆灵。施加状态时只选取这一次召唤的实例。
    AbilityTargetMemosprite,
    /// 当前忆灵所属的存活初始队员。
    MemospriteOwner,
    /// 事件的实际来源或受影响单位。无对应存活单位时选中集合为空。
    EventSource,
    EventTarget,
    /// 当前完整动作的施放者。连携攻击切换实际出手者时仍指向原实例。
    ActionCaster,
    /// The current target of a scoped effect sequence.
    ContextTarget,
    /// 动作开始时绑定主目标。未指定时在技能对应阵营中选生命比例最低者。
    AbilityTarget,
    /// 选择当前生命比例最低的存活敌人。
    EnemyLowestHp,
    /// 按嘲讽权重随机选择存活敌人。
    EnemyRandomTaunt,
    /// 等概率选择存活敌人。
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

impl Target {
    pub(crate) fn validate_segment_selector(self) -> Result<(), String> {
        match self {
            Self::EnemyLowestHp | Self::EnemyRandomUniform | Self::EnemyRandomTaunt => Ok(()),
            _ => Err("expected a single enemy selector for the next segment".into()),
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
    Stack,
    Replace,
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
    Current {
        ratio: f64,
    },
    Max {
        ratio: f64,
    },
    Amount {
        value: crate::expression::Expression,
    },
}

/// 弹射每段选取中心的规则。重复次数按本轮已选中的单位实例统计。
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
    /// 首段命中动作主目标，后续优先在本轮未选过的可选敌人中均匀抽取。
    PreferUnhit,
}

/// 代反击在出队时失去原攻击者后的目标处理方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum CounterFallback {
    Cancel,
    RandomEnemy,
}

/// Select regular living opponents for a scoped effect sequence.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EnemyTargetSelection {
    /// Visit every current opponent in battle order.
    All,
    /// Choose one current opponent with the existing uniform selector.
    RandomUniform,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)
)]
/// 按声明顺序执行的效果树，分支只携带各自所需参数。
pub enum Effect {
    /// 在 BeforeFrontCharacterDamage 中抵挡本次攻击对事件目标的伤害。
    GuardAttackTarget,
    /// 按本次伤害的来源与目标结算派生真实伤害。
    EventSourceTrueDamage {
        amount: crate::expression::Expression,
    },
    /// 将本人施加在退场目标上的状态转移给单个存活目标。
    TransferModifier {
        id: String,
        target: Target,
    },
    /// 按敌人强度、当前生命降序重排本人施加的层数。退场时将事件目标
    /// 的层数按同一优先级依次填入其余持有者，超过上限的部分继续转移。
    RedistributeModifier {
        id: String,
        from_exit: bool,
    },
    /// 濒死时先清除可驱散负面，再按自身生命上限治疗自己。
    PreventDeathHeal {
        fraction: f64,
    },
    /// 濒死拦截时先解除负面，再按救援者生命上限的比例和固定值治疗。
    PreventDeathByHealer {
        ratio: f64,
        flat: f64,
    },
    /// 濒死时先按自身生命上限治疗自己，再清除可驱散负面。治疗读取驱散前的受疗修正。
    PreventDeathHealBeforeDispel {
        fraction: f64,
    },
    /// 按施放者表达式结算已确定数值的追加真实伤害。
    TrueDamage {
        amount: crate::expression::Expression,
        target: Target,
    },
    /// 按结算前当前生命值造成真实伤害。
    FixedDamage {
        target: Target,
    },
    /// 对目标造成按其当前生命上限计算的真实伤害。
    MaxHpTrueDamage {
        ratio: f64,
        target: Target,
    },
    /// 启用同一主人指定动作的空闲召唤轴。立即行动或轴位已满时直接排队。
    DeploySingleUseSummon {
        action: String,
        immediate: bool,
    },
    /// 一次性召唤物的动作末尾标记。此类轴位初始待命，自身行动结束后退场。
    DismissSummon,
    /// 切换常驻召唤物在场状态，或令已在场的召唤物插入一次行动。
    ControlSummon {
        id: String,
        active: bool,
        immediate: bool,
    },
    #[cfg_attr(feature = "diagnostics", serde(rename = "wolf_box"))]
    PerformerArea {
        technique: bool,
    },
    #[cfg_attr(feature = "diagnostics", serde(rename = "wolf_barrage"))]
    PerformerSequence,
    /// 共享笑点。在万相期间同一余额按爽点使用。
    GainPunchlines {
        amount: f64,
    },
    /// 当前动作结束后以指定笑点发动额外时刻，保留共享余额和常规轴进度。
    ExtraMoment {
        punchlines: f64,
    },
    /// 将一批独立计时的好活当赏交给指定目标。
    GiveBanger {
        target: Target,
        amount: f64,
    },
    /// 以固定笑点插入目标的欢愉技。升格后指定星神时先强化施放者的欢愉技，
    /// 再由星神按指定比例均分前一动作的伤害。
    RequestElation {
        target: Target,
        punchlines: f64,
        promoted_multiplier: f64,
        promoted_share: f64,
    },
    /// 重放当前施放者的终结技。无法重放时改为请求额外回合。
    ReplayUltimateOrExtraTurn,
    /// 按自身或存活队友中最高的好活当赏结算欢愉附加伤害。
    ElationAdditionalDamage {
        element: crate::elements::Element,
        ratio: f64,
        target: Target,
        highest_banger: bool,
    },
    /// 将一段欢愉伤害的总倍率均分给当前可选敌人。
    SplitElationDamage {
        element: crate::elements::Element,
        ratio: f64,
    },
    GainBanger {
        amount: f64,
    },
    BoostMomentSpeed {
        amount: f64,
    },
    AdvanceMoment {
        fraction: f64,
    },
    /// 令使作为独立伤害来源，沿用所在追击的命中流程。
    EmanatorDamage {
        ratio: f64,
    },
    /// 按时刻基础量、倍率和实时欢愉度结算。
    ElationDamage {
        element: crate::elements::Element,
        ratio: f64,
        target: Target,
    },
    /// 快照本时刻我方非真实伤害，向存活敌人均分。
    SplitMomentDamage {
        ratio: f64,
    },
    /// 向施放者登记的联动规则发送角色定义的事件。
    Linked {
        event: LinkSignal,
    },
    /// 主人召唤指定忆灵。同名实例在场时保留其状态。
    SummonMemosprite {
        id: String,
    },
    /// 按继承后的生命上限比例召唤忆灵。比例在零到一之间且大于零，入场监听可读到该生命值。
    SummonMemospriteAtHp {
        id: String,
        fraction: f64,
    },
    /// 主人收回忆灵，或忆灵自行离场。
    DismissMemosprite {
        id: String,
    },
    /// 从闭区间等概率抽取一个整数，写入施放者的持久变量。
    RandomInteger {
        key: String,
        min: u32,
        max: u32,
    },
    /// 按施放者实时表达式进行一次固定概率判定，保留当前目标上下文。
    DynamicChance {
        probability: crate::expression::Expression,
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
    DispelLatest {
        kind: StatusKind,
        target: Target,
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

    /// A fresh invocation frame, removed on return even after a runtime error.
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
        /// 单位或临时作用域中的变量名。
        key: String,
        /// 要写入、计算或应用的数值。
        value: crate::expression::Expression,
    },
    /// 按关卡基础伤害结算的羁绊攻击。amount 已包含段权重和羁绊倍率。
    TraitDamage {
        element: crate::elements::Element,
        amount: f64,
        target: Target,
    },
    /// One sourced hit with explicit element panels; no implicit toughness effect.
    ElementalDamage {
        /// Source attribute read when this effect calculates its base amount.
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: crate::expression::Expression,
        /// 基础量的固定加值。
        flat: crate::expression::Expression,
        /// 本次伤害的固定或随机元素规则。
        element: crate::elements::DamageElement,
        /// 本次命中类别。
        attack_type: AttackType,
        /// 本次伤害是否抽取暴击。
        can_crit: bool,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 对当前选中的目标结算必暴的攻击力附伤。固定暴伤取代攻击者面板，保留目标的暴伤易伤。
    CriticalAdditionalDamage {
        /// 伤害属性。
        element: crate::elements::Element,
        /// 施加者当前攻击力的倍率。
        ratio: f64,
        /// 本次暴击的额外伤害比例。
        crit_damage: f64,
    },
    /// 附加一笔元素伤害，沿用父攻击快照，保持段号和受击名单。
    AdditionalDamage {
        /// 由当前选中的单位提供伤害面板并取得伤害归属，保留外层攻击的行动者。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        from_context: bool,
        /// 伤害基数使用的属性。
        scale: Scale,
        /// 基础属性的倍率。
        ratio: crate::expression::Expression,
        /// 基础量的固定加值。
        flat: crate::expression::Expression,
        /// 本次伤害的固定或随机元素规则。
        element: crate::elements::DamageElement,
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
    /// Source DamagePerformFinish boundary, distinct from completion of Action.
    AttackFinish,
    /// 同一段内逐目标结算伤害、削韧和状态。所有目标共用段号，结束时分派一次段结束事件。
    AttackSegment {
        effects: Vec<Effect>,
    },
    /// 独立跟踪受击者，进入时分派攻击开始，子效果结束时自动收尾。
    AttackInstance {
        effects: Vec<Effect>,
    },
    /// 主人或忆灵在自己的动作内让另一方立即发动一次独立攻击。
    LinkedAttackInstance {
        memosprite: String,
        effects: Vec<Effect>,
    },
    /// Count this source's matching hits as an additional type within the effects.
    WithAttackTypeAlias {
        /// Actual hit classification in the original skill definition.
        original: AttackType,
        /// Additional classification available to hit conditions.
        regarded_as: AttackType,
        /// Effects executed while the classification is active.
        effects: Vec<Effect>,
    },
    /// 按首次命中顺序遍历仍存活的不同目标。队友在 AfterAttack 中读取收尾时的名单。
    ForEachAttackTarget {
        /// Effects that read the current recipient through `ContextTarget`.
        effects: Vec<Effect>,
    },
    /// 固定候选列表，按顺序绑定 ContextTarget 并逐个执行。
    WithTargets {
        selection: TargetSelection,
        effects: Vec<Effect>,
    },
    /// 按敌方动态值最高者绑定 ContextTarget。终结技顶层 manual 段在执行前独占选敌。
    WithScoredEnemy {
        key: String,
        manual: bool,
        effects: Vec<Effect>,
    },
    /// Execute one effect sequence per selected opponent with the same context target.
    WithEnemyTargets {
        /// Select the current opponent or opponents once before running effects.
        selection: EnemyTargetSelection,
        /// Run in order for each selected opponent still alive when visited.
        effects: Vec<Effect>,
    },
    /// 先按发数有放回地均匀抽取敌人，再执行起手攻击，最后依次命中预选目标。
    /// 已失效的落点跳过，所有段与起手共用一次攻击。
    PreselectedVolley {
        /// 在起手前求值一次，允许 0 至 255 发。
        count: crate::expression::Expression,
        /// 即使发数为零也执行一次的起手效果。
        opening: Vec<Effect>,
        /// 每发以 ContextTarget 绑定原目标。
        effects: Vec<Effect>,
    },
    /// 弹射在入口求值一次，段数须为 1 至 255 的整数。固定段数使用常量表达式。
    DynamicBounce {
        hits: crate::expression::Expression,
        selection: BounceSelection,
        repeat_factor: f64,
        effects: Vec<Effect>,
    },
    /// 回合动作顶层的分段选敌点。手动提交新主目标，自动按指定选择器重选。
    SelectNextEnemy {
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
    /// 按定义施加或刷新属性状态。
    AddModifier {
        /// 所属对象的稳定标识。
        id: String,
        /// 本次施加或当前持有的状态层数。
        stacks: crate::expression::Expression,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 撤销当前施加者在各实体上留下的指定状态。按来源下标匹配，包含
    /// 不可选、已阵亡和暂时离场的持有者。其他来源、共享状态和独立召唤轴不受影响。
    /// 同一来源需要分别关闭多个效果时，应给它们分配不同的状态 ID。
    RevokeModifier {
        /// 撤销该来源下此 ID 的所有层数。
        id: String,
    },
    /// 按状态 ID 和来源范围移除状态。EventTarget 可以清理待转阶段的原事件目标。
    RemoveModifier {
        /// 所属对象的稳定标识。
        id: String,
        /// 为 true 时移除该 ID 的全部来源。
        from_any_source: bool,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 按当前条件选择一个效果分支。
    Conditional {
        /// 决定执行分支的条件。
        condition: Condition,
        /// 条件成立时依次执行的效果。
        then_effects: Vec<Effect>,
        /// 条件不成立时依次执行的效果。
        else_effects: Vec<Effect>,
    },
    /// 在循环入口求值次数，再依次执行循环体。
    Repeat {
        /// 循环入口求值一次的执行次数。
        count: crate::expression::Expression,
        /// 依次执行的子效果。
        effects: Vec<Effect>,
    },
    /// 创建或重设执行者的关联计时条。相同实例、相同键始终复用一个轴位。
    ///
    /// `remaining_av` 在执行效果时求值。正值从现在重新计时，零值取消且不触发到期。
    /// 续时可读取同名变量，加上延长量后再次设置。计时期间直接写该变量会报错。
    /// 速度只负责将 AV 换算成观测距离，召唤物拉条对计时条无效。
    ///
    /// 归零时派发 [BattleEvent::TimerExpired]。用 [Trigger] 的 `subject` 匹配主人，
    /// 用 `action` 匹配键名。此效果创建的计时条静默到期，保留已回答的插入窗口。
    SetTimer {
        /// 专用动态变量名，计时期间可读取剩余 AV。
        key: String,
        /// 在行动条上显示的固定速度。
        speed: f64,
        /// 每次从当前时刻重新计时，零表示取消。
        remaining_av: crate::expression::Expression,
    },
    /// 保留剩余路程，按新速度更新执行者的关联计时条及同名剩余行动值。
    /// 已取消或到期的计时条保持原状。
    SetTimerSpeed {
        /// 与 [Self::SetTimer] 使用同一名称。
        key: String,
        /// 在执行者的变量环境中计算的正数，包含当前全部加速层数。
        speed: crate::expression::Expression,
    },
    /// 将执行者本人的自然行动距离置零，包括先前累积的延后距离。
    /// 同刻行动沿用时间线顺序，当前已开始的回合照常收尾。
    ActImmediately,
    /// 将选中单位的自然行动距离直接置零，抵消全部延后。独立的召唤物轴和计时条保持原进度。
    /// 已经开始的回合照常收尾，同刻就绪的单位按时间线顺序行动。
    MakeTargetReady {
        /// 选择要立即行动的单位，跳过没有自然行动轴的目标。
        target: Target,
    },
    /// 以执行者自身为目标，在本人的变量环境中求值并写入已登记的局部槽位。
    /// 与按名称写入自身一样，暂离时跳过，零血待结算且本人是事件目标时仍可写入。
    SetLocalVariable {
        /// 执行者装配时分配的局部编号。
        id: crate::variables::VariableId,
        /// 写入前计算的数值，可读取该槽位的旧值。
        value: crate::expression::Expression,
    },
    /// 按接收者的变量环境计算并按名称写入持久变量。
    SetDynamicValue {
        /// 单位或临时作用域中的变量名。
        key: String,
        /// 要写入、计算或应用的数值。
        value: crate::expression::Expression,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 常规回能，基础量乘目标当前能量恢复效率。
    RegenerateEnergy {
        amount: crate::expression::Expression,
        target: Target,
    },
    /// 按点数增减每个存活目标的专属余额，结果限制在零至当前上限之间。
    /// 每个存活目标都须配置资源。绑定动态变量时，按限幅后的实际变化更新面板并触发奖励。
    UltimateResource {
        amount: crate::expression::Expression,
        target: Target,
    },
    /// 有专属资源时补至当前施放门槛，其余目标补满普通能量。
    /// 保留超额余额，施放仍须满足角色形态和状态限制。
    ActivateUltimate {
        target: Target,
    },
    /// 按执行者阵营增减共享战技点，表达式给出带符号的整数。
    SkillPoints {
        amount: crate::expression::Expression,
    },
    /// 恢复共享战技点，将超出当前上限的部分累加至施放者的储备。
    RecoverSkillPoints {
        /// 本次尝试恢复的点数。
        amount: u8,
        /// 角色组装时登记的储备变量名。
        reserve: String,
        /// 多次溢出合计可保留的点数。
        cap: u8,
    },
    /// 在同阵营参战角色的回合结束事件中逐点消耗储备，直至补满或用尽。
    RefillSkillPoints {
        /// 扣减监听者名下的储备变量。
        reserve: String,
    },
    /// 按执行者表达式计算固定能量变化。
    DynamicEnergy {
        /// 按所属效果解释的数值或变化量。
        amount: crate::expression::Expression,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 每段按目标重读来源属性、倍率和固定加值。
    DynamicDamage {
        scale: Scale,
        ratio: crate::expression::Expression,
        flat: crate::expression::Expression,
        hits: u8,
        can_crit: bool,
        target: Target,
    },
    /// 每段确定一次元素，再按各个目标计算该段伤害。
    DynamicElementalDamage {
        scale: Scale,
        ratio: crate::expression::Expression,
        flat: crate::expression::Expression,
        hits: u8,
        element: crate::elements::DamageElement,
        attack_type: AttackType,
        can_crit: bool,
        target: Target,
    },
    /// 使用固定基础量和命中次数执行直接伤害。
    Damage {
        /// Source attribute read once for the base amount shared by all hits.
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: f64,
        /// 基础量的固定加值。
        flat: f64,
        /// 采用同一基础量的命中次数。
        hits: u8,
        /// 本次伤害是否抽取暴击。
        can_crit: bool,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 在扣血或保命回调内将受影响者的生命提高至指定比例，不套用治疗加成。
    RestoreEventHp {
        fraction: f64,
    },
    /// 在扣血或保命回调内将受影响者的生命提高至指定点数，受可回复上限约束。
    RestoreEventHpPoints {
        amount: f64,
    },
    /// 临时实体在无法战斗前恢复生命并请求收尾。
    PreventFormDeath {
        heal_ratio: f64,
    },
    /// 清空目标在本场战斗中累计的实际损血。
    ResetHpLoss {
        target: Target,
    },
    /// 本人直接进入无法战斗，跳过代偿、濒死保命和死亡触发，保留系统复活。
    ForceDefeatSelf,
    /// 按生命上限比例设置生命。下降触发耗血，上升直接恢复。
    SetHpFraction {
        fraction: f64,
        target: Target,
    },
    /// 绕过护盾和伤害倍率，最低保留 minimum_hp 点。设为零时允许归零。
    ConsumeHp {
        cost: HpCost,
        minimum_hp: f64,
        target: Target,
    },
    /// 将在场忆灵的生命同步为指定正值。按可恢复上限截断，跳过耗血与治疗结算。
    SetMemospriteHp {
        amount: crate::expression::Expression,
        target: Target,
    },
    /// 按点数为在场的补给型忆灵恢复生命，仅触发生命变化，跳过治疗加成和治疗事件。
    SupplyMemospriteHp {
        amount: crate::expression::Expression,
        target: Target,
    },
    /// 以表达式计算基础治疗量，沿用常规治疗加成与溢出结算。
    DynamicHeal {
        amount: crate::expression::Expression,
        target: Target,
    },
    /// 计算治疗并限制到接受者生命上限。
    Heal {
        /// Source attribute read when this effect calculates its base amount.
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: f64,
        /// 基础量的固定加值。
        flat: f64,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 计算护盾并按容量和持续时间叠加。
    Shield {
        /// Source attribute read when this effect calculates its base amount.
        scale: Scale,
        /// 基础属性的倍率，动态版本按执行者变量求值。
        ratio: f64,
        /// 基础量的固定加值。
        flat: f64,
        /// 本效果允许叠加到的护盾上限。
        max_total: f64,
        /// 护盾经历持有者普通回合开始的计时次数。
        duration_turns: u16,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 按施加者与编号独立计时和封顶，表达式给出加成前的盾量。
    LayeredShield {
        key: u32,
        mode: ShieldMode,
        amount: crate::expression::Expression,
        /// 施加时求值的最终上限，含护盾量加成。
        max_total: crate::expression::Expression,
        duration_turns: u16,
        target: Target,
    },
    /// 增减目标能量并限制到合法资源范围。
    Energy {
        /// 按所属效果解释的数值或变化量。
        amount: f64,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 设置当前速度并保留行动距离。
    Speed {
        /// 要写入、计算或应用的数值。
        value: f64,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 将距离提前量累计到下次普通回合重排。
    AdvanceNext {
        /// 以标准行动距离为基数的提前比例，负值表示延后。
        fraction: f64,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 主动攻击造成持续伤害，记录攻击目标，保留持续伤害的事件分类。
    DotAttack {
        element: crate::elements::Element,
        ratio: f64,
        target: Target,
    },
    /// 立即结算一次攻击力倍率的持续伤害。
    InstantDot {
        element: crate::elements::Element,
        ratio: f64,
        target: Target,
    },
    /// 每次执行时重新读取施加者的攻击力倍率，随后对选中目标结算即时持续伤害。
    DynamicInstantDot {
        element: crate::elements::Element,
        ratio: crate::expression::Expression,
        target: Target,
    },
    /// 延长目标身上所有同属性技能和击破持续伤害的剩余回合。
    ExtendDot {
        element: crate::elements::Element,
        turns: u32,
        target: Target,
    },
    /// 按倍率提前结算已有持续伤害，可限定属性。
    Detonate {
        ratio: f64,
        element: Option<crate::elements::Element>,
        target: Target,
    },
    /// 从目标的技能与击破持续伤害中等概率、不放回抽取至多 count 个状态，各结算一次。
    DetonateRandom {
        count: u32,
        target: Target,
    },
    /// 扣除韧性，降至零时触发击破事件。
    Toughness {
        /// 按所属效果解释的数值或变化量。
        amount: f64,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 按目标计算本段基础削韧量。
    DynamicToughness {
        amount: crate::expression::Expression,
        target: Target,
    },
    /// 逐目标按当前韧性状态结算指定倍率的击破伤害，削韧由单独的效果决定。
    AdditionalBreakDamage {
        element: crate::elements::Element,
        ratio: crate::expression::Expression,
        break_damage: BreakDamage,
        target: Target,
    },
    /// 每段按目标计算基础削韧量，再结算弱点、效率及击破。
    DynamicElementalToughness {
        amount: crate::expression::Expression,
        hits: u8,
        element: crate::elements::Element,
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
        amount: crate::expression::Expression,
        element: crate::elements::Element,
        /// 非对应弱点时保留的削韧比例，1 表示强制全额削韧。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        ignore_weakness: f64,
        break_damage: BreakDamage,
        target: Target,
    },
    /// 逐目标检查弱点，按基础削韧量和当前效率结算。
    ElementalToughness {
        amount: f64,
        element: crate::elements::Element,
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
    /// 完成本次动作和插队后，在当前自然或额外回合重新选招。
    ContinueTurn,
    /// 登记后续终结技、额外回合、额外战技、追击或插入效果。
    /// InsertEffects 由本人执行，target 选择单个主目标，响应中用 AbilityTarget 读取。
    Request {
        /// 本对象的动作、请求或记录类别。
        kind: RequestKind,
        /// 可选动作标识或该执行者动作列表中的索引。
        action: Option<String>,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 申请本人一个到时再选招的额外回合。优先级仅属于这次请求。
    /// 同一角色从连击、交权等来源取得的其他回合各自排队。
    RequestExtraTurn {
        priority: InsertActionPriority,
    },
    /// 将目标按实际结算顺序登记到本人指定的有序监听。省略目标时直接申请复查。
    RequestOrdered {
        action: String,
        target: Option<Target>,
    },
    /// 清空本人的指定有序监听及其等待请求，不影响其他动作。
    CancelOrdered {
        action: String,
    },
    /// 免费追加本人的群体战技。传统召唤物使用主人的战技。
    RequestAreaSkill {
        action: String,
    },
    /// 本人同名追击最多保留一个待执行请求。
    RequestUniqueFollowUp {
        action: String,
        /// 继承队友攻击的主目标，失效时随机选敌。默认在出队时按原策略选敌。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        inherit_primary: bool,
    },
    /// 主人请求指定忆灵追击，或该忆灵请求主人追击。执行者在出队时选择主目标。
    RequestLinkedFollowUp {
        memosprite: String,
        action: String,
    },
    /// 队友攻击敌人后，本人追击该次攻击的主目标；出队时没有可用主目标则随机选敌。
    /// 分组追击继承本组最后命中的主目标，完整攻击追击继承已命中的起始主目标。
    RequestFollowUpOnAllyAttack {
        action: String,
    },
    /// 本人完整攻击命中后继承其主目标追击，出队时目标失效则随机改选。
    RequestFollowUpOnOwnAttack {
        action: String,
    },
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
    /// During AfterBeingAttacked, queue a follow-up targeting the actual attacker.
    RequestCounter {
        /// ID of the recipient's follow-up action with a bound primary hit.
        action: String,
    },
    /// Queue a free action from this unit's permanent-death reaction.
    RequestDeathRattle {
        /// ID of the deceased unit's free follow-up.
        action: String,
    },
    /// 主人立即行动，当前召唤物按原顺序紧随其后。保留下回合的提前量。
    AdvanceWithSummons {
        /// 选择主人，单独选中忆灵时仅调整该忆灵。
        target: Target,
        /// 由组装方按技能限制列出的免拉条实例，连同其召唤物一起跳过。
        excluded: Vec<String>,
        /// 拉条成功后给主目标附加一层指定状态。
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
    /// 立即调整当前剩余行动距离。
    Advance {
        /// 以标准行动距离为基数的提前比例，负值表示延后。
        fraction: f64,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
}

#[derive(Clone, Copy, Debug)]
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

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)
)]
/// 使用当前动作、命中上下文和变量判断的条件树。
pub enum Condition {
    /// 单个绑定目标拥有存活忆灵或在场传统召唤轴。直接选中忆灵时也成立。
    HasSummon {
        target: Target,
    },
    /// 除当前回合外，没有其他已到达行动点的敌方行动轴。
    NoReadyEnemy,
    /// 施放前已确定的友方主目标或直接群体辅助目标包含监听者。
    SkillTargetsSelf,
    /// 敌方行动暂停时成立。轮次是否暂停由 [Self::CycleCountdownSuspended] 判断。
    EnemyTimelineSuspended,
    /// 轮次自然推进暂停时成立。检查两项同时暂停可用 [Self::All] 组合两个条件。
    CycleCountdownSuspended,
    /// 当前回合持有者与判断者同阵营。额外回合优先于被打断的自然回合，
    /// 召唤物按主人判断，回合之间为假。
    CurrentActorInTeam,
    /// 当前回合内我方阵容角色实付的战技点达到指定值。插入动作计入所属回合，
    /// 嵌套额外回合单独累计，回合之间为假。
    TurnRosterSpentAtLeast {
        /// 最低实付点数，代付和免耗部分不计入。
        amount: u32,
    },
    /// 同阵营单位，含自身和后台，排除独立战斗事件。
    EventSourceInTeam,
    /// 事件来源为对方单位，排除独立战斗事件和没有单位来源的轴。
    EventSourceIsEnemy,
    /// 当前逐目标作用域的接收者是事件来源。
    ContextTargetIsEventSource,
    /// 可选前台友方中至少一人的生命比例不高于阈值，包含忆灵。
    FrontHpAtMost {
        fraction: f64,
    },
    /// 仍有生命比例不高于阈值的前台友方，包含暂不可选者与忆灵。
    /// 用于保留待处理的治疗机会，实际选人仍须检查可选性。
    LivingFrontHpAtMost {
        fraction: f64,
    },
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
    EventSourceOnRow {
        row: BattleRow,
        roster_only: bool,
    },
    /// 事件目标与监听者同阵营，包含本人和忆灵。
    EventTargetInTeam,
    /// 事件目标是参战阵容中的角色，含正在结算致命伤的角色。
    EventTargetIsCharacter,
    /// 当前选人作用域里的目标属于参战阵容，排除忆灵和独立战斗事件。
    ContextTargetIsCharacter,
    /// 当前正执行一个完整动作，包括其事件回调。
    InAction,
    /// 事件目标是精英或首领。
    EventTargetElite,
    /// 事件目标是首领。
    EventTargetBoss,
    /// 普通敌方单位，排除精英和首领。
    IsNormalEnemy {
        target: Target,
    },
    /// 目标身上存在可解除的负面状态，含控制和击破。
    HasDispellableDebuff {
        target: Target,
    },
    /// 按事件实际受影响单位的实时阵位筛选，包含忆灵。
    EventTargetOnRow {
        row: BattleRow,
    },
    /// 当前持有者具备发起追加攻击的权限。
    CanFollowUp,
    /// 角色存活、可行动且未受控制，独立于追加攻击权限。
    CanRescue,
    EventSourceIsTeammate,
    /// 本队角色、忆灵或其召唤物对敌方造成的伤害，包含真实伤害。
    TeamDamageToEnemy,
    /// 队友本次攻击命中过敌人，含在本次攻击中退场的目标。
    AllyAttackHitEnemy,
    /// 完整攻击内至少一组命中过敌人，包含当前监听者自己的攻击。
    TeamAttackHitEnemy,
    /// 本次攻击至少一次命中计作追击，跨攻击组保留到完整收尾。
    AttackIncludesFollowUp,
    /// 敌方整次攻击命中了存活的前台目标，包含忆灵。
    EnemyAttackHitFront,
    /// 敌方整次攻击命中过前台阵容角色，忆灵单独受击时不成立。
    EnemyAttackHitFrontCharacter,
    /// 当前收尾事件的实际命中名单包含监听者。
    AttackHitSelf,
    /// 检查本次结算的持续伤害属性，含引爆和击破持续伤害。
    DotElement {
        element: crate::elements::Element,
    },
    /// 与 HasModifier 使用相同的目标范围，匹配任意来源的技能或击破持续伤害。
    HasDot {
        element: crate::elements::Element,
        target: Target,
    },
    /// 直接检查事件目标携带的持续伤害，允许查询刚退场的目标。
    EventTargetHasDot {
        element: crate::elements::Element,
    },
    /// 当前波次为第二波或之后。首领转阶段与敌人补位不会改变波次。
    AfterFirstWave,
    /// 当前至少有一个可选敌人，排除等待转阶段和尚未补位的单位。
    HasSelectableEnemy,
    /// 敌方仍有存活单位，包含暂时不可选的敌人，排除零血等待转阶段者。
    HasLivingEnemy,
    /// 当前角色登记为欢愉命途参演者且已升格，可供常规动作、天赋和监听器查询。
    ElationPromoted,
    /// 场景已安装阿哈时刻，可以接收笑点。
    HasAhaMoment,
    ExtraTurn,
    HasBanger,
    /// 单体目标已登记可独立触发的欢愉技。
    HasElationSkill {
        target: Target,
    },
    /// 当前动作的绑定主目标就是条件持有者。
    AbilityTargetIsSelf,
    /// 主目标是当前在场的忆灵。
    AbilityTargetIsMemosprite,
    /// 当前动作是免除消耗的终结技。
    IsFreeUltimate,
    /// 本次施放者已有排队中的重放或替代额外回合。
    HasPendingReplay,
    /// 当前累计量足以支付同名在队追击和下一次追击。取消排队会释放对应额度。
    CanFundFollowUp {
        action: String,
        available: crate::expression::Expression,
        cost: u32,
    },
    /// 当前目标持有监听者施加的指定护盾。
    HasShield {
        target: Target,
        key: u32,
    },
    /// UnitAttacked 对应的首次受击前仍有监听者施加的指定护盾。
    AttackedWithShield {
        key: u32,
    },
    /// 当前护盾事件的来源内编号。
    ShieldKey {
        key: u32,
    },
    /// 严格比较事件目标当前生命与生命上限的比例。
    EventHpBelow {
        fraction: f64,
    },
    EventFlag {
        flag: EventFlag,
    },
    /// Check the current natural and attached weaknesses of the bound primary target.
    AbilityTargetHasWeakness {
        /// Element that must be present on the target when the condition executes.
        element: crate::elements::Element,
    },
    /// Check the active weaknesses of the current scoped target.
    ContextTargetHasWeakness {
        /// Element that must be present when the condition executes.
        element: crate::elements::Element,
    },
    /// 读取自身、主目标、当前目标或事件双方的实时弱点击破状态。
    ToughnessBroken {
        target: Target,
    },
    /// 本次前台攻击命中过持有指定状态的敌人，含此次攻击击倒的目标。
    FrontAttackHitModifier {
        id: String,
    },
    /// 队友本次攻击曾命中持有指定状态的敌人，含后台、忆灵及队友召唤物。
    TeammateAttackHitModifier {
        id: String,
    },
    /// 敌人当前血条已经归零，等待本次动作结束后转阶段，且仍持有指定状态。
    PhasingEnemyHasModifier {
        id: String,
    },
    /// Check one modifier ID on self, the primary or scoped target, or any enemy.
    HasModifier {
        /// 所属对象的稳定标识。
        id: String,
        /// 效果目标选择器或记录中的目标 ID。
        target: Target,
    },
    /// 检查当前事件所关联的命中类别。
    HitAttackType {
        /// 本次命中类别。
        attack_type: AttackType,
    },
    /// 对两侧表达式求值后按指定运算比较。
    Compare {
        /// 左侧表达式。
        left: crate::expression::Expression,
        /// 两侧数值使用的比较运算。
        comparison: Comparison,
        /// 右侧表达式。
        right: crate::expression::Expression,
    },
    /// 检查当前完整动作类别。
    ActionKind {
        /// 本对象的动作、请求或记录类别。
        kind: ActionKind,
    },
    /// 当前动作由额外战技请求触发，完整动作类别仍为战技。
    ExtraSkill,
    /// 对单个条件取反。
    Not {
        /// 决定执行分支的条件。
        condition: Box<Condition>,
    },
    /// 所有子条件都成立，按顺序短路求值。
    All {
        /// 按顺序短路求值的条件列表。
        conditions: Vec<Condition>,
    },
    /// 任一子条件成立，按顺序短路求值。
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
    /// 入插入 Turn 时先付费的终结技。
    Ultimate,
    /// 在完整动作边界调度、直接执行的追击。
    FollowUp,
    /// 等待插入窗口的纯效果定义，无行动收支和施放事件。由 [Action::insert_effects] 构造。
    InsertEffects,
    /// 独立时刻调度的欢愉技。
    Elation,
}

/// Hit classification is independent of the enclosing skill/action kind.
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
    /// A hit classified by the source as a Technique (`Maze`).
    Maze,
    /// Periodic damage. A tick does not register an attack recipient.
    Dot,
    /// A hit with the Ultimate classification (`Ultra` in raw configuration).
    Ultimate,
    /// A resolved amount that bypasses the normal damage multipliers.
    TrueDamage,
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
pub struct Action {
    /// 所属对象的稳定标识。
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
    /// 建立纯效果能力。由 [Effect::request_insert_effects] 或持续监听申请。
    /// 费用和收益由能力效果自身结算，执行时可以使用申请绑定的 [Target::AbilityTarget]。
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

    /// 纯插入效果使用专用动作类型，能量与战技点收支均为零。
    pub(crate) fn valid_insert_effects(&self) -> bool {
        !self.id.trim().is_empty()
            && self.kind == ActionKind::InsertEffects
            && self.sp_cost == 0
            && self.sp_gain == 0
            && self.energy_cost == 0.
            && self.energy_gain == 0.
    }

    pub(crate) fn next_target_segment(&self, from: usize) -> Option<usize> {
        if self.kind != ActionKind::Ultimate {
            return None;
        }
        self.effects[from..]
            .iter()
            .position(|e| matches!(e, Effect::WithScoredEnemy { manual: true, .. }))
            .map(|offset| from + offset)
    }
}

impl Effect {
    /// 为本人申请一份纯效果插入。同一执行者同一能力最多保留一份，执行时再检查权限。
    pub fn request_insert_effects(action: impl Into<String>) -> Self {
        Self::Request {
            kind: RequestKind::InsertEffects,
            action: Some(action.into()),
            target: Target::SelfUnit,
        }
    }
}
