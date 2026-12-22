use super::*;
use crate::characters::remembrance::aglaea::assembly;
use crate::currency_wars::characters::remembrance::aglaea;

/// 技能填写星魂加级前的账号等级。默认采用 4.7 试用等级。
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

pub const AGLAEA_BASIC: &str = "aglaea.basic";
pub const AGLAEA_SKILL: &str = "aglaea.skill";
pub const AGLAEA_ULTIMATE: &str = "aglaea.ultimate";
pub const AGLAEA_ENHANCED_BASIC: &str = "aglaea.enhanced_basic";
pub const GARMENTMAKER_SKILL: &str = "garmentmaker.skill";

impl Scenario {
    pub fn add_aglaea(&mut self, owner: &str, stars: u8, build: AglaeaBuild) -> Result<(), String> {
        self.assemble_individual(owner, |scene| {
            aglaea::install_build(scene, stars, build, false)
        })
    }

    pub fn add_base_aglaea(&mut self, owner: &str, build: AglaeaBuild) -> Result<(), String> {
        self.assemble_individual(owner, |scene| assembly::install_build(scene, build, false))
    }
}

/// UnitResult.dynamic_values 中阿格莱雅的剑锋（百分点）与剑舞层数。
pub const AGLAEA_EDGE: &str = "aglaea.edge";
pub const AGLAEA_LAYERS: &str = "aglaea.layers";
/// 主人记录衣匠天赋层数（含离场保留值），在场衣匠记录当前层数。
pub const AGLAEA_SPEED_STACKS: &str = "aglaea.speed_stacks";
/// 敌人身上是否有生效的间隙织线，1 为有，0 为无。
pub const AGLAEA_THREAD: &str = "aglaea.thread";
