//! 状态类别、权限和概率参数。
use super::UnitId;

/// 施放期间队伍面板允许登记终结技的范围。登记后的动作等待当前施放结束。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum InputPermission {
    /// 允许所有满足施放条件的单位登记。
    Open,
    /// 当前技能占用操作面板。
    Exclusive,
    /// 隐藏其他队友面板，保留指定队友的登记权限。
    HideCustom {
        /// 可登记的队友。该队友未参战时为空。
        registrant: Option<UnitId>,
    },
}

impl InputPermission {
    /// 按组装时绑定的参战者身份筛选可登记者。资源和行动权限由引擎另行检查。
    pub fn allows_registration(self, actor: UnitId) -> bool {
        match self {
            Self::Open => true,
            Self::Exclusive => false,
            Self::HideCustom { registrant } => registrant == Some(actor),
        }
    }
}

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
    /// 禁止敌方普攻、战技和终结技主动选为主目标。随机命中和范围波及仍然有效。
    PrimaryTarget,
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

/// [`super::Effect::DispelMatching`] 对单个可驱散实例检查的附加条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum DispelFilter {
    /// 控制类状态，包含被归为控制的击破效果。
    Control,
    /// 实例当前提供的正值限制。暂停行动轴也禁止行动。
    Restricts(Permission),
    /// 由弱点击破施加的状态。移除状态后保留韧性和已发生的行动推迟。
    WeaknessBreak,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Chance<T = f64> {
    /// 固定概率，范围 0 至 1。
    Fixed(T),
    /// 基础概率可超过 100%，按效果命中和抵抗调整。
    Base(T),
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
