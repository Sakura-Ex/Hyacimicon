//! 选择状态贡献写入的属性区和表达式读取的范围。
//!
//! 用 [`Attribute`] 指定属性，给转化或快照指定 [`Layer`]，再由表达式的 [`Read`]
//! 决定哪些贡献参与本次计算。基本区包含开战面板和普通增益，按白值计算的加成另取白值。
//! 例如，先按基本区攻击力计算共享加成，结算伤害时再读取包含共享加成的总攻击力。
//!
//! ```
//! use battle_core::{expression::Expression, mechanics::attributes::{Attribute, Read}};
//!
//! let attack = Expression::attribute(Attribute::Attack);
//! assert!(matches!(attack, Expression::Attribute { read: Read::Basic, .. }));
//! let total = Expression::Attribute { stat: Attribute::Attack, read: Read::Total };
//! // 单独提供变量查询无法取得战斗单位的面板。
//! assert!(total.evaluate(&|_| None).is_err());
//! ```

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 表达式查询或状态修改的面板项。比例以小数表示，例如 `0.2` 表示 20%。
pub enum Attribute {
    /// 行动轴使用的速度，固定加成按速度点数填写。
    Speed,
    /// 攻击力点数，普通固定加成直接加到面板上。
    Attack,
    /// 防御力点数，减防和无视防御在伤害公式中另计。
    Defense,
    /// 暴击概率。基本区超过 100% 的部分可供状态转化。
    CritRate,
    /// 暴击时额外增加的伤害比例，暴击倍率为一加该值。
    CritDamage,
    /// 通用增伤比例，特定攻击类型的增伤在命中时另计。
    DamageBonus,
    /// 施加者的治疗加成，与目标的受治疗加成相加。
    HealingBonus,
    /// 常规回能倍率，默认 1.0。额外 20% 配置为加成 0.2。
    EnergyRegenRate,
    /// 由状态提供的击破特攻，含开战状态。比例用小数表示。
    BreakEffect,
    /// 参与选敌的仇恨权重。
    Taunt,
    /// 攻击方提供的减防比例。
    DefenseReduction,
    /// 攻击方无视防御的比例，与减防相加。
    DefenseIgnore,
    /// 受击方通用抗性，结算时再扣除抗性穿透。
    Resistance,
    /// 攻击方通用抗性穿透。
    ResistancePenetration,
    /// 持有者受击时计入的通用易伤。
    Vulnerability,
    /// 仅持有者造成伤害时计入受击方易伤区的加成。
    OutgoingVulnerability,
    /// 承伤减免比例，0.2 表示保留 80% 伤害。
    DamageReduction,
    /// 独立伤害倍率，1.0 表示保持原值。
    IndependentMultiplier,
    /// 持有者接受治疗时的加成。
    IncomingHealingBonus,
    /// 施加者提供的护盾量加成。
    ShieldBonus,
    /// 施加状态时的效果命中加成。
    EffectHit,
    /// 抵抗状态的效果抵抗。
    EffectRes,
    /// 抵抗控制类状态的额外抗性。
    ControlRes,
    /// 主动削韧量的效率加成。
    BreakEfficiency,
    /// 持有者造成的超击破伤害加成。
    SuperBreakBonus,
    /// 持有者受到击破伤害时额外计入的易伤。
    BreakVulnerability,
    /// 欢愉度，基础值为零。
    Elation,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 属性表达式的读取范围。向自身攻击力额外区写入实时转化时，可读取基本区攻击力。
/// 递归读取同一属性的总值会导致求值失败。
pub enum Read {
    /// 默认读取基本区，排除额外区的快照和转化。
    #[default]
    Basic,
    /// 合并基本区与额外区。
    Total,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 快照和实时转化的写入位置。求值时机由 [`crate::modifiers::Property`] 决定。
pub enum Layer {
    /// 两种读取范围都能看到这项贡献。
    Basic,
    /// 默认位置，仅 [`Read::Total`] 能读到这项贡献。
    #[default]
    Extra,
}

impl Layer {
    pub(crate) fn included(self, read: Read) -> bool {
        self == Self::Basic || read == Read::Total
    }
}
