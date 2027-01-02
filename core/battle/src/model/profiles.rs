//! 场景显式提供的角色身份与动作选人规则。
use crate::elements::Element;
use std::collections::BTreeMap;

/// 队伍规则使用的命途。未配置命途的特殊单位不参与同命途计数。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum BattlePath {
    Abundance,
    Destruction,
    Hunt,
    Erudition,
    Harmony,
    Nihility,
    Preservation,
    Remembrance,
    Elation,
}

/// 技能面向的主要对象，供 [`super::Condition::Audience`] 等规则判断。
///
/// 复合技能可在 [`BattleProfile::audiences`] 按动作名指定。友方扩散以一名队友为中心，
/// 默认归入 [`Self::SingleAlly`]，整招范围由 [`super::Action::target_pattern`] 查询。
/// 需要改变实际候选时配置动作的选区或 [`super::Mechanics::ally_target_actions`]。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum SkillAudience {
    /// 仅自身。
    Caster,
    /// 指定一名队友，允许同时影响邻位。
    SingleAlly,
    /// 全队。
    Team,
    /// 敌方。
    Opponent,
}

/// 实例使用的基础身份、战斗属性与选人规则。阵容角色、忆灵可分别设置。
///
/// 组装者按实际形态提供数据。同阵营的开战者由调用方标记，缺省时由具体战斗规则决定替补对象。
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct BattleProfile {
    /// 规则使用的角色编号，独立于战斗实例编号。
    pub character: u32,
    /// 角色命途。
    pub path: Option<BattlePath>,
    /// 默认伤害属性。
    pub element: Element,
    /// 是否由该角色开战。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub opener: bool,
    /// 建场时按动作名为各动作表的同名槽位和无槽动作指定施放对象。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub audiences: BTreeMap<String, SkillAudience>,
    /// 建场时按名称标记强化普攻，同名的其他动作种类保持原分类。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub enhanced_basics: Vec<String>,
}
impl BattleProfile {
    /// 建立没有指定开战者与特殊动作的基础身份。
    ///
    /// ```
    /// use battle_core::{elements::Element,model::{BattlePath,BattleProfile}};
    /// let p=BattleProfile::new(1, Some(BattlePath::Hunt), Element::Wind);
    /// assert_eq!(p.character,1);
    /// ```
    pub fn new(character: u32, path: Option<BattlePath>, element: Element) -> Self {
        Self {
            character,
            path,
            element,
            opener: false,
            audiences: BTreeMap::new(),
            enhanced_basics: vec![],
        }
    }
}
