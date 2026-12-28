//! 阿格莱雅和衣匠共用的养成输入、动作键与观测键。
use crate::content::prelude::*;
/// 技能填写星魂加级前的账号等级。默认读取队伍通用的技能等级与行迹配置。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default)
)]
pub struct AglaeaBuild {
    pub eidolons: u8,
    pub technique: bool,
    pub basic_level: u8,
    pub skill_level: u8,
    pub ultimate_level: u8,
    pub talent_level: u8,
    pub memosprite_skill_level: u8,
    pub memosprite_talent_level: u8,
    /// 至高之姿期间按双方速度提高攻击力。
    pub point_b1: bool,
    /// 衣匠消失时保留至多一层速度提高。
    pub point_b2: bool,
    /// 入战时能量补至上限的一半。
    pub point_b3: bool,
    /// 启用削韧时提供击破面板，阿格莱雅与衣匠共用。
    pub break_damage: Option<BreakDamage>,
}

impl Default for AglaeaBuild {
    fn default() -> Self {
        Self::from_levels(SkillLevels::default(), Traces::default())
    }
}

impl AglaeaBuild {
    pub(crate) fn from_levels(l: SkillLevels, traces: Traces) -> Self {
        Self {
            eidolons: 0,
            technique: false,
            basic_level: l.basic,
            skill_level: l.skill,
            ultimate_level: l.ultimate,
            talent_level: l.talent,
            memosprite_skill_level: l.memosprite_skill,
            memosprite_talent_level: l.memosprite_talent,
            point_b1: traces.b1,
            point_b2: traces.b2,
            point_b3: traces.b3,
            break_damage: None,
        }
    }
}

impl AglaeaBuild {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.eidolons > 6
            || [
                self.basic_level,
                self.memosprite_skill_level,
                self.memosprite_talent_level,
            ]
            .iter()
            .any(|level| !(1..=6).contains(level))
            || [self.skill_level, self.ultimate_level, self.talent_level]
                .iter()
                .any(|level| !(1..=10).contains(level))
        {
            return Err("invalid Aglaea eidolon or skill level".into());
        }
        if let Some(b) = self.break_damage {
            b.validate_panel()?;
        }
        Ok(())
    }
}

/// 主人与衣匠的动作通过同一张表解析。数值由联动状态持有，输出战斗结果时才写入观测。
pub(crate) mod weaving_keys {
    use crate::content::prelude::{ActionKey, VariableKey};

    pub(crate) const BASIC: ActionKey = ActionKey::new("aglaea.basic");
    pub(crate) const SKILL: ActionKey = ActionKey::new("aglaea.skill");
    pub(crate) const ULTIMATE: ActionKey = ActionKey::new("aglaea.ultimate");
    pub(crate) const ENHANCED: ActionKey = ActionKey::new("aglaea.enhanced_basic");
    pub(crate) const SPRITE_SKILL: ActionKey = ActionKey::new("garmentmaker.skill");

    /// 以下动作只用于结算来源和倒计时，不进入可选动作表。
    pub(crate) const TRACE: ActionKey = ActionKey::new("aglaea.trace");
    pub(crate) const TECHNIQUE: ActionKey = ActionKey::new("aglaea.technique");
    pub(crate) const EXIT: ActionKey = ActionKey::new("garmentmaker.exit");
    pub(crate) const COUNTDOWN: ActionKey = ActionKey::new("countdown");

    pub(crate) const SPEED_STACKS: VariableKey = VariableKey::new(0, "aglaea.speed_stacks");
    pub(crate) const EDGE: VariableKey = VariableKey::new(1, "aglaea.edge");
    pub(crate) const LAYERS: VariableKey = VariableKey::new(2, "aglaea.layers");
    pub(crate) const THREAD: VariableKey = VariableKey::new(3, "aglaea.thread");

    /// 仅识别本体和衣匠的可执行动作，其他角色的通知仍参与剑舞的连续行动判定。
    pub(crate) fn action(name: &str) -> Option<ActionKey> {
        match name {
            super::AGLAEA_BASIC => Some(BASIC),
            super::AGLAEA_SKILL => Some(SKILL),
            super::AGLAEA_ULTIMATE => Some(ULTIMATE),
            super::AGLAEA_ENHANCED_BASIC => Some(ENHANCED),
            super::GARMENTMAKER_SKILL => Some(SPRITE_SKILL),
            _ => None,
        }
    }
}

/// 阿格莱雅的普通攻击。
pub const AGLAEA_BASIC: &str = weaving_keys::BASIC.name();
/// 召唤或治疗衣匠的战技。
pub const AGLAEA_SKILL: &str = weaving_keys::SKILL.name();
/// 进入或刷新至高之姿的终结技。
pub const AGLAEA_ULTIMATE: &str = weaving_keys::ULTIMATE.name();
/// 至高之姿下由主人发起的连携普攻。
pub const AGLAEA_ENHANCED_BASIC: &str = weaving_keys::ENHANCED.name();
/// 衣匠独立回合使用的忆灵技。
pub const GARMENTMAKER_SKILL: &str = weaving_keys::SPRITE_SKILL.name();

/// 货币战争主人当前的剑锋，单位为百分点。
pub const AGLAEA_EDGE: &str = weaving_keys::EDGE.name();
/// 货币战争主人当前的剑舞层数。
pub const AGLAEA_LAYERS: &str = weaving_keys::LAYERS.name();
/// 主人记录衣匠天赋层数（含离场保留值），在场衣匠记录当前层数。
pub const AGLAEA_SPEED_STACKS: &str = weaving_keys::SPEED_STACKS.name();
/// 敌人身上是否有生效的间隙织线，1 为有，0 为无。
pub const AGLAEA_THREAD: &str = weaving_keys::THREAD.name();
