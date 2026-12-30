//! 单位的静态面板、初始资源与复活配置。
use super::*;
use std::fmt;

/// 本场战斗中一个单位实例的稳定编号。
///
/// 移动、暂离、复活和首领原地转阶段保留编号。退场后重新召唤的忆灵或敌方部件取得新编号。
/// 在观测和战果中按 `id` 查找实例。提交操作时，[`crate::decision::Operation::actor`]
/// 是当前观测中的位置，手动指定主目标则传入本编号。
///
/// 用 [`Condition::TargetLife`] 查询当前的 [`UnitLifeState`]。
/// 普通治疗和保命延续本次生命。实际复活或转阶段会开始新的生命，
/// [`Effect::AtHitEnd`] 等待的旧命中任务会复查登记时的生命和共享生命池。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(transparent)
)]
pub struct UnitId(pub usize);

impl UnitId {
    /// 从战斗实例编号构造身份。构造时不检查实例是否在场。
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    /// 返回实例编号的整数值。
    pub const fn index(self) -> usize {
        self.0
    }
}

impl fmt::Display for UnitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// [`Condition::TargetLife`] 在求值时读取的单个实例状态。多种可接受状态可用 [`Condition::Any`] 组合。
/// 各状态反映模拟中的当前结算步骤，复活或转阶段后同一实例可以重新存活。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum UnitLifeState {
    /// 在场且存活，包含不可选和无法行动的单位。
    Alive,
    /// 生命归零，仍在场等待死亡判定。共生部位跟随生命池主体。
    PendingDeath,
    /// 生命归零且已离开待判定窗口，仍保留场上位置。包括死亡回调和等待转阶段期间。
    Down,
    /// 入场后已释放位置，如召回的忆灵。原位置被复用时仍指原实例。
    Departed,
}

/// Effective values, already composed by the caller. No account data is guessed.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct Stats {
    /// 单位等级，参与攻击方的防御乘区。
    pub level: u16,
    /// 生命上限，作为生命倍率、治疗封顶与复活的基数。
    pub max_hp: f64,
    /// 静态攻击力。
    pub attack: f64,
    /// 静态防御力或本击目标防御。
    pub defense: f64,
    /// 当前或入场速度，等待 AV 等于剩余距离除以速度。
    pub speed: f64,
    /// 加权随机选敌使用的正嘲讽权重。
    pub taunt: f64,
    /// 逐命中暴击概率，比例以小数表示。
    pub crit_rate: f64,
    /// 暴击伤害加成，暴击倍率为一加此值。
    pub crit_damage: f64,
    /// 加法增伤池的比例贡献。
    pub damage_bonus: f64,
    /// 攻击方携带的有效减防比例。
    pub defense_reduction: f64,
    /// 攻击方无视防御的比例。
    pub defense_ignore: f64,
    /// 目标抗性或按元素关联的完整抗性。
    pub resistance: f64,
    /// 攻击方的抗性穿透。
    pub resistance_penetration: f64,
    /// 目标易伤比例。
    pub vulnerability: f64,
    /// 目标减伤比例，保留倍率为一减此值。
    pub damage_reduction: f64,
    /// 已解析的独立倍率，中性值为一。
    pub independent_multiplier: f64,
    /// 目标是否处于韧性击破状态。
    pub toughness_broken: bool,
    /// 施放者的治疗加成。
    pub healing_bonus: f64,
    /// 接受者的受治疗加成。
    pub incoming_healing_bonus: f64,
    /// 施放者的护盾加成。
    pub shield_bonus: f64,
}

/// 一份即时复活规则。每个受益单位独立计算剩余次数，恢复量受可恢复生命上限约束。
///
/// 货币战争的整队规则通过 [Mechanics::currency_wars_revival] 提供。
/// 个人规则用于免罚复活或个别覆盖。个人正罚时要求玩法显式安装倒计时。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct Revival {
    /// 初始可用复活次数。
    pub charges: u8,
    /// 每次复活恢复的生命上限比例。
    pub hp_fraction: f64,
    /// 每次请求扣除的 AV，复活时最多扣光当前轮余额。
    pub av_penalty: f64,
}

impl Revival {
    /// 用于 currency_wars_revival，安装倒计时，仅允许有个人规则的单位复活。
    pub const INDIVIDUAL_ONLY: Self = Self {
        charges: 0,
        hp_fraction: 1.,
        av_penalty: 0.,
    };
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 本场参战单位的静态定义与入场资源。
pub struct Unit {
    /// 本场战斗中的稳定实例身份。
    pub id: UnitId,
    /// 组装完成的静态面板。
    pub stats: Stats,
    /// 入场生命值。
    pub initial_hp: f64,
    /// 入场能量。
    pub initial_energy: f64,
    /// 能量上限。
    pub max_energy: f64,
    /// 可选的即时复活规则。
    pub revival: Option<Revival>,
    /// First affordable action wins, with ultimates considered at action boundaries.
    pub actions: Vec<Action>,
}

/// 传递方向以持有状态的单位为起点，保留原施加者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum StatusLinkDirection {
    OwnerToSprite,
    SpriteToOwner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum StatusLinkMode {
    /// 跟随原状态计时、移除和忆灵退场。原件刷新被拒收时，镜像保留已有层数和属性，寿命跟随原件。
    Shared,
    /// 传递成功后独立计时和移除。拒收下一次刷新时，已有副本继续按自己的剩余寿命计时。
    Copy,
}

/// 入场时传递已有状态，后续在原状态施加或刷新成功时传递。
/// 轮到每个接收者时复查原件、在场状态和接收资格。传递期间成功重施同一原件时，
/// 新的传递接手尚未处理的同一接收者，独立叠层各自传递。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct MemospriteStatusLink {
    pub memosprite: UnitId,
    pub modifier: String,
    pub direction: StatusLinkDirection,
    pub mode: StatusLinkMode,
}

/// 忆灵从主人处继承的属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum InheritedStat {
    CurrencyWars(InheritedCurrencyWarsStat),
    MaxHp,
    /// 提高上限，入场能量仍使用模板中的绝对点数。
    MaxEnergy,
    Speed,
    Attack,
    Defense,
    CritRate,
    CritDamage,
    DamageBonus,
    HealingBonus,
    EnergyRegenRate,
    BreakEffect,
    Taunt,
    DefenseReduction,
    DefenseIgnore,
    Resistance,
    ResistancePenetration,
    Vulnerability,
    DamageReduction,
    IndependentMultiplier,
    IncomingHealingBonus,
    ShieldBonus,
    EffectHit,
    EffectRes,
    ControlRes,
    BreakEfficiency,
    SuperBreakBonus,
    BreakVulnerability,
    /// 指定元素的额外增伤，独立于通用增伤。
    ElementDamageBonus(crate::elements::Element),
    /// 指定元素面板中的抗性，独立于通用抗性继承。
    ElementResistance(crate::elements::Element),
}

/// 货币战争专属面板中的可继承属性。前后台强度分别读取对应站位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum InheritedCurrencyWarsStat {
    FrontStrengthBonus,
    BackStrengthBonus,
    DamageBonus,
    BasicBonus,
    DotBonus,
    BreakBonus,
    LuckyHitRate,
    LuckyHitDamage,
    /// 按比例继承主人独立倍率超出或低于 1 的部分，与自身独立增幅相加。
    IndependentBonus,
    DamageReduction,
    FrontStrengthBase,
    BackStrengthBase,
    Correction,
}

/// 主人属性的读取时机。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum InheritanceMode {
    /// 每次新实例入场时固定。
    Snapshot,
    /// 随主人当前有效属性变化。
    Dynamic,
}

/// 在忆灵自己的面板上加上主人对应有效属性乘以非负有限比例。
/// 回能倍率和独立乘区继承相对 1 的增量。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct MemospriteInheritance {
    pub stat: InheritedStat,
    pub mode: InheritanceMode,
    pub ratio: f64,
}

/// 动态忆灵模板。组装方提供自身面板和站位。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct Memosprite {
    pub owner: UnitId,
    pub unit: Unit,
    pub position: BattlePosition,
    /// 主人未能即时复活时是否同时撤下忆灵。
    pub dismiss_on_owner_death: bool,
    pub currency_wars: Option<CurrencyWarsPanel>,
}

/// An allied traditional summon created at battle start for a living owner.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct TraditionalSummon {
    /// Stable instance ID, distinct from all units and other summons in the battle.
    pub id: String,
    /// 初始阵容中常规友方的战斗实例身份。
    pub owner: UnitId,
    /// 行动条速度须为有限正数，攻击结算读取主人的战斗属性。
    pub speed: f64,
    /// Resource-free follow-up executed automatically on the summon's natural turn.
    pub action: Action,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 一方共享的战技点初值与上限。
pub struct SkillPoints {
    /// 一方初始共享战技点。
    pub initial: u8,
    /// 一方战技点上限。
    pub maximum: u8,
}
