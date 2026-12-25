//! 队员只在装配时按场景名称匹配。运行时按最终友方下标读取养成。
use super::*;
use std::num::NonZeroU16;

/// 遗器套装的游戏编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct RelicSetId(NonZeroU16);

impl RelicSetId {
    /// 零没有对应的套装。
    pub const fn new(raw: u16) -> Option<Self> {
        match NonZeroU16::new(raw) {
            Some(id) => Some(Self(id)),
            None => None,
        }
    }
    /// 返回配置表编号。
    pub const fn raw(self) -> u16 {
        self.0.get()
    }
}

/// 同一套装合并为一条，件数包含尚未激活效果的散件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct RelicSetBuild {
    pub id: RelicSetId,
    pub pieces: u8,
}

/// 单位养成。角色提供场景名称，账号层负责六个槽位和静态面板。
#[derive(Clone, Debug)]
pub struct UnitBuild {
    pub character: CharacterBuild,
    pub light_cone: Option<LightConeBuild>,
    pub relic_sets: Vec<RelicSetBuild>,
}

impl From<CharacterBuild> for UnitBuild {
    fn from(character: CharacterBuild) -> Self {
        Self {
            character,
            light_cone: None,
            relic_sets: Vec::new(),
        }
    }
}

/// 装配结果。下标和单位内来源共同定位一件光锥或一组套装。
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct UnitInstance {
    pub owner: String,
    /// 实际安装的角色或玩法形态编号。
    pub character_id: u32,
    pub light_cone: Option<LightConeBuild>,
    pub relic_sets: Vec<RelicSetBuild>,
}

/// 前台按实际命途激活被动，后台光锥使用独立规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightConeTarget {
    Front(CharacterPath),
    Back,
}

/// 一个光锥编号对应一条安装规则。回调读取叠影等级，登记战斗效果。
#[derive(Clone, Copy)]
pub struct LightConeRule {
    pub id: LightConeId,
    pub target: LightConeTarget,
    pub install: fn(&mut UnitSetup<'_>, LightConeBuild) -> Result<(), String>,
}

/// 外圈四件和位面饰品两件分别计数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelicKind {
    Cavern,
    Planar,
}

/// 每个已成套来源安装一次，四件时由同一回调处理两档效果。
#[derive(Clone, Copy)]
pub struct RelicSetRule {
    pub id: RelicSetId,
    pub kind: RelicKind,
    pub install: fn(&mut UnitSetup<'_>, RelicSetBuild) -> Result<(), String>,
}

/// 仅在装配期间借用。传入的装备编号须有唯一规则。
#[derive(Default, Clone, Copy)]
pub struct UnitCatalog<'a> {
    pub light_cones: &'a [LightConeRule],
    pub relic_sets: &'a [RelicSetRule],
}

fn unique<T>(mut rules: impl Iterator<Item = T>, kind: &str, id: u16) -> Result<T, String> {
    let rule = rules.next().ok_or_else(|| format!("unknown {kind} {id}"))?;
    if rules.next().is_some() {
        return Err(format!("duplicate {kind} rule {id}"));
    }
    Ok(rule)
}

impl UnitCatalog<'_> {
    fn cone(&self, id: LightConeId) -> Result<&LightConeRule, String> {
        unique(
            self.light_cones.iter().filter(|r| r.id == id),
            "light cone",
            id.raw(),
        )
    }
    fn relic(&self, id: RelicSetId) -> Result<&RelicSetRule, String> {
        unique(
            self.relic_sets.iter().filter(|r| r.id == id),
            "relic set",
            id.raw(),
        )
    }
    pub(super) fn validate(&self, unit: &UnitBuild) -> Result<(), String> {
        let build = &unit.character;
        if let Some(cone) = unit.light_cone {
            if !(1..=5).contains(&cone.superimposition) {
                return Err(format!(
                    "invalid light cone superimposition {} for {:?}",
                    cone.superimposition, build.owner
                ));
            }
            self.cone(cone.id)?;
        }
        let (mut cavern, mut planar) = (4u8, 2u8);
        for (i, set) in unit.relic_sets.iter().enumerate() {
            if set.pieces == 0 || unit.relic_sets[..i].iter().any(|s| s.id == set.id) {
                return Err(format!("empty or duplicate relic set {}", set.id.raw()));
            }
            let slots = match self.relic(set.id)?.kind {
                RelicKind::Cavern => &mut cavern,
                RelicKind::Planar => &mut planar,
            };
            *slots = slots
                .checked_sub(set.pieces)
                .ok_or_else(|| format!("too many relic pieces for {:?}", build.owner))?;
        }
        Ok(())
    }
    pub(super) fn install(
        &self,
        scene: &mut Scenario,
        index: usize,
        build: &CharacterBuild,
        reg: &CharacterRegistration,
        unit: Option<&UnitBuild>,
        after_install: &mut setup::AfterInstall,
    ) -> Result<UnitInstance, String> {
        let row = scene.mechanics.ally_row(index);

        let light_cone = unit.and_then(|u| u.light_cone);
        let mut relic_sets = unit.map(|u| u.relic_sets.clone()).unwrap_or_default();
        relic_sets.sort_by_key(|s| s.id);
        if let Some(cone) = light_cone {
            let rule = self.cone(cone.id)?;
            let target = match row {
                BattleRow::Front => reg.path.map(LightConeTarget::Front),
                BattleRow::Back => Some(LightConeTarget::Back),
            };
            if Some(rule.target) == target {
                (rule.install)(
                    &mut UnitSetup::new(
                        index,
                        UnitSource::LightCone,
                        &scene.allies[index],
                        &mut scene.mechanics,
                        after_install,
                    ),
                    cone,
                )?;
            }
        }
        for &set in &relic_sets {
            if set.pieces >= 2 {
                (self.relic(set.id)?.install)(
                    &mut UnitSetup::new(
                        index,
                        UnitSource::RelicSet(set.id),
                        &scene.allies[index],
                        &mut scene.mechanics,
                        after_install,
                    ),
                    set,
                )?;
            }
        }
        Ok(UnitInstance {
            owner: build.owner.clone(),
            character_id: reg.id,
            light_cone,
            relic_sets,
        })
    }
}

impl Scenario {
    /// 读取最终友方下标对应的养成。固定队友、未参战角色和越界下标返回空。
    pub fn unit_instance(&self, index: usize) -> Option<&UnitInstance> {
        self.mechanics.characters.units.get(index)?.as_ref()
    }
}

impl CharacterRules {
    pub(super) fn validate_units(&self, scene: &Scenario) -> Result<(), String> {
        if self.units.is_empty() && !self.lineup_installed {
            return Ok(());
        }
        if self.units.len() != scene.allies.len() || !self.lineup_installed {
            return Err("unit lineup length mismatch".into());
        }
        for (i, entry) in self.units.iter().enumerate() {
            if let Some(u) = entry {
                if scene.allies[i].id != u.owner
                    || !scene.is_participant(i)
                    || character_registration(u.character_id).is_none()
                {
                    return Err(format!("invalid unit at {i}"));
                }
            }
        }
        Ok(())
    }
}
