//! 属性读写约定。基本区含开战面板和普通增益，与角色白值分开。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Attribute {
    Speed,
    Attack,
    Defense,
    CritRate,
    CritDamage,
    DamageBonus,
    HealingBonus,
    /// 常规回能倍率，默认 1.0。额外 20% 配置为加成 0.2。
    EnergyRegenRate,
    /// 由状态提供的击破特攻，含开战状态。比例用小数表示。
    BreakEffect,
    Taunt,
    DefenseReduction,
    DefenseIgnore,
    Resistance,
    ResistancePenetration,
    Vulnerability,
    /// 仅持有者造成伤害时计入受击方易伤区的加成。
    OutgoingVulnerability,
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
    Elation,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Read {
    #[default]
    Basic,
    Total,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Layer {
    Basic,
    #[default]
    Extra,
}

impl Layer {
    pub(crate) fn included(self, read: Read) -> bool {
        self == Self::Basic || read == Read::Total
    }
}
