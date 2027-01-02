//! 用状态的安装和移除控制技能槽及费用。登记入口见 [super::Mechanics::skill_overrides]。

/// 绑定同一单位的状态与主动技能槽。用 [super::Effect::ApplyModifier] 生效，
/// 按来源撤销、驱散或自然到期时恢复上一层。每个字段各取最近安装且仍生效的值。
///
/// ```
/// use battle_core::model::{Mechanics, SkillOverride, UnitId};
/// let mut rules = Mechanics::default();
/// rules.skill_overrides.entry(UnitId(0)).or_default().push(SkillOverride {
///     modifier: "form".into(), slot: "base".into(),
///     replacement: Some("enhanced".into()), sp_cost: Some(0), energy_cost: None,
/// });
/// assert_eq!(rules.skill_overrides[&UnitId(0)][0].sp_cost, Some(0));
/// ```
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct SkillOverride {
    /// 作用域由本单位持有的同名状态控制。多个来源分别有效。
    pub modifier: String,
    /// 原始动作名。动作表内必须唯一，支持普攻、战技和终结技。
    pub slot: String,
    /// 同类替代动作名。仅作为替代项出现在原槽的位置，取得自身的选人规则和效果。
    pub replacement: Option<String>,
    /// 战技点标价。零为免耗，省略则沿用外层标价或当前形态自身的费用。
    pub sp_cost: Option<u8>,
    /// 常规能量标价，须有限且非负。独立终结技余额沿用自身的费用。
    pub energy_cost: Option<f64>,
}
