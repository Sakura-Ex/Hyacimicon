//! 状态类别、权限和概率参数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Permission {
    Action,
    /// 限制期间禁止行动并暂停本人的自然行动条。召唤物轴和关联计时条继续推进。
    Timeline,
    /// 暂停本人的自然行动条，保留终结技等插入动作。
    NaturalTurn,
    /// 禁止持有者与其召唤物拉动其他友方的行动条，仍可拉动自身。
    AdvanceOthers,
    /// 接受行动提前和立即就绪。自然计时和行动延后独立结算。
    ReceiveAdvance,
    /// 拒绝其他单位造成的行动提前与立即就绪，保留本人提前。
    ExternalAdvance,
    /// 拒绝行动延后，包括击破和状态附带的推迟。自然计时保持原速。
    ReceiveDelay,
    Skill,
    Ultimate,
    FollowUp,
    /// 限制期间命中持有者的伤害无法暴击。每个受击者独立判断。
    ReceiveCritical,
    /// 禁止接受治疗。被阻止的治疗不产生治疗量、溢出或治疗事件。
    ReceiveHealing,
    Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum StatusKind {
    Buff,
    Debuff,
    Control,
}

impl StatusKind {
    /// 负面效果包含控制类。
    pub(crate) fn includes(self, kind: Self) -> bool {
        self == kind || (self == Self::Debuff && kind == Self::Control)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Chance {
    /// 固定概率，范围 0 至 1。
    Fixed(f64),
    /// 基础概率可超过 100%，按效果命中和抵抗调整。
    Base(f64),
}

impl Chance {
    pub(crate) fn validate(self) -> Result<(), String> {
        match self {
            Self::Fixed(p) if (0.0..=1.0).contains(&p) => Ok(()),
            Self::Base(p) if p.is_finite() && p >= 0.0 => Ok(()),
            _ => Err(format!("invalid effect probability {self:?}")),
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct StatusRule {
    pub kind: StatusKind,
    pub dispellable: bool,
    /// 省略表示直接施加，仍检查免疫。
    pub chance: Option<Chance>,
}
