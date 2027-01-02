//! 定义战斗状态的来源、叠层、计时和属性贡献。
//!
//! 把 [`ModifierDefinition`] 按状态 ID 登记到 [`crate::model::Mechanics::modifier_definitions`]，
//! 用 [`crate::model::Effect::AddModifier`] 选择持有者。执行效果的单位是来源。
//! 同一持有者上的同名状态按 [`StackMode`] 匹配。在 [`crate::model::UnitResult::modifiers`] 中逐项读取存续的 [`ModifierState`]。
//! 状态的数值何时固定、哪些值在命中或属性查询时读取，见 [`PropertyChange`]。
//!
//! # 刷新与撤销
//!
//! 普通加成和快照在替换前求值，此时仍能读到旧状态。要排除旧值，可先用
//! [`crate::model::Effect::RemoveModifier`] 清理指定目标，`from_any_source` 为假时
//! 仅清理当前施加者的贡献。要一次撤销该来源在各实体上留下的同名状态，使用
//! [`crate::model::Effect::RevokeModifier`]，范围包括阵亡和暂时离场的持有者，
//! 保留其他来源、共享状态和独立召唤轴上的实例。
//!
//! # 示例
//!
//! 同一单位两次各施加两层增伤，上限为三层。第一击享受三层增伤，撤销后的第二击按原值结算。
//!
//! ```
//! use battle_core::{engine::simulate, expression::Expression, model::*, modifiers::*};
//! # fn unit(id: battle_core::model::UnitId, speed: f64) -> Unit {
//! #     Unit {
//! #         id, initial_hp: 1000.0, initial_energy: 0.0, max_energy: 100.0, revival: None,
//! #         stats: Stats {
//! #             level: 1, max_hp: 1000.0, attack: 10.0, defense: 0.0, speed, taunt: 1.0,
//! #             crit_rate: 0.0, crit_damage: 1.0, damage_bonus: 0.0, defense_reduction: 0.0,
//! #             defense_ignore: 0.0, resistance: 0.0, resistance_penetration: 0.0,
//! #             vulnerability: 0.0, damage_reduction: 0.0, independent_multiplier: 1.0,
//! #             toughness_broken: true, healing_bonus: 0.0, incoming_healing_bonus: 0.0, shield_bonus: 0.0,
//! #         },
//! #         actions: vec![Action {
//! #             id: "basic".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
//! #             energy_cost: 0.0, energy_gain: 0.0, preselection: None,
//! #             effects: vec![Effect::Energy { amount: 0.0, target: Target::SelfUnit }],
//! #         }],
//! #     }
//! # }
//! # fn duel() -> Scenario {
//! #     Scenario {
//! #         mechanics: Mechanics::default(), max_av: 1000.0, max_actions: 1,
//! #         ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
//! #         enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
//! #         allies: vec![unit(battle_core::model::UnitId(0), 100.0)], waves: vec![vec![unit(battle_core::model::UnitId(1), 1.0)]],
//! #     }
//! # }
//!
//! let mut scene = duel(); // 双方各有 1000 生命，友方先手，限一次行动。
//! scene.mechanics.modifier_definitions.insert("boost".into(), ModifierDefinition {
//!     stack_mode: StackMode::AddBySource,
//!     max_stacks: 3,
//!     lifetime: None,
//!     properties: vec![PropertyChange {
//!         property: Property::DamageBonus,
//!         value: Expression::Constant { value: 0.25 },
//!     }],
//! });
//! let add = Effect::AddModifier {
//!     id: "boost".into(), stacks: Expression::Constant { value: 2.0 }, target: Target::SelfUnit,
//! };
//! let hit = Effect::Damage {
//!     scale: Scale::Attack, ratio: 0.0, flat: 100.0, hits: 1,
//!     can_crit: false, target: Target::AbilityTarget,
//! };
//! let revoke = Effect::RevokeModifier { id: "boost".into() };
//! scene.allies[0].actions[0].effects = vec![add.clone(), add, hit.clone(), revoke, hit];
//! let result = simulate(&scene, 7).unwrap();
//! let enemy = result.units.iter().find(|u| u.id == battle_core::model::UnitId(1)).unwrap();
//! assert_eq!(enemy.hp, 1000.0 - 175.0 - 100.0);
//! ```

mod binding;
pub(crate) use binding::{DotBinding, DotFormula, PropertyBinding};
mod groups;
pub use groups::ModifierGroups;

use crate::{
    elements::Element,
    entries::Entries,
    expression::Expression,
    mechanics::{
        attributes::{Attribute, Layer},
        binding::ValueBinding,
    },
    model::{
        BattleEvent, EventId, MemospriteStatusLink, Permission, Stats, StatusLinkMode, UnitId,
    },
};

/// 限定属性生效的命中。普攻、战技只选取该动作的普通直接命中。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum HitFilter {
    /// 包括持续伤害。
    Any,
    /// 首次、附加、周期与超击破。击破类命中只读取逐击无视防御。
    Break,
    /// 仅限超击破。与 Break 分开登记时，两项无视防御相加。
    SuperBreak,
    /// 命中任一选中类别即生效。原类别与别名同时匹配时仅计一次。
    Attacks {
        /// 施放者普攻的普通直接命中。
        basic: bool,
        /// 施放者战技的普通直接命中。
        skill: bool,
        /// 终结技或视为终结技的命中。
        ultimate: bool,
        /// 追加攻击或视为追加攻击的命中。
        insert: bool,
    },
    /// 持续伤害及其引爆。
    Dot,
    /// 欢愉伤害。
    Elation,
    /// 已登记的助战技能。
    Assist,
    /// 当前命中使用的属性。
    Element(Element),
}

/// 命中前修改的攻击者属性。各项先加算再判定暴击。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum HitStat {
    /// 伤害提高比例。
    Damage,
    /// 暴击率。
    CritRate,
    /// 暴击伤害。
    CritDamage,
    /// 本次命中无视防御的比例。
    DefenseIgnore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 状态提供的属性、条件或触发效果。用 [`PropertyChange`] 指定对应数值。
/// 普通增益用 [`Self::Bonus`]，需要随来源变化时用 [`Self::conversion`]，
/// 需要固定施加时的值并指定属性区时用 [`Self::Snapshot`]。
///
/// # 示例
///
/// 为同一属性选择实时转化或快照。两种简写均写入额外区。
///
/// ```
/// use battle_core::{mechanics::attributes::{Attribute, Layer}, modifiers::Property};
///
/// let target = Attribute::Attack;
/// assert_eq!(Property::conversion(target), Property::Conversion { target, layer: Layer::Extra });
/// assert_eq!(Property::snapshot(target), Property::Snapshot { target, layer: Layer::Extra });
/// ```
pub enum Property {
    /// 筛选通过后，逐目标计算 PropertyChange.value，再乘当前实例层数。
    /// 读取击破特攻时，击破命中包含该段 BreakDamage 的面板值和当前状态，
    /// 其他命中只含当前属性。击破不会读取逐击增伤、暴击率和暴击伤害。
    HitBonus {
        /// 命中类别筛选。
        filter: HitFilter,
        /// 接受加成的属性。
        stat: HitStat,
    },
    /// 限制持有者的指定权限，标记值填 1。限制行动轴也会限制行动。
    Restrict(crate::model::Permission),
    /// 免疫指定类别覆盖的状态，标记值填 1。
    Immunity(crate::model::StatusKind),
    /// 禁锢标记，控制状态填 1。推迟行动和减速由各自的属性单独声明。
    Imprisonment,
    /// 按层增加效果命中。
    EffectHit,
    /// 按持有者攻击白值加算的比例。
    AttackAddedRatio,
    /// 按攻击白值计入面板。以攻击力为标尺的直接伤害在命中前事件后复查此项。
    /// 同一段内的每个目标都读取当时的加成，固定量和附伤快照保持原值。
    HitAttackAddedRatio,
    /// 持有者实时效果命中达到指定百分比时，按其攻击白值增加攻击。
    AttackBonusIfEffectHit {
        /// 效果命中门槛，50 表示 50%。
        threshold_percent: u16,
    },
    /// 按层增加效果抵抗。
    EffectRes,
    /// 按层增加控制抵抗。
    ControlRes,
    /// 主动削韧时的弱点击破效率加成，0.5 表示提高 50%。
    BreakEfficiency,
    /// 每层按来源攻击力结算的技能持续伤害，支持物理、火、雷、风。
    Dot(Element),
    /// 裂伤每层按目标实时生命上限乘以属性值，0.05 表示 5%。保留来源伤害加成。
    MaxHpBleed,
    /// 裂伤每层按目标当前生命上限的指定百分比结算，属性值为来源攻击力快照的倍率上限。
    CappedBleed {
        /// 目标生命上限百分数，10 表示 10%。
        max_hp_percent: u16,
    },
    /// 裂伤每层使用目标当前生命上限乘以属性值。合计后以首次施加时来源的生命上限封顶。
    /// 引爆倍率和伤害乘区在截断后计算。每个来源的快照跟随其状态实例。
    TotalCappedBleed {
        /// 来源生命上限的百分数，100 表示一倍，10_000 表示一百倍。
        source_hp_percent: u32,
    },
    /// 按状态实例结算一次，伤害倍率不乘状态层数。
    UnscaledDot(Element),
    /// 表达式给出逐层基础伤害，保留普通持续伤害的面板快照与结算乘区。
    FormulaDot(Element),
    /// 施加时将表达式值保存为每层基础伤害。按 ByBaseDamage 结算，允许任意元素。
    BaseDamageDot(Element),
    /// 同一个持续伤害状态同时满足风化、裂伤、灼烧和触电筛选，伤害属性保持原值。
    AllDotStatuses,
    /// 目标持有指定属性的持续伤害状态时，该属性的抗性改变量。
    ResistanceDeltaIfDot(Element),
    /// 指定属性的抗性增量。与通用抗性、持续伤害条件抗性相加。
    ElementResistanceDelta(Element),
    /// 单条主韧性上限的固定增量，当前韧性超出新上限时截断。
    MaxToughnessFlat,
    /// 技能持续伤害的增伤，与普通增伤加算。
    DotDamageBonus,
    /// 持有者在场时为同阵营的技能与击破持续伤害提供独立增幅，按伤害结算时的层数加算。
    IndependentDotBonus,
    /// 持有者受到的持续伤害易伤，含击破持续伤害。
    DotVulnerability,
    /// 每个实例首层额外贡献的持续伤害易伤。
    DotVulnerabilityOnce,
    /// 为持有者的属性削韧段提供额外的超击破转化倍率。
    SuperBreak,
    /// 技能提供的超击破。按攻击组和目标合并符合条件的削韧段，先于行迹结算。
    SkillSuperBreak,
    /// 行迹提供的超击破。每组攻击结束时对各目标独立结算，段首转化条件同普通超击破。
    AttackSuperBreak,
    /// 同组攻击按目标和增益来源分别累计的超击破倍率。
    TeamSuperBreak,
    /// 攻击不匹配弱点时保留的削韧比例。多个来源取最大值。
    IgnoreWeaknessRatio,
    /// 持有者造成击破伤害时使用的增伤比例。
    BreakDamageBonus,
    /// 仅在击破、超击破与击破衍生伤害中无视防御。
    BreakDefenseIgnore,
    /// 仅状态来源造成的击破伤害获得此易伤。
    BreakVulnerabilityFromSource,
    /// 仅状态来源暴击时提高其暴击伤害。
    CritDamageTakenFromSource,
    /// 在伤害乘区之前加到指定来源的直接命中基础量上。
    HitBaseFromSource,
    /// 按状态来源施加的负面状态数增加持续伤害易伤。
    DotVulnerabilityPerDebuff { cap: u8 },
    /// 仅承受欢愉伤害时计入易伤。
    ElationVulnerability,
    /// 仅在削韧段开始时目标已击破才提供的独立倍率，结界无法提前启用这一项。
    SuperBreakBrokenOnly,
    /// 施加者或目标持有正值时，未破韧的有效削韧段也能转为超击破，倍率由技能和状态提供。
    SuperBreakBeforeBreak,
    /// 正值锁定持有者的韧性。实际扣韧为零，结界仍可按匹配弱点或无视弱点的削韧量转化。
    ToughnessLock,
    /// 队伍锁韧在各受影响单位上生效，同时禁止普通削韧和韧性重置。
    TeamToughnessLock,
    /// 原韧性耗尽后按韧性上限生成一条额外韧性，耗尽后等待原韧性恢复。
    ExoToughnessRatio,
    /// 多重韧性生成时，从初始比例和上限比例中扣除的数值。
    ExoToughnessReduction,
    /// 多重韧性首条占原韧性上限的比例。多重韧性优先于单条额外韧性。
    MultiToughnessRatio,
    /// 本次原韧性耗尽后最多生成的韧条数，含首条。
    MultiToughnessCount,
    /// 后一条韧性相对前一条的倍率。
    MultiToughnessIncrement,
    /// 多重韧性单条上限相对原韧性上限的比例。
    MultiToughnessMaxRatio,
    /// 正值抵挡持续伤害以外的伤害。受击结束时用 TriggeredBlockDamage 判断是否消耗。
    BlockDamageExcludeDot,
    /// 持有者造成的超击破伤害提高，同类加算。
    SuperBreakBonus,
    /// 仅按持有者的生命白值加算，要求显式提供 Mechanics.base_hp。
    /// 继承部分跟随各自的快照或动态继承规则，不能再次计入白值。
    BaseHpRatio,
    /// 对入场生命上限的加算比例，负值表示降低。
    MaxHpRatio,
    /// 对加算后的生命上限整体放大，同类比例相加，随其他生命增益实时更新。
    MaxHpMultiplier,
    /// 覆盖最终防御力为零，优先于固定值和百分比加成。
    ZeroDefense,
    /// 仅接管回合选招和选敌，保留终结技插入窗口的操作权。
    AutomaticTurn,
    /// 持有者当前速度严格超过阈值时生效。
    MaxHpRatioAboveSpeed {
        /// 速度点数，恰好等于此值时不生效。
        threshold: u16,
    },
    /// 由其他单位治疗时，按层加算到直接受疗者的受治疗量。负值降低回复量。
    /// 忆灵和临时形态治疗自己的主人时按自疗判断。共用生命池的其他部位仍算他人。
    /// 治疗事件保留实际治疗者，见 [`crate::model::Effect::HealBy`]。
    IncomingHealingFromOthers,
    /// 治疗生命值不超过上限一半的目标时，加入治疗加成。
    HealingBonusBelowHalf,
    /// 受治疗者当前生命不超过上限的 30% 时，计入施加者的治疗加成。
    HealingBonusBelowThirtyPercent,
    /// 保存施加时的每层基础治疗和治疗者面板，在持有者自然回合开始时按当前层数结算。
    /// [`Lifetime`] 须指定 [`TickUnit::Owner`]、[`BattleEvent::NormalTurnStartEnd`] 和正数计数。
    PeriodicHealing,
    /// 每个受击组结束时，每个有效实例按保存的治疗面板回复一次。
    /// 同组多段命中合并治疗。手动分组时，同一攻击编号下的各组按实际受击者分别结算。
    HealingOnHit,
    /// 按 [`Self::HealingOnHit`] 的分组方式结算受击治疗。每个实例先扣一次，再执行治疗和回调。
    /// 最后一次回调结束时，仍然耗尽的原实例才会移除。回调期间移除并重施的实例从下次受击开始响应。
    /// 移除时持有者满血可获得固定能量，见 [`StackMode`] 的独立实例示例。
    LimitedHealingOnHit {
        /// 可触发的受击治疗次数，至少一次。
        hits: u8,
        /// 状态移除时持有者满血可获得的固定能量。
        full_hp_energy: u8,
    },
    /// 按受治疗者当前已损生命比例增加施加者治疗加成。
    HealingBonusPerMissingHpRatio,
    /// 按层加算持有者造成的非真实伤害降低比例。
    Fatigue,
    /// 生命上限的固定增减量。
    MaxHpFlat,
    /// 伤害结算保留的生命上限比例，多项取最高值。
    DamageHpFloor,
    /// 将己方阵容角色未转化的生命上限总和按比例加给持有者。
    TeamMaxHpConversion,
    /// 按入场生命上限计算的可回复上限扣减比例。
    RecoverableHpReduction,
    /// 普通加成在施加时读取来源，写入基本区。
    Bonus(Attribute),
    /// 每层按持有者基础速度增加，0.12 表示 12%。
    SpeedAddedRatio,
    /// 按施加时在场的各传统召唤轴自身基础速度加算，寿命跟随主人状态。
    SummonSpeedAddedRatio,
    /// 传统召唤物出手时，在主人无视防御的基础上额外加算。
    SummonDefenseIgnore,
    /// 传统召唤物或忆灵实际出手时计入增伤。
    SummonDamageBonus,
    /// 主人受到控制时跳过其传统召唤物的行动。
    SummonRequiresUncontrolledOwner,
    /// 正值使整条状态退出忆灵的动态继承与召唤快照，独立施加的状态仍生效。
    ExcludeFromInheritance,
    /// 持有者被推离行动点时移除本状态，正常开始行动的清理由回合计时负责。
    RemoveOnDelay,
    /// 基本区暴击率超过 100% 的部分按此倍率转到暴伤额外区，每个实例只转一次。
    OverflowCritDamage,
    /// 每层按持有者入场仇恨值加算，5.0 表示提高 500%。
    TauntRatio,
    /// 正值使持有者的主动单体选敌优先锁定状态来源。
    ForcedTaunt,
    /// 按状态持有者的实时数值转化到额外区，群体效果可逐人判断。
    HolderConversion(Attribute),
    /// 转化在读取属性时求值，默认写入额外区。
    Conversion {
        /// 持有者接收实时转化的属性。
        target: Attribute,
        /// 写入基本区时，默认的属性读取也能看到此项。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        layer: Layer,
    },
    /// 按施加时的来源属性计算一次，默认写入额外区。
    Snapshot {
        /// 持有者接收快照的属性。
        target: Attribute,
        /// 写入基本区时，默认的属性读取也能看到此项。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        layer: Layer,
    },
    /// 对暴击伤害加成作加法贡献。
    CritDamage,
    /// 施加者在场且持有者仍有其护盾时提高暴击伤害。同源多层护盾只判定一次。
    CritDamageWhileShieldedBySource,
    /// 暴击命中持有者时，与攻击者的暴击伤害加算。
    CritDamageTaken,
    /// 追加攻击命中时额外计入暴击伤害。
    InsertCritDamage,
    /// 持有者受到追加攻击暴击时额外承受的暴击伤害。
    InsertCritDamageTaken,
    /// 持有者受到追加攻击时的额外易伤比例。
    InsertVulnerability,
    /// 目标具有指定属性弱点时，持有者获得的伤害加成。
    DamageBonusAgainstWeakness(Element),
    /// 受击者当前弱点种类数达到下限时，持有者获得伤害加成。
    DamageBonusAtWeaknessCount { minimum: u8 },
    /// 受击者每有一种弱点，持有者在本次命中额外无视的防御比例。
    DefenseIgnorePerWeakness,
    /// 战技直接命中的暴击伤害加成。
    SkillCritDamage,
    /// 追加攻击命中时额外计入增伤。
    InsertDamageBonus,
    /// 终结技命中时额外计入增伤。
    UltimateDamageBonus,
    /// 持有者受到终结技伤害时的额外易伤。
    UltimateVulnerability,
    /// 持有者施放终结技时的额外抗性穿透。
    UltimateResistancePenetration,
    /// 攻击带有负面状态的目标时额外增加的暴击率。
    CritRateAgainstDebuffed,
    /// 战技或终结技直接命中减速目标时增加的暴击率。
    SkillOrUltimateCritRateAgainstSlowed,
    /// 战技或终结技直接命中减速目标时增加的暴击伤害。
    SkillOrUltimateCritDamageAgainstSlowed,
    /// 修饰器成功施加时立即推迟行动的比例，1 表示一个完整行动距离。
    DelayOnApplication,
    /// 正值使终结技命中同时视为追加攻击。
    UltimateAsFollowUp,
    /// 按普通装备件数选取基础伤害增幅。三件及以上统一读取第三档，忆灵读主人件数。
    EquipmentDamageBonus {
        /// 该档对应的普通装备件数。
        pieces: u8,
    },
    /// 持有者受击时，与攻击者提供的减防比例加算。
    DefenseReductionTaken,
    /// 当前生命不超过上限一半时额外计入易伤。
    VulnerabilityBelowHalf,
    /// 仅状态施加者攻击持有者时计入的易伤比例。
    VulnerabilityFromSource,
    /// 仅状态持有者攻击施加者时计入的易伤比例。
    VulnerabilityToSource,
    /// 来自对峙目标以外攻击者的伤害减免比例。
    ReductionOutsideTaunt,
    /// 对伤害提高池作加法贡献。
    DamageBonus,
    /// 逐个受击者结算对精英和首领的增伤。
    DamageBonusAgainstElite,
    /// 按受击者当前携带的持续伤害属性增伤，同属性多个来源只判定一次。
    DamageBonusAgainstDot(Element),
    /// 按持有者防御白值的指定比例增加防御力。
    DefenseAddedRatio,
    /// 持有者受到的通用易伤，按层加算。
    Vulnerability,
    /// 每个实例首层额外贡献的通用易伤。
    VulnerabilityOnce,
    /// 每满一组层数增加一次易伤，余数留到后续叠层。
    VulnerabilityPerGroup {
        /// 每组需要的层数，至少一层。
        size: std::num::NonZeroU32,
    },
    /// 命中持有者时为伤害来源提供增伤，每个实例贡献一次。
    DamageBonusTaken,
    /// 持有者受到的击破易伤，与通用易伤加算。
    BreakVulnerability,
    /// 每层独立减伤。例如两层 0.2 依次保留 80%，最终保留 64%。
    DamageReduction,
    /// 正值停用承伤减免，保留属性供读取和转化。
    DisableDamageReduction,
    /// 货币战争专属乘区，按当前层数贡献。
    CurrencyWars(CurrencyWarsProperty),
    /// 仅在结算指定元素的伤害时加到通用抗性穿透上。
    ElementResistancePenetration(Element),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 每层增幅用小数表示，0.2 表示增加 20%。
pub enum CurrencyWarsProperty {
    /// 持有者速度每满 10 点提供一次前台强度加成。
    FrontStrengthPerTenSpeed,
    /// 持有者速度每满 10 点提供一次后台强度加成。
    BackStrengthPerTenSpeed,
    /// 前台强度加成。
    FrontStrengthBonus,
    /// 后台强度加成。
    BackStrengthBonus,
    /// 将施加者未计转化的当前强度按比例加到前台持有者，转化部分不再传递。
    FrontStrengthFromSource,
    /// 货币战争通用增伤。
    DamageBonus,
    /// 货币战争基础伤害加成。
    BasicBonus,
    /// 货币战争持续伤害加成。
    DotBonus,
    /// 货币战争击破伤害加成。
    BreakBonus,
    /// 幸运一击触发概率加成。
    LuckyHitRate,
    /// 幸运一击伤害加成。
    LuckyHitDamage,
    /// 货币战争中，各来源的每层独立增幅与开场独立增幅相加。
    IndependentBonus,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 用表达式声明状态的一项属性贡献，取值时机由 [`Self::property`] 决定。
///
/// | 属性 | 何时读取 [`Self::value`] |
/// | --- | --- |
/// | 普通加成、[`Property::Snapshot`] | 施加或刷新前按来源求值一次，同一次施加的接收者共用结果 |
/// | [`Property::Conversion`]、[`Property::HolderConversion`] | 查询属性时分别按来源或持有者求值 |
/// | [`Property::HitBonus`] | 命中过滤通过后对本击求值，再乘实例层数 |
/// | [`Property::PeriodicHealing`]、[`Property::HealingOnHit`]、[`Property::LimitedHealingOnHit`] | 施加时保存基础量和治疗者面板，每次结算重读受治疗量加成和生命缺口 |
/// | 技能持续伤害 | 各目标成功获得状态时分别保存。同源刷新沿用首次快照，独立实例分别保存 |
///
/// 需要来源面板的持续伤害若直接以 [`crate::dynamic_scope::DynamicScope::TaskTemplate`] 的
/// [`Expression::ScopedVariable`] 提供倍率或每层基础值，同源刷新会更新该数值，保留原面板。
/// [`Property::BaseDamageDot`] 在同源刷新时保留首次基础值。
/// 仅续期时见 [`StackMode::ExtendBySource`]。
pub struct PropertyChange {
    /// 当前贡献修改的属性。
    pub property: Property,
    /// 按属性的单位填写。应用比例时 `0.1` 表示 10%，固定治疗量用生命点数。
    pub value: Expression,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 同名状态按来源叠加或替换的方式。
///
/// # 同一来源的两份受击治疗
///
/// 一名队员在开战时给自己施加两份独立状态，分别保存 10 和 30 点治疗量。
/// 敌方先手，造成 10 点伤害后，队员剩余 960 点生命。两个状态依次用尽并移除，
/// 第二次治疗才回到满血，因此只获得一次满血奖励。
///
/// ```
/// use battle_core::{engine::simulate, expression::Expression, model::*, modifiers::*};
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
/// #     allies: vec![unit(0, 100.)],
/// #     waves: vec![vec![unit(1, 120.)]],
/// # };
/// scene.allies[0].initial_hp = 970.;
/// scene.waves[0][0].actions[0].effects = vec![Effect::Damage {
///     scale: Scale::Attack, ratio: 0., flat: 10., hits: 1,
///     can_crit: false, target: Target::AbilityTarget,
/// }];
/// scene.mechanics.modifier_definitions.insert("aid".into(), ModifierDefinition {
///     stack_mode: StackMode::Independent, max_stacks: 1, lifetime: None,
///     properties: vec![PropertyChange {
///         property: Property::LimitedHealingOnHit { hits: 1, full_hp_energy: 5 },
///         value: Expression::Variable { key: "base".into() },
///     }],
/// });
/// let set = |value| Effect::SetDynamicValue {
///     key: "base".into(), value: Expression::Constant { value }, target: Target::SelfUnit,
/// };
/// let aid = Effect::AddModifier {
///     id: "aid".into(), stacks: Expression::Constant { value: 1. }, target: Target::SelfUnit,
/// };
/// scene.mechanics.register_trigger(Trigger::new(UnitId(0), BattleEvent::BattleStart,
///     vec![set(10.), aid.clone(), set(30.), aid],
/// ));
///
/// let result = simulate(&scene, 7)?;
/// let ally = result.units.iter().find(|u| u.id == UnitId(0)).unwrap();
/// assert_eq!((ally.hp, ally.energy), (1000., 5.));
/// assert!(ally.modifiers.is_empty());
/// # Ok::<(), String>(())
/// ```
pub enum StackMode {
    /// 同 ID 同来源以新层数替换旧层数并重置寿命，不同来源共存。
    ReplaceBySource,
    /// 同 ID 同来源累加至上限，不同来源各计层数。满层再次施加仍重置寿命，
    /// 所有层共用本次刷新后的普通属性值。
    AddBySource,
    /// 同源重复施加时剩余计时加一，达到整数上限后保持不变。
    /// 保留原层数、面板和剩余触发次数。尝试延长常驻实例会报错。
    ExtendBySource,
    /// 同一持有者上跨来源替换同 ID 的普通实例，来源变为本次施加者。
    ReplaceGlobal,
    /// 同一持有者上跨来源累加同 ID 的普通实例，刷新寿命并使用本次施加者。
    /// 来源改变时重建持续伤害快照，同源刷新沿用原快照。
    AddGlobal,
    /// 对同一持有者，用成功施加的新状态替换同组本地实例。组号跨来源、跨状态 ID。
    ReplaceGroup(u32),
    /// 每次成功施加新建实例，即使来源相同，各实例也分别保存层数、快照、剩余次数和寿命。
    Independent,
}

impl StackMode {
    pub(crate) fn global(self) -> bool {
        matches!(self, Self::ReplaceGlobal | Self::AddGlobal)
    }
    pub(crate) fn accumulates(self) -> bool {
        matches!(self, Self::AddBySource | Self::AddGlobal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 有限寿命匹配事件主体的归属对象。
pub enum TickUnit {
    /// 跟随状态持有者的事件计时。
    Owner,
    /// 跟随状态施加者的事件计时。
    Source,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 状态按指定事件和单位扣减寿命的规则。
///
/// 事件匹配后，全局事件跳过主体检查，其他事件按 [`TickUnit`] 匹配。
/// 共享实例跟随原状态计时。自然计时要求持续伤害和回合治疗在本阶段实际触发。
/// 施加时可用 [`crate::model::LifetimeStep`] 单独步进本次实例。
/// 计数归零时整条实例及其所有层的贡献一起移除。
pub struct Lifetime {
    /// 监听或寿命计时匹配的规则事件。
    pub event: BattleEvent,
    /// 寿命跟随持有者或来源单位。
    pub unit: TickUnit,
    /// 初始计数，须为正数。常驻状态将整个寿命配置设为 `None`。
    pub ticks: u32,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 属性状态的叠层、寿命和每层贡献定义。
///
/// 按状态名登记到 [`crate::model::Mechanics::modifier_definitions`]。用 [`crate::model::Effect::AddModifier`] 施加状态，
/// 需要按成功、抵抗或失败执行子效果时用 [`crate::model::Effect::ApplyModifier`]。
/// 持有者的事件响应见 [`crate::model::ModifierTrigger`]。
pub struct ModifierDefinition {
    /// 同 ID 状态的来源匹配及叠层方式。
    pub stack_mode: StackMode,
    /// 每个实例的层数上限。单次施加量须为 1 至 10000 的整数，再按上限截断。
    pub max_stacks: u32,
    /// `None` 表示不按事件到期，仍可主动移除或替换。
    pub lifetime: Option<Lifetime>,
    /// 每层属性贡献表达式。
    pub properties: Vec<PropertyChange>,
}

impl Property {
    fn restricts(self, permission: Permission) -> bool {
        self == Self::Restrict(permission)
            || (self == Self::Restrict(Permission::Timeline)
                && matches!(permission, Permission::Action | Permission::NaturalTurn))
            || (self == Self::Restrict(Permission::ActionBar)
                && matches!(
                    permission,
                    Permission::NaturalTurn | Permission::ReceiveAdvance
                ))
    }

    fn hp_threshold_met(self, speed: f64) -> bool {
        matches!(self, Self::MaxHpRatioAboveSpeed { threshold } if speed > f64::from(threshold))
    }

    /// 实例每层固定贡献对应的属性。实时转化通过声明的绑定单独索引。
    pub(crate) fn contribution_attribute(self) -> Option<Attribute> {
        match self {
            Self::Bonus(target) | Self::Snapshot { target, .. } => Some(target),
            Self::SpeedAddedRatio => Some(Attribute::Speed),
            Self::TauntRatio => Some(Attribute::Taunt),
            Self::DefenseAddedRatio | Self::ZeroDefense => Some(Attribute::Defense),
            Self::EffectHit => Some(Attribute::EffectHit),
            Self::AttackAddedRatio
            | Self::HitAttackAddedRatio
            | Self::AttackBonusIfEffectHit { .. } => Some(Attribute::Attack),
            Self::EffectRes => Some(Attribute::EffectRes),
            Self::ControlRes => Some(Attribute::ControlRes),
            Self::BreakEfficiency => Some(Attribute::BreakEfficiency),
            Self::SuperBreakBonus => Some(Attribute::SuperBreakBonus),
            Self::Vulnerability | Self::VulnerabilityOnce | Self::VulnerabilityPerGroup { .. } => {
                Some(Attribute::Vulnerability)
            }
            Self::BreakVulnerability => Some(Attribute::BreakVulnerability),
            Self::DamageBonus => Some(Attribute::DamageBonus),
            Self::CritDamage | Self::OverflowCritDamage | Self::CritDamageWhileShieldedBySource => {
                Some(Attribute::CritDamage)
            }
            _ => None,
        }
    }

    /// 读取目标属性时按来源重新求值，写入 [`Layer::Extra`]。
    pub fn conversion(target: Attribute) -> Self {
        Self::Conversion {
            target,
            layer: Layer::default(),
        }
    }

    /// 施加时固定来源的求值结果，写入 [`Layer::Extra`]。
    pub fn snapshot(target: Attribute) -> Self {
        Self::Snapshot {
            target,
            layer: Layer::default(),
        }
    }
}

impl ModifierDefinition {
    /// 持续伤害和治疗要求正数寿命，计时点为持有者自然回合的开场结算结束时。
    pub(crate) fn has_periodic_lifetime(&self) -> bool {
        self.lifetime.as_ref().is_some_and(|life| {
            life.event == BattleEvent::NormalTurnStartEnd
                && life.unit == TickUnit::Owner
                && life.ticks > 0
        })
    }

    pub(crate) fn dot_spec(&self, id: &str) -> Result<Option<DotBinding<'_>>, String> {
        let mut dot = None;
        for change in &self.properties {
            let PropertyBinding::Dot(binding) = change.binding() else {
                continue;
            };
            if binding.formula.is_some() {
                binding.element.validate_dot()?;
            }
            if dot.replace(binding).is_some() {
                return Err(format!("multiple periodic damage definitions in {id}"));
            }
        }
        if dot.is_some() {
            if !self.has_periodic_lifetime() {
                return Err("DOT requires a positive owner normal_turn_start_end lifetime".into());
            }
            if self.max_stacks == 0 {
                return Err("DOT requires a positive stack cap".into());
            }
        }
        Ok(dot)
    }

    pub(crate) fn tracks_hp(&self) -> bool {
        self.properties.iter().any(|p| {
            p.property == Property::MaxToughnessFlat
                || matches!(PropertyGroup::of(p.property), PropertyGroup::Health)
        })
    }

    pub(crate) fn uses_base_speed(&self) -> bool {
        self.properties
            .iter()
            .any(|change| change.property == Property::SpeedAddedRatio)
    }

    pub(crate) fn tracks_speed(&self) -> bool {
        use CurrencyWarsProperty::{BackStrengthPerTenSpeed, FrontStrengthPerTenSpeed};
        self.properties.iter().any(|p| {
            p.binding().attribute() == Some(Attribute::Speed)
                || matches!(
                    p.property,
                    Property::MaxHpRatioAboveSpeed { .. }
                        | Property::CurrencyWars(
                            FrontStrengthPerTenSpeed | BackStrengthPerTenSpeed
                        )
                )
        })
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 战果中的一条存续状态，记录来源、层数与剩余寿命。
/// [`StackMode::Independent`] 允许同一持有者同时保留多条同名同源记录。统计实例时逐条计数。
pub struct ModifierState {
    /// 状态定义的 ID。同一持有者可同时记录多个来源的同名状态。
    pub id: String,
    /// 施加该状态的单位实例或独立事件。
    pub source: EventId,
    /// 结算时该实例实际持有的层数，已经过上限截断。
    pub stacks: u32,
    /// 剩余计时次数，`None` 表示常驻。到期实例从列表移除。
    pub remaining_ticks: Option<u32>,
}

/// 单场战斗内的状态种类编号。来源、传递链接与周期伤害序号独立区分实例。
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub(crate) struct ModifierId(pub(crate) usize);

/// 一次施加的实际层数、上限、增量和寿命。选定实例后使用对应的叠层规则。
#[derive(Clone, Copy, Default)]
pub(crate) struct ModifierAmounts {
    pub(crate) stacks: u32,
    pub(crate) max_stacks: Option<u32>,
    pub(crate) stack_increment: Option<i32>,
    pub(crate) duration_ticks: Option<u32>,
}
impl From<u32> for ModifierAmounts {
    fn from(stacks: u32) -> Self {
        Self {
            stacks,
            ..Default::default()
        }
    }
}

/// 活动状态持有修饰器编号和施加者的实例身份。
#[derive(Clone, Copy)]
pub(crate) struct ActiveModifier {
    pub(crate) id: ModifierId,
    pub(crate) source: UnitId,
    pub(crate) stacks: u32,
    /// 施加时确定的层数上限，供后续加层、状态转移和链接副本使用。
    pub(crate) max_stacks: u32,
    pub(crate) remaining_ticks: Option<u32>,
}

/// 按状态簿实际匹配到的原件报告旧层数。换源替换会撤销原件，接收者按新增处理。
pub(crate) struct InstallOutcome {
    pub(crate) before: Option<u32>,
    pub(crate) displaced: Option<RemovedModifier>,
}

/// 在借用状态表期间记录来源。一次清理结束后才能派发会改写同一张表的回调。
#[derive(Clone, Copy)]
pub(crate) struct RemovedModifier {
    pub(crate) key: ModifierId,
    pub(crate) source: UnitId,
    pub(crate) energy: u8,
}

impl RemovedModifier {
    pub(crate) fn of(m: &ModifierInstance<'_>) -> Self {
        Self {
            key: m.state.id,
            source: m.state.source,
            energy: m.full_hp_energy(),
        }
    }
}

/// 单次直接加层中，原持有者的一个实例在上限内实际增加的层数。
#[derive(Clone, Copy)]
pub(crate) struct StackGain {
    installation: BookInstallation,
    pub(crate) state: ActiveModifier,
    pub(crate) amount: u32,
}

/// 常见的单属性快照随实例保存，多属性快照按原声明顺序扩展。
pub(crate) type ModifierValues = Entries<(Property, f64)>;

/// 状态簿中首次占用该位置的安装序号。前项移除会改变数组下标，槽号保持不变。
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ModifierSlot(u64);

/// 共享链接已指定原状态簿。先按槽号定位原件，再按安装序号区分同槽的不同施加。
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct BookInstallation {
    slot: ModifierSlot,
    serial: u64,
}

/// 状态定义与施加或刷新时求值的属性快照。
#[derive(Clone)]
pub(crate) struct ModifierInstance<'a> {
    /// 由所在状态簿的 install 分配。转移和复制时改用接收方的槽号。
    pub(crate) slot: ModifierSlot,
    /// 持有者内的安装序号，避免嵌套事件移除后重加的同名状态接收旧事件。
    pub(crate) serial: u64,
    /// 成功接收时的原件，用于同步加层和区分同源独立实例的寿命。
    linked_installation: BookInstallation,
    /// 所属对象的当前运行状态。
    pub state: ActiveModifier,
    /// 独立区分本地状态和不同传递规则的同名状态。
    pub(crate) link: Option<&'a MemospriteStatusLink>,
    /// 借用施加时选定的共享规则。
    pub definition: &'a ModifierDefinition,
    // 安装时按定义记录属性，按实际快照记录其他查询组。层数和持续时间不影响覆盖范围。
    attributes: u32,
    groups: u32,
    /// 施加或刷新时求值的每层属性贡献快照。
    pub values: ModifierValues,
    /// 脚本变量随实例复制和移除，独立于属性快照及单位持久变量。
    pub(crate) dynamic_values: std::collections::BTreeMap<crate::variables::ValueKey, f64>,
    /// 持续伤害首次施加时保存的来源面板和计时状态。
    pub dot: Option<Box<ActiveDot>>,
    /// 持续治疗保留施放时的来源面板，受治疗者属性在每跳读取。
    pub(crate) healing: Option<Box<ActiveHealing>>,
    /// 击破附带状态的元素和每层基础伤害快照。
    pub(crate) break_tick: Option<Box<BreakTick>>,
    pub(crate) damage_snapshot: Option<std::sync::Arc<(Element, Stats)>>,
}

impl<'a> ModifierInstance<'a> {
    fn new(
        state: ActiveModifier,
        definition: &'a ModifierDefinition,
        values: ModifierValues,
    ) -> Self {
        Self {
            slot: ModifierSlot(0),
            serial: 0,
            linked_installation: BookInstallation::default(),
            link: None,
            state,
            definition,
            attributes: 0,
            groups: 0,
            values,
            dynamic_values: Default::default(),
            dot: None,
            healing: None,
            damage_snapshot: None,
            break_tick: None,
        }
    }

    pub(crate) fn is_from(&self, id: ModifierId, source: UnitId) -> bool {
        self.state.id == id && self.state.source == source
    }

    fn matches_unshared(&self, id: ModifierId, source: Option<UnitId>) -> bool {
        self.state.id == id && !self.shared() && source.is_none_or(|s| self.state.source == s)
    }

    fn installation(&self) -> BookInstallation {
        BookInstallation {
            slot: self.slot,
            serial: self.serial,
        }
    }

    fn linked_by(&self, rule: &MemospriteStatusLink) -> bool {
        self.link.is_some_and(|link| std::ptr::eq(link, rule))
    }

    fn invalidate_stats(&self, speed_dirty: &mut bool, revision: &mut u64) {
        *speed_dirty |= self.definition.tracks_speed();
        *revision += u64::from(self.tracks(PropertyGroup::CurrencyWars));
    }

    pub(crate) fn touches(&self, stat: Attribute) -> bool {
        self.attributes & (1 << stat as u8) != 0
    }

    pub(crate) fn add_stacks(&mut self, amount: u32) {
        self.state.stacks = self
            .state
            .stacks
            .saturating_add(amount)
            .min(self.state.max_stacks);
    }

    pub(crate) fn positive(&self, property: Property) -> bool {
        self.values.iter().any(|&(p, v)| p == property && v > 0.)
    }

    pub(crate) fn restricts(&self, permission: Permission) -> bool {
        self.values
            .iter()
            .any(|&(p, v)| v > 0. && p.restricts(permission))
    }

    pub(crate) fn defense_down(&self) -> bool {
        self.positive(Property::DefenseReductionTaken)
    }

    pub(crate) fn imprisoned(&self) -> bool {
        self.break_tick
            .as_ref()
            .is_some_and(|tick| tick.element == Element::Imaginary)
            || self
                .values
                .iter()
                .any(|&(p, _)| p == Property::Imprisonment)
    }

    /// 击破状态中仅持续伤害参与属性查询、延期和引爆。
    pub(crate) fn dot_element(&self) -> Option<Element> {
        if let Some(dot) = &self.dot {
            return Some(dot.snapshot.element);
        }
        let element = self.break_tick.as_ref()?.element;
        element.supports_dot().then_some(element)
    }

    /// 独立倍率的持续伤害每次按一层结算，其余按原实例的当前层数结算。
    pub(crate) fn dot_stacks(&self) -> u32 {
        if self
            .definition
            .properties
            .iter()
            .any(|p| matches!(p.property, Property::UnscaledDot(_)))
        {
            1
        } else {
            self.state.stacks
        }
    }

    /// 判断实例能否被指定类型的状态查询或引爆选中。
    pub(crate) fn matches_dot(&self, element: Element) -> bool {
        self.dot_element() == Some(element)
            || (self.dot.is_some()
                && element.supports_dot()
                && self.positive(Property::AllDotStatuses))
    }

    pub(crate) fn ticks_on(
        &self,
        event: BattleEvent,
        subject: Option<UnitId>,
        owner_is_subject: bool,
    ) -> bool {
        self.definition.lifetime.as_ref().is_some_and(|lifetime| {
            lifetime.event == event
                && !self.shared()
                && (event.is_global()
                    || match lifetime.unit {
                        TickUnit::Owner => owner_is_subject,
                        TickUnit::Source => subject == Some(self.state.source),
                    })
        })
    }

    pub(crate) fn shared(&self) -> bool {
        self.link
            .is_some_and(|rule| rule.mode == StatusLinkMode::Shared)
    }

    /// 同源续期和原生补时都加一。共享镜像等原件同步，独立副本有自己的时钟。
    pub(crate) fn extend_lifetime(&mut self) -> bool {
        if self.shared() {
            return false;
        }
        let Some(left) = &mut self.state.remaining_ticks else {
            return false;
        };
        *left = left.saturating_add(1);
        true
    }

    /// 消耗一次计数，返回是否需要立刻移除。调用方决定本次是否符合计时条件。
    pub(crate) fn step_lifetime(&mut self) -> bool {
        let Some(left) = &mut self.state.remaining_ticks else {
            return false;
        };
        *left -= 1;
        *left == 0
    }

    fn tracks(&self, group: PropertyGroup) -> bool {
        self.groups & group.bit() != 0
    }

    pub(crate) fn healing_trigger(&self) -> Option<HealingTrigger> {
        self.healing.as_ref().map(|heal| heal.trigger)
    }

    /// 返回移除时按持有者满血条件发放的能量值。
    pub(crate) fn full_hp_energy(&self) -> u8 {
        match self.healing_trigger() {
            Some(HealingTrigger::LimitedHit { full_hp_energy, .. }) => full_hp_energy,
            _ => 0,
        }
    }
}

/// 记录本次击破的来源动作，结算过的状态才会扣除寿命。
#[derive(Clone)]
pub(crate) struct BreakTick {
    pub element: Element,
    pub per_stack: f64,
    pub base_break_effect: f64,
    pub action: u32,
    pub ticked: bool,
    pub serial: u64,
}

/// 治疗状态共用来源快照，按自然回合或整次受击分别结算。
#[derive(Clone, Copy)]
pub(crate) struct ActiveHealing {
    pub snapshot: HealingSnapshot,
    pub trigger: HealingTrigger,
}

/// 回合开始时登记待结算的治疗。刷新会清除登记，只有轮到的实例才扣减寿命。
#[derive(Clone, Copy, Default)]
pub(crate) enum TurnHealingPhase {
    #[default]
    Idle,
    Pending,
    Resolved,
}

/// 受击次数独立于剩余回合。自然回合开始后新挂的持续治疗从下回合才开始扣减寿命。
#[derive(Clone, Copy)]
pub(crate) enum HealingTrigger {
    Turn { phase: TurnHealingPhase },
    Hit,
    LimitedHit { remaining: u8, full_hp_energy: u8 },
}

/// 同一次治疗使用的来源面板。低血加成在每次结算时按目标生命判断。
#[derive(Clone, Copy)]
pub(crate) struct HealingSnapshot {
    pub base: f64,
    pub outgoing: f64,
    pub below_half: f64,
    pub below_thirty: f64,
    pub per_missing: f64,
}

impl HealingSnapshot {
    /// 持续治疗按结算时的层数放大基础量，保留施加时的治疗加成。
    pub(crate) fn stacked(mut self, stacks: u32) -> Self {
        self.base *= f64::from(stacks);
        self
    }
}

/// 持有者身上一条技能持续伤害的快照和结算进度。
#[derive(Clone)]
pub(crate) struct ActiveDot {
    /// 持有者内的实例序号。同源刷新沿用原序号，移除后重新施加会取得新序号。
    pub serial: u64,
    /// 本阶段已结算过伤害时，阶段结束可扣一次寿命。
    pub ticked: bool,
    /// 首次施加时保存的伤害参数。
    pub snapshot: DotSnapshot,
}

/// 快照保存来源一侧的数值。目标生命上限在引爆和自然结算时读取。
#[derive(Clone, Copy)]
pub(crate) enum DotBase {
    Fixed(f64),
    MaxHp(f64),
    Capped { fraction: f64, cap: f64 },
    TotalCapped { fraction: f64, cap: f64 },
}

#[derive(Clone)]
/// 技能持续伤害首次施加时记录的来源参数。
pub(crate) struct DotSnapshot {
    /// 施加者在本场战斗的下标，施加者阵亡后仍保留。
    pub source: UnitId,
    /// 同源刷新重算任务临时变量传入的倍率，来源面板沿用首次快照。
    pub base: DotBase,
    pub element: Element,
    /// 常规公式保存来源面板，ByBaseDamage 直接使用每层基础伤害。
    pub attacker: Option<Stats>,
}

/// 忆灵实时继承时使用的主人实例与继承比例。
#[derive(Clone, Copy)]
pub(crate) struct InheritanceSource {
    pub(crate) owner: UnitId,
    pub(crate) ratio: f64,
}

/// 继承跟随入场实例，独立于可移除的属性状态。
pub(crate) type InheritedValue = ValueBinding<InheritanceSource>;

/// 同一次遍历分开收集逐段倍率和攻击组倍率，逐段来源保留实例顺序。
#[derive(Default)]
pub(crate) struct SuperBreakGrants {
    pub(crate) segment: Vec<f64>,
    pub(crate) skill: f64,
    pub(crate) trace: f64,
    pub(crate) team: Vec<(UnitId, f64)>,
}

/// 只用来排除从未出现过的查询。共享一组的属性仍按具体条件逐项结算。
/// 组数受一个 u32 限制。新属性默认与 Other 共用，有别名时应放在同一组。
#[derive(Clone, Copy)]
enum PropertyGroup {
    Restrictions,
    Immunity,
    Turn,
    HitAttack,
    ConditionalDamage,
    DefensePerWeakness,
    DebuffCrit,
    Skill,
    Ultimate,
    FollowUp,
    Summon,
    Elite,
    Penetration,
    DamageTaken,
    DefenseTaken,
    CritTaken,
    Vulnerability,
    Reduction,
    DisableReduction,
    Block,
    Dot,
    DotResistance,
    Toughness,
    IgnoreWeakness,
    SuperBreak,
    BreakDamage,
    HpFloor,
    Health,
    Healing,
    CurrencyWars,
    Other,
}

const _: () = assert!((PropertyGroup::Other as u32) < u32::BITS);

impl PropertyGroup {
    #[inline]
    fn of(property: Property) -> Self {
        use Property::*;
        match property {
            DamageHpFloor => Self::HpFloor,
            Restrict(_) => Self::Restrictions,
            Immunity(_) => Self::Immunity,
            HitAttackAddedRatio => Self::HitAttack,
            AutomaticTurn => Self::Turn,
            DamageBonusAgainstDot(_)
            | DamageBonusAtWeaknessCount { .. }
            | DamageBonusAgainstWeakness(_) => Self::ConditionalDamage,
            DefenseIgnorePerWeakness => Self::DefensePerWeakness,
            CritRateAgainstDebuffed => Self::DebuffCrit,
            SkillCritDamage
            | SkillOrUltimateCritRateAgainstSlowed
            | SkillOrUltimateCritDamageAgainstSlowed => Self::Skill,
            UltimateResistancePenetration | UltimateDamageBonus | UltimateVulnerability => {
                Self::Ultimate
            }
            InsertDamageBonus | InsertCritDamage | InsertCritDamageTaken | InsertVulnerability => {
                Self::FollowUp
            }
            SummonDefenseIgnore | SummonDamageBonus | SummonRequiresUncontrolledOwner => {
                Self::Summon
            }
            DamageBonusAgainstElite => Self::Elite,
            ElementResistancePenetration(_) => Self::Penetration,
            DamageBonusTaken | HitBaseFromSource => Self::DamageTaken,
            DefenseReductionTaken => Self::DefenseTaken,
            CritDamageTaken | CritDamageTakenFromSource => Self::CritTaken,
            VulnerabilityBelowHalf => Self::Vulnerability,
            DamageReduction => Self::Reduction,
            DisableDamageReduction => Self::DisableReduction,
            BlockDamageExcludeDot => Self::Block,
            DotDamageBonus | IndependentDotBonus | DotVulnerability | DotVulnerabilityOnce => {
                Self::Dot
            }
            ResistanceDeltaIfDot(_) | ElementResistanceDelta(_) => Self::DotResistance,
            MaxToughnessFlat | TeamToughnessLock | ToughnessLock => Self::Toughness,
            IgnoreWeaknessRatio => Self::IgnoreWeakness,
            SkillSuperBreak
            | AttackSuperBreak
            | TeamSuperBreak
            | SuperBreak
            | SuperBreakBrokenOnly
            | SuperBreakBeforeBreak => Self::SuperBreak,
            BreakDamageBonus | BreakDefenseIgnore | BreakVulnerabilityFromSource => {
                Self::BreakDamage
            }
            MaxHpRatio
            | BaseHpRatio
            | MaxHpRatioAboveSpeed { .. }
            | MaxHpMultiplier
            | MaxHpFlat
            | RecoverableHpReduction
            | TeamMaxHpConversion => Self::Health,
            IncomingHealingFromOthers
            | HealingBonusBelowHalf
            | HealingBonusBelowThirtyPercent
            | HealingBonusPerMissingHpRatio => Self::Healing,
            CurrencyWars(_) => Self::CurrencyWars,
            _ => Self::Other,
        }
    }

    fn bit(self) -> u32 {
        1 << self as u8
    }
}

#[derive(Clone, Default)]
/// 单个单位拥有的全部活动属性状态。
pub(crate) struct ModifierBook<'a> {
    /// 当前所有活动状态实例。
    pub instances: Vec<ModifierInstance<'a>>,
    next_serial: u64,
    /// 曾有正值的行动或追击限制。结算到调度边界时合并同批刷新与移除。
    follow_up_blocked: bool,
    /// 行动轴每次推进都要检查暂停。未装过暂停状态的单位可跳过实例遍历。
    tracks_timeline: bool,
    // 状态移除后保留位，读取时只计入本实例的继承值与活动状态。
    touched: u32,
    // 与 touched 相同，移除时无需回扫其他来源，命中后读当前实例。
    groups: u32,
    /// 曾安装按装备件数增伤的状态。和属性标记一样，移除后按当前实例求值。
    pub(crate) tracks_equipment_damage: bool,
    pub(crate) tracks_hit_bonus: bool,
    inherited_mask: u32,
    inherited: Box<[InheritedValue]>,
    pub(crate) base_speed: f64,
    pub(crate) speed_dirty: bool,
    live_speed: bool,
    pub(crate) speed_steps: f64,
    current_speed: f64,
    /// 只有专属增幅变化时才需要重新计算该角色的倍率。
    pub(crate) currency_wars_revision: u64,
}

impl<'a> ModifierBook<'a> {
    pub(crate) fn defense_down(&self) -> bool {
        self.instances.iter().any(ModifierInstance::defense_down)
    }

    pub(crate) fn slowed(&self) -> bool {
        self.instances.iter().any(|m| {
            m.values.iter().any(|&(property, value)| {
                value < 0.
                    && matches!(
                        property,
                        Property::SpeedAddedRatio | Property::Bonus(Attribute::Speed)
                    )
            })
        })
    }

    pub(crate) fn needs_speed_update(&self) -> bool {
        self.speed_dirty || self.live_speed
    }

    /// 返回速度变化是否改变了生命上限加成。
    pub(crate) fn update_speed_steps(&mut self, speed: f64) -> bool {
        self.speed_dirty = false;
        let steps = (speed / 10.0).floor();
        if self.speed_steps != steps {
            self.speed_steps = steps;
            self.currency_wars_revision += 1;
        }
        let previous = std::mem::replace(&mut self.current_speed, speed);
        previous != speed
            && self
                .contributions(PropertyGroup::Health)
                .any(|(_, p, _)| p.hp_threshold_met(previous) != p.hp_threshold_met(speed))
    }

    pub(crate) fn touches(&self, stat: Attribute) -> bool {
        self.touched & (1 << stat as u8) != 0
            && (!self.instances.is_empty() || self.inherited_mask != 0)
    }

    pub(crate) fn set_inheritance(&mut self, mut values: Vec<(Attribute, InheritedValue)>) {
        values.sort_unstable_by_key(|(stat, _)| *stat as u8);
        for (stat, value) in &values {
            self.inherited_mask |= 1 << *stat as u8;
            if *stat == Attribute::Speed {
                self.speed_dirty = true;
                self.live_speed = matches!(value, InheritedValue::Live(_));
            }
        }
        self.touched |= self.inherited_mask;
        self.inherited = values.into_iter().map(|(_, value)| value).collect();
    }

    fn inherited_index(&self, stat: Attribute) -> Option<usize> {
        let bit = 1 << stat as u8;
        if self.inherited_mask & bit == 0 {
            return None;
        }
        // 入场按属性编号排序，低位中置位的个数即该属性在紧凑数组中的位置。
        let index = (self.inherited_mask & (bit - 1)).count_ones();
        Some(index as usize)
    }

    pub(crate) fn inherited(&self, stat: Attribute) -> Option<&InheritedValue> {
        Some(&self.inherited[self.inherited_index(stat)?])
    }

    pub(crate) fn freeze_inheritance(&mut self, stat: Attribute, value: f64) {
        if let Some(index) = self.inherited_index(stat) {
            self.inherited[index] = InheritedValue::Fixed(value);
        }
    }

    /// 事件开始时记下已发出的最大序号。嵌套回调新增的实例必定位于这条界线之后。
    pub(crate) fn serial_cursor(&self) -> u64 {
        self.next_serial
    }

    /// 追加时槽号严格递增，替换沿用旧槽，移除保持顺序。安装序号本身可能乱序。
    pub(crate) fn slot_position(&self, slot: ModifierSlot) -> Option<usize> {
        self.instances.binary_search_by_key(&slot, |m| m.slot).ok()
    }

    pub(crate) fn next_serial(&mut self) -> u64 {
        self.next_serial += 1;
        self.next_serial
    }

    /// 原件和链接副本各自刷新，独立叠层直接追加。
    fn refresh_position(
        &self,
        mode: StackMode,
        source: UnitId,
        matches: impl Fn(&ModifierInstance<'a>) -> bool,
    ) -> Option<usize> {
        if mode == StackMode::Independent {
            return None;
        }
        self.instances
            .iter()
            .position(|m| matches(m) && (mode.global() || m.state.source == source))
    }

    fn local_position(&self, mode: StackMode, source: UnitId, id: ModifierId) -> Option<usize> {
        self.refresh_position(mode, source, |m| m.state.id == id && m.link.is_none())
    }

    /// 用与安装相同的来源和共享规则判断是否可沿用旧层数。
    pub(crate) fn can_accumulate(&self, id: ModifierId, source: UnitId, mode: StackMode) -> bool {
        mode.accumulates() && self.local_position(mode, source, id).is_some()
    }

    /// 负增量必须对应已有实例，并为该实例保留至少一层。清除由显式移除效果处理。
    pub(crate) fn check_stack_decrease(
        &self,
        id: ModifierId,
        source: UnitId,
        mode: StackMode,
        decrease: u32,
    ) -> Result<(), String> {
        if self
            .local_position(mode, source, id)
            .is_none_or(|i| self.instances[i].state.stacks <= decrease)
        {
            return Err("modifier stack decrease requires an existing positive remainder".into());
        }
        Ok(())
    }

    /// 一次定位决定叠层、替换和通知依据。调用方在绑定快照、同步面板后通知监听器。
    pub(crate) fn apply(
        &mut self,
        id: ModifierId,
        source: UnitId,
        amounts: impl Into<ModifierAmounts>,
        definition: &'a ModifierDefinition,
        values: ModifierValues,
        dot: Option<DotSnapshot>,
    ) -> (&mut ModifierInstance<'a>, InstallOutcome) {
        let mode = definition.stack_mode;
        let position = self.local_position(mode, source, id);
        let prior = position.map(|i| &self.instances[i]);
        let before = prior.map(|m| m.state.stacks);
        let amounts = amounts.into();
        let max_stacks = amounts.max_stacks.unwrap_or(definition.max_stacks);
        let state = ActiveModifier {
            id,
            source,
            stacks: prior
                .filter(|_| mode.accumulates())
                .map_or(amounts.stacks, |m| match amounts.stack_increment {
                    Some(delta) => m.state.stacks.saturating_add_signed(delta),
                    None => m.state.stacks.saturating_add(amounts.stacks),
                })
                .min(max_stacks),
            max_stacks,
            remaining_ticks: definition
                .lifetime
                .as_ref()
                .map(|l| amounts.duration_ticks.unwrap_or(l.ticks)),
        };
        let mut instance = ModifierInstance::new(state, definition, values);
        if let Some(snapshot) = dot {
            let serial = prior
                .and_then(|m| m.dot.as_deref())
                .filter(|dot| dot.snapshot.source == snapshot.source)
                .map(|dot| dot.serial)
                .unwrap_or_else(|| self.next_serial());
            instance.dot = Some(Box::new(ActiveDot {
                serial,
                ticked: false,
                snapshot,
            }));
        }
        let (installed, displaced) = self.install(position, instance);
        let change = InstallOutcome {
            before: before.filter(|_| displaced.is_none()),
            displaced,
        };
        (installed, change)
    }

    /// 原位安装保留槽号，返回实际写入的实例及需要按旧来源结算的独立实例。
    pub(crate) fn install(
        &mut self,
        position: Option<usize>,
        mut instance: ModifierInstance<'a>,
    ) -> (&mut ModifierInstance<'a>, Option<RemovedModifier>) {
        // 共享镜像随原件结算，全局叠层换源仍按加层处理。
        let mode = instance.definition.stack_mode;
        let prior = position.map(|i| &self.instances[i]);
        let displaced = prior
            .filter(|m| {
                mode == StackMode::ReplaceGlobal
                    && m.state.source != instance.state.source
                    && !m.shared()
            })
            .map(RemovedModifier::of);
        // 同源叠层和满层刷新沿用原实例，当前事件尚未执行的响应仍然有效。
        // 移除重加、转入和替换都要取得新序号。
        instance.serial = prior
            .filter(|m| mode.accumulates() && m.state.source == instance.state.source)
            .map(|m| m.serial)
            .unwrap_or_else(|| self.next_serial());
        // 以实例的实际贡献建索引，包括击破在结算时生成的限制。
        for &(property, value) in &instance.values {
            instance.groups |= PropertyGroup::of(property).bit();
            self.follow_up_blocked |= value > 0.
                && (property.restricts(Permission::Action)
                    || property.restricts(Permission::FollowUp));
        }
        for change in &instance.definition.properties {
            let property = change.property;
            self.tracks_timeline |= property.restricts(Permission::NaturalTurn);
            self.tracks_equipment_damage |=
                matches!(property, Property::EquipmentDamageBonus { .. });
            let binding = change.binding();
            match binding {
                PropertyBinding::Hit { .. } => self.tracks_hit_bonus = true,
                PropertyBinding::Conversion {
                    target: Attribute::Speed,
                    ..
                } => self.live_speed = true,
                _ => {}
            }
            if let Some(stat) = binding.attribute() {
                instance.attributes |= 1 << stat as u8;
            }
        }
        self.touched |= instance.attributes;
        self.groups |= instance.groups;
        self.currency_wars_revision += u64::from(instance.tracks(PropertyGroup::CurrencyWars));
        let index = position.unwrap_or(self.instances.len());
        if let Some(i) = position {
            let old = &mut self.instances[i];
            instance.slot = old.slot;
            if old.serial == instance.serial && instance.link.is_none() {
                instance.dynamic_values = std::mem::take(&mut old.dynamic_values);
            }
            *old = instance;
        } else {
            instance.slot = ModifierSlot(instance.serial);
            self.instances.push(instance);
        }
        (&mut self.instances[index], displaced)
    }

    /// 接收原件的层数和剩余时间，返回换源时被替换的独立副本。
    pub(crate) fn receive(
        &mut self,
        rule: &'a MemospriteStatusLink,
        source: &ModifierInstance<'a>,
    ) -> Option<RemovedModifier> {
        let position =
            self.refresh_position(source.definition.stack_mode, source.state.source, |m| {
                m.linked_by(rule)
            });
        let mut copy =
            ModifierInstance::new(source.state, source.definition, source.values.clone());
        copy.linked_installation = source.installation();
        copy.link = Some(rule);
        copy.healing = source.healing.clone();
        // 独立副本保留原件的施加面板，变量从本次传递取得初值，此后双方各自写入。
        if rule.mode == StatusLinkMode::Copy {
            copy.damage_snapshot.clone_from(&source.damage_snapshot);
            copy.dynamic_values.clone_from(&source.dynamic_values);
        }
        self.install(position, copy).1
    }

    /// 仅改变已有实例的层数，保留快照和时钟，并让依赖层数的属性重新计算。
    pub(crate) fn add_existing_stacks(
        &mut self,
        key: ModifierId,
        source: Option<UnitId>,
        amount: u32,
    ) -> Entries<StackGain> {
        let mut gains = Entries::Empty;
        for mark in self
            .instances
            .iter_mut()
            .filter(|m| m.matches_unshared(key, source))
        {
            let old = mark.state.stacks;
            mark.add_stacks(amount);
            if old != mark.state.stacks {
                gains.push(StackGain {
                    installation: mark.installation(),
                    state: mark.state,
                    amount: mark.state.stacks - old,
                });
                mark.invalidate_stats(&mut self.speed_dirty, &mut self.currency_wars_revision);
            }
        }
        gains
    }

    /// 同源原位刷新继续同步原槽位的时钟，独立实例仅跟随当初接收的那次安装。
    fn copy_lifetime(&self, mirror: &mut ModifierInstance<'_>) -> bool {
        let linked = mirror.linked_installation;
        let Some(index) = self.slot_position(linked.slot) else {
            return false;
        };
        let original = &self.instances[index];
        if !original.is_from(mirror.state.id, mirror.state.source)
            || (mirror.definition.stack_mode == StackMode::Independent
                && original.installation() != linked)
        {
            return false;
        }
        mirror.state.remaining_ticks = original.state.remaining_ticks;
        true
    }

    /// 纯计时不接收新实例，也不提前撤下尚在替换或移除流程中的镜像。
    pub(crate) fn sync_lifetimes(&mut self, rule: &MemospriteStatusLink, source: &Self) {
        for mirror in self.instances.iter_mut().filter(|m| m.linked_by(rule)) {
            source.copy_lifetime(mirror);
        }
    }

    /// 共享状态随原件计时和撤销。按已接收的实例号同步实际增量，保留抵抗刷新造成的层数差。
    pub(crate) fn sync_shared(
        &mut self,
        rule: &MemospriteStatusLink,
        source: Option<&Self>,
        gains: &[StackGain],
    ) -> bool {
        let mut changed = false;
        self.instances.retain_mut(|m| {
            if !m.linked_by(rule) {
                return true;
            }
            let present = source.is_some_and(|book| book.copy_lifetime(m));
            if present {
                let linked = m.linked_installation;
                // add_existing_stacks 沿槽号递增的顺序记录增量，拒收的刷新不能带来新层数。
                let Ok(index) = gains.binary_search_by_key(&linked, |gain| gain.installation)
                else {
                    return true;
                };
                m.add_stacks(gains[index].amount);
            }
            changed = true;
            m.invalidate_stats(&mut self.speed_dirty, &mut self.currency_wars_revision);
            present
        });
        changed
    }

    /// 按状态编号和施加者实例查找持续伤害快照。
    pub fn dot_snapshot(&self, id: ModifierId, source: UnitId) -> Option<&DotSnapshot> {
        self.instances
            .iter()
            .filter(|instance| instance.state.id == id)
            .filter_map(|instance| instance.dot.as_deref().map(|dot| &dot.snapshot))
            .find(|snapshot| snapshot.source == source)
    }

    /// 统一按来源读取生效的实例。属性、弱点和负面状态计数包含链接贡献。
    pub(crate) fn instances_from(
        &self,
        source: Option<UnitId>,
    ) -> impl Iterator<Item = &ModifierInstance<'a>> {
        self.instances
            .iter()
            .filter(move |m| source.is_none_or(|id| m.state.source == id))
    }

    /// 互斥替换仅作用于本地实例，链接由原持有者控制。
    pub(crate) fn group(&self, group: u32) -> Option<&ModifierInstance<'a>> {
        self.instances_from(None)
            .find(|m| m.link.is_none() && m.definition.stack_mode == StackMode::ReplaceGroup(group))
    }

    /// 按状态表顺序读取同名非共享实例。指定来源时仍保留该来源的全部独立实例。
    pub(crate) fn matching_states(
        &self,
        id: ModifierId,
        source: Option<UnitId>,
    ) -> impl Iterator<Item = ActiveModifier> + '_ {
        self.instances
            .iter()
            .filter(move |m| m.matches_unshared(id, source))
            .map(|m| m.state)
    }

    /// 读取指定来源首个非共享实例的层数和计时状态。
    pub(crate) fn active_from(&self, id: ModifierId, source: UnitId) -> Option<ActiveModifier> {
        self.matching_states(id, Some(source)).next()
    }

    /// 读取指定来源首个非共享实例的层数。无实例与已有零层实例分别处理。
    pub(crate) fn stacks_from(&self, id: ModifierId, source: UnitId) -> Option<u32> {
        self.active_from(id, source).map(|m| m.stacks)
    }

    pub(crate) fn has_source(&self, id: ModifierId, source: UnitId) -> bool {
        self.stacks_from(id, source).is_some()
    }

    /// 按 ID 和可选来源移除状态，返回移除数量和是否需要刷新生命上限。
    pub fn remove(
        &mut self,
        id: ModifierId,
        source: Option<UnitId>,
        on_removed: impl FnMut(&ModifierInstance<'a>),
    ) -> (usize, bool) {
        self.remove_matching(|m| m.matches_unshared(id, source), on_removed)
    }

    /// 调用方在同一次借用中选定本地实例或可驱散副本。保留其余实例的响应顺序。
    pub(crate) fn remove_at(
        &mut self,
        index: usize,
        on_removed: impl FnOnce(&ModifierInstance<'a>),
    ) -> (usize, bool) {
        let m = self.instances.remove(index);
        on_removed(&m);
        m.invalidate_stats(&mut self.speed_dirty, &mut self.currency_wars_revision);
        (1, m.definition.tracks_hp())
    }

    /// 一次位移只摘除当时响应延后的本地状态及独立副本。回调在整批摘除后执行。
    pub(crate) fn remove_on_delay(
        &mut self,
        on_removed: impl FnMut(&ModifierInstance<'a>),
    ) -> (usize, bool) {
        self.remove_matching(
            |m| !m.shared() && m.positive(Property::RemoveOnDelay),
            on_removed,
        )
    }

    /// 与全属性引爆共用实际周期伤害判定。清除整批实例后再由调用方通知。
    pub(crate) fn remove_dots(
        &mut self,
        on_removed: impl FnMut(&ModifierInstance<'a>),
    ) -> (usize, bool) {
        self.remove_matching(|m| !m.shared() && m.dot_element().is_some(), on_removed)
    }

    fn remove_matching(
        &mut self,
        mut matches: impl FnMut(&mut ModifierInstance<'a>) -> bool,
        mut on_removed: impl FnMut(&ModifierInstance<'a>),
    ) -> (usize, bool) {
        let before = self.instances.len();
        let mut tracks_hp = false;
        self.instances.retain_mut(|m| {
            if !matches(m) {
                return true;
            }
            on_removed(m);
            m.invalidate_stats(&mut self.speed_dirty, &mut self.currency_wars_revision);
            tracks_hp |= m.definition.tracks_hp();
            false
        });
        (before - self.instances.len(), tracks_hp)
    }

    /// 只消费本次已实际结算的周期。到期与显式移除共用实例摘除和面板失效规则。
    /// 额外的持有者时钟与实际事件共用一次遍历，按施加者计时的状态只消费实际事件。
    pub(crate) fn tick(
        &mut self,
        event: BattleEvent,
        subject: Option<UnitId>,
        owner_is_subject: bool,
        extra_owner_ticks: &[BattleEvent],
        on_expire: impl FnMut(&ModifierInstance<'a>),
    ) -> (usize, bool) {
        self.remove_matching(
            |m| {
                (m.ticks_on(event, subject, owner_is_subject)
                    || owner_is_subject
                        && extra_owner_ticks
                            .iter()
                            .any(|&extra| m.ticks_on(extra, None, true)))
                    && m.dot
                        .as_mut()
                        .is_none_or(|dot| std::mem::take(&mut dot.ticked))
                    && m.break_tick
                        .as_mut()
                        .is_none_or(|tick| std::mem::take(&mut tick.ticked))
                    && m.healing
                        .as_mut()
                        .is_none_or(|heal| match &mut heal.trigger {
                            HealingTrigger::Turn { phase } => {
                                matches!(std::mem::take(phase), TurnHealingPhase::Resolved)
                            }
                            HealingTrigger::Hit | HealingTrigger::LimitedHit { .. } => true,
                        })
                    && m.step_lifetime()
            },
            on_expire,
        )
    }

    /// 统一覆盖驱散、自然到期与替换。暂时没有合法目标时继续等待。
    pub(crate) fn follow_up_recovered(&self) -> bool {
        self.follow_up_blocked
            && !self.restricted(Permission::Action)
            && !self.restricted(Permission::FollowUp)
    }

    pub(crate) fn acknowledge_follow_up_recovery(&mut self) {
        self.follow_up_blocked = false;
    }

    /// 状态移除后仍可保留组标记，查询时始终以活动实例为准。
    fn tracks(&self, group: PropertyGroup) -> bool {
        self.groups & group.bit() != 0 && !self.instances.is_empty()
    }

    /// 只跳过不含该组的实例。组内别名和首层规则由查询方判断，遍历顺序与快照一致。
    fn contributions(
        &self,
        group: PropertyGroup,
    ) -> impl Iterator<Item = (&ModifierInstance<'a>, Property, f64)> {
        let instances = if self.tracks(group) {
            self.instances.as_slice()
        } else {
            &[]
        };
        instances
            .iter()
            .filter(move |m| m.tracks(group))
            .flat_map(|m| m.values.iter().map(move |&(p, v)| (m, p, v)))
    }

    /// 强制执行本人的回合招式时，助战无法代替该招式，终结技仍沿用原控制权。
    pub(crate) fn automatic_turn(&self) -> bool {
        self.contributions(PropertyGroup::Turn)
            .any(|(_, p, v)| p == Property::AutomaticTurn && v > 0.)
    }

    pub(crate) fn damage_hp_floor(&self, max_hp: f64) -> f64 {
        if !self.tracks(PropertyGroup::HpFloor) {
            return 0.;
        }
        self.instances
            .iter()
            .flat_map(|m| m.values.iter())
            .filter_map(|&(p, v)| (p == Property::DamageHpFloor).then_some(v))
            .fold(0., f64::max)
            .min(1.)
            * max_hp
    }

    /// 任一有效来源均可限制权限。
    pub(crate) fn restricted(&self, permission: crate::model::Permission) -> bool {
        if matches!(permission, Permission::Timeline | Permission::NaturalTurn)
            && !self.tracks_timeline
        {
            return false;
        }
        self.contributions(PropertyGroup::Restrictions)
            .any(|(_, p, v)| v > 0. && p.restricts(permission))
    }

    pub(crate) fn immune(&self, kind: crate::model::StatusKind) -> bool {
        self.contributions(PropertyGroup::Immunity)
            .any(|(_, p, v)| matches!(p, Property::Immunity(k) if k.includes(kind)) && v > 0.)
    }

    /// 逐个返回持续伤害实例。普通状态与击破状态按同一规则计数，层数不增加实例数。
    pub(crate) fn dots(&self) -> impl Iterator<Item = &ModifierInstance<'a>> {
        self.instances.iter().filter(|m| m.dot_element().is_some())
    }

    pub(crate) fn has_dot(&self, element: Element) -> bool {
        self.instances.iter().any(|m| m.matches_dot(element))
    }

    /// 结算时读取目标状态，普通攻击与持续伤害共用。
    pub(crate) fn bonus_against_dot(&self, target: &ModifierBook<'_>) -> Result<f64, String> {
        self.conditional_damage_bonus(
            |p| matches!(p, Property::DamageBonusAgainstDot(e) if target.has_dot(e)),
        )
    }

    /// 按持续伤害或弱点条件筛选增伤，条件随目标与命中时点变化。
    pub(crate) fn conditional_damage_bonus(
        &self,
        active: impl Fn(Property) -> bool + Copy,
    ) -> Result<f64, String> {
        self.sum_matching(PropertyGroup::ConditionalDamage, active)
    }

    /// 合计指定属性的逐层贡献和首层贡献，非有限合计返回错误。
    #[inline]
    pub fn delta(&self, property: Property) -> Result<f64, String> {
        self.sum_matching(PropertyGroup::of(property), |p| {
            p == property
                || (property == Property::DotVulnerability && p == Property::DotVulnerabilityOnce)
                || (property == Property::MaxHpRatio && p.hp_threshold_met(self.current_speed))
        })
    }

    pub(crate) fn source_delta(&self, property: Property, source: UnitId) -> f64 {
        let group = PropertyGroup::of(property);
        if !self.tracks(group) {
            return 0.;
        }
        self.instances_from(Some(source))
            .filter(|m| m.tracks(group))
            .map(|m| {
                m.values
                    .iter()
                    .filter_map(|&(p, v)| (p == property).then_some(v * f64::from(m.state.stacks)))
                    .sum::<f64>()
            })
            .sum()
    }

    fn sum_matching(
        &self,
        group: PropertyGroup,
        active: impl Fn(Property) -> bool,
    ) -> Result<f64, String> {
        let value: f64 = self
            .contributions(group)
            .filter(|&(_, p, _)| active(p))
            .map(|(m, p, v)| match p {
                Property::DotVulnerabilityOnce | Property::DamageBonusTaken => v,
                _ => v * f64::from(m.state.stacks),
            })
            .sum();
        if !value.is_finite() {
            return Err("nonfinite modifier property sum".into());
        }
        Ok(value)
    }

    /// 无视弱点的削韧比例在技能和状态之间取最高值。
    pub(crate) fn ignore_weakness_ratio(&self, mut ratio: f64) -> Result<f64, String> {
        for (_, property, value) in self.contributions(PropertyGroup::IgnoreWeakness) {
            if property == Property::IgnoreWeaknessRatio {
                if !(0.0..=1.0).contains(&value) {
                    return Err("invalid ignore weakness ratio".into());
                }
                ratio = ratio.max(value);
            }
        }
        Ok(ratio)
    }

    /// 按实例顺序收集本段适用的转化倍率。broken 表示段首实际破韧状态，独立于结界。
    pub(crate) fn super_break_grants(&self, broken: bool) -> Result<SuperBreakGrants, String> {
        let mut grants = SuperBreakGrants::default();
        for (instance, property, value) in self.contributions(PropertyGroup::SuperBreak) {
            let grouped = match property {
                Property::SuperBreak | Property::TeamSuperBreak => None,
                Property::SuperBreakBrokenOnly if broken => None,
                Property::SkillSuperBreak => Some(&mut grants.skill),
                Property::AttackSuperBreak => Some(&mut grants.trace),
                _ => continue,
            };
            let ratio = value * f64::from(instance.state.stacks);
            if !ratio.is_finite() || ratio < 0. {
                return Err("invalid super break multiplier".into());
            }
            if let Some(total) = grouped {
                *total += ratio;
            } else if ratio > 0. {
                if property == Property::TeamSuperBreak {
                    grants.team.push((instance.state.source, ratio));
                } else {
                    grants.segment.push(ratio);
                }
            }
        }
        Ok(grants)
    }

    pub(crate) fn reduction_disabled(&self) -> bool {
        self.contributions(PropertyGroup::DisableReduction)
            .any(|(m, p, v)| m.state.stacks > 0 && p == Property::DisableDamageReduction && v > 0.)
    }

    pub(crate) fn stack_retention(&self) -> f64 {
        self.contributions(PropertyGroup::Reduction)
            .filter(|&(_, p, _)| p == Property::DamageReduction)
            .map(|(m, _, value)| (1.0 - value).powf(f64::from(m.state.stacks)))
            .product()
    }

    /// 合并面板和活动状态的承伤倍率。
    pub fn damage_retention(&self, base: f64) -> Result<f64, String> {
        Ok(crate::math::damage_retention(base)? * self.stack_retention())
    }

    /// 按种类查询任一来源的活动状态。
    pub(crate) fn contains(&self, id: ModifierId) -> bool {
        self.instances.iter().any(|m| m.state.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(property: Property) -> ModifierDefinition {
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 5,
            lifetime: None,
            properties: vec![PropertyChange {
                property,
                value: Expression::Constant { value: 0.25 },
            }],
        }
    }

    #[test]
    fn global_stack_refreshes_source_lifetime_and_contribution() -> Result<(), String> {
        let property = Property::InsertCritDamage;
        let mut bonus = definition(property);
        bonus.stack_mode = StackMode::AddGlobal;
        bonus.lifetime = Some(Lifetime {
            event: BattleEvent::NormalTurnStartEnd,
            unit: TickUnit::Owner,
            ticks: 3,
        });
        let mut book = ModifierBook::default();
        let id = ModifierId(0);
        let (first, _) = book.apply(
            id,
            UnitId(0),
            2,
            &bonus,
            ModifierValues::One((property, 0.25)),
            None,
        );
        first.state.remaining_ticks = Some(1);
        let first_serial = first.serial;
        let (second, change) = book.apply(
            id,
            UnitId(1),
            2,
            &bonus,
            ModifierValues::One((property, 0.5)),
            None,
        );
        assert!(change.displaced.is_none());
        assert_eq!(change.before, Some(2));
        assert_eq!(second.state.source, UnitId(1));
        assert_eq!(second.state.stacks, 4);
        assert_eq!(second.state.remaining_ticks, Some(3));
        assert_ne!(second.serial, first_serial);
        let second_serial = second.serial;
        assert_eq!(book.instances.len(), 1);
        assert_eq!(book.delta(property)?, 2.);
        let (third, _) = book.apply(
            id,
            UnitId(1),
            3,
            &bonus,
            ModifierValues::One((property, 0.5)),
            None,
        );
        assert_eq!(third.state.stacks, 5);
        assert_eq!(third.serial, second_serial);
        assert_eq!(book.remove(id, Some(UnitId(0)), |_| {}).0, 0);
        assert_eq!(book.remove(id, Some(UnitId(1)), |_| {}).0, 1);
        Ok(())
    }

    #[test]
    fn grouped_queries_follow_aliases_stacks_and_live_speed() -> Result<(), String> {
        let once = Property::DotVulnerabilityOnce;
        let speed = Property::MaxHpRatioAboveSpeed { threshold: 100 };
        let dot = definition(once);
        let hp = definition(speed);
        let mut book = ModifierBook::default();
        let source = UnitId(0);
        book.apply(
            ModifierId(0),
            source,
            3,
            &dot,
            ModifierValues::One((once, 0.25)),
            None,
        );
        book.apply(
            ModifierId(1),
            source,
            2,
            &hp,
            ModifierValues::One((speed, 0.25)),
            None,
        );
        assert_eq!(book.delta(Property::DotVulnerability)?, 0.25);
        assert_eq!(book.delta(Property::IndependentDotBonus)?, 0.);
        book.update_speed_steps(100.);
        assert_eq!(book.delta(Property::MaxHpRatio)?, 0.);
        book.update_speed_steps(101.);
        assert_eq!(book.delta(Property::MaxHpRatio)?, 0.5);
        book.apply(
            ModifierId(1),
            source,
            2,
            &hp,
            ModifierValues::One((speed, 0.25)),
            None,
        );
        assert_eq!(book.delta(Property::MaxHpRatio)?, 1.);
        book.update_speed_steps(99.);
        assert_eq!(book.delta(Property::MaxHpRatio)?, 0.);
        Ok(())
    }

    #[test]
    fn copied_status_takes_an_independent_snapshot_on_each_delivery() {
        let definition = definition(Property::InsertCritDamage);
        let rule = MemospriteStatusLink {
            memosprite: UnitId(2),
            modifier: "power".into(),
            direction: crate::model::StatusLinkDirection::OwnerToSprite,
            mode: StatusLinkMode::Copy,
        };
        let mut from = ModifierBook::default();
        let mut to = ModifierBook::default();
        let (source, _) = from.apply(
            ModifierId(0),
            UnitId(0),
            1,
            &definition,
            ModifierValues::Empty,
            None,
        );
        let key = crate::variables::ValueKey::from("charge");
        source.dynamic_values.insert(key.clone(), 2.);
        to.receive(&rule, source);
        assert_eq!(to.instances[0].dynamic_values[&key], 2.);
        to.instances[0].dynamic_values.insert(key.clone(), 7.);
        assert_eq!(source.dynamic_values[&key], 2.);
        source.dynamic_values.insert(key.clone(), 3.);
        assert_eq!(to.instances[0].dynamic_values[&key], 7.);
        to.receive(&rule, source);
        assert_eq!(to.instances.len(), 1);
        assert_eq!(to.instances[0].dynamic_values[&key], 3.);
    }

    #[test]
    fn transfer_and_removal_read_only_current_instances() -> Result<(), String> {
        let property = Property::InsertCritDamage;
        let bonus = definition(property);
        let other = definition(Property::InsertDamageBonus);
        let id = ModifierId(0);
        let mut from = ModifierBook::default();
        let (instance, _) = from.apply(
            id,
            UnitId(0),
            2,
            &bonus,
            ModifierValues::One((property, 0.25)),
            None,
        );
        let mut to = ModifierBook::default();
        to.install(None, instance.clone());
        to.apply(
            ModifierId(1),
            UnitId(1),
            1,
            &other,
            ModifierValues::One((Property::InsertDamageBonus, 0.25)),
            None,
        );
        assert_eq!(to.delta(property)?, 0.5);
        assert_eq!(to.remove(id, None, |_| {}).0, 1);
        assert_eq!(to.delta(property)?, 0.);
        assert_eq!(to.delta(Property::InsertDamageBonus)?, 0.25);
        assert_eq!(from.delta(property)?, 0.5);
        Ok(())
    }
}
