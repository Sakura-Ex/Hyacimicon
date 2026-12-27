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

/// 技能面向的主要对象。复合技能可按招式名显式声明。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum SkillAudience {
    /// 仅自身。
    Caster,
    /// 己方单体，实际施放对象由动作主目标确定。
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
    /// 按动作名覆盖自动识别的施放对象。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub audiences: BTreeMap<String, SkillAudience>,
    /// 由角色规则确认的强化普攻动作名。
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
