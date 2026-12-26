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

/// 同一套装合并为一条，只接收已激活的二件或四件效果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct RelicSetBuild {
    pub id: RelicSetId,
    pub pieces: u8,
}

/// 一位队员的完整输入。账号提供静态面板和已激活套装，场景按输入顺序分配身份。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct UnitDefinition {
    pub stats: Stats,
    pub initial_hp: f64,
    /// 缺省时使用实际形态的入场能量，显式零值会保留。
    pub initial_energy: Option<f64>,
    pub character: CharacterConfig,
    pub light_cone: Option<LightConeBuild>,
    /// 最多两套外圈和一套位面饰品。四件套只传一条。
    pub relic_sets: [Option<RelicSetBuild>; 3],
}

impl UnitDefinition {
    /// 按角色编号和面板创建满生命、无光锥和套装的单位。
    pub fn new(id: u32, stats: Stats) -> Self {
        Self {
            initial_hp: stats.max_hp,
            stats,
            initial_energy: None,
            character: CharacterConfig::new(id),
            light_cone: None,
            relic_sets: [None; 3],
        }
    }

    /// 供队伍联动和具名场景参数按转化前的输入下标引用队员。
    pub fn ally_key(slot: usize) -> String {
        format!("ally.{slot}")
    }

    pub(super) fn create_unit(&self, index: usize) -> Unit {
        Unit {
            id: Self::ally_key(index),
            stats: self.stats.clone(),
            initial_hp: self.initial_hp,
            initial_energy: 0.,
            max_energy: 0.,
            revival: None,
            actions: Vec::new(),
        }
    }
    pub(super) fn bind(&self, unit: &Unit) -> CharacterBuild {
        CharacterBuild {
            owner: unit.id.clone(),
            config: self.character.clone(),
            initial_energy: self.initial_energy,
        }
    }
}

/// 诊断场景随队员保存展示名称。回放按编号与已装好的规则执行。
#[cfg(feature = "diagnostics")]
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct UnitNames {
    character: String,
    light_cone: Option<String>,
    relic_sets: [Option<String>; 3],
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
    /// 诊断场景显示的光锥名称。
    #[cfg(feature = "diagnostics")]
    pub name: &'static str,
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
    /// 诊断场景显示的套装名称。
    #[cfg(feature = "diagnostics")]
    pub name: &'static str,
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
    pub(super) fn validate(&self, unit: &UnitDefinition) -> Result<(), String> {
        let build = &unit.character;
        if !unit.initial_hp.is_finite()
            || !(0.0..=unit.stats.max_hp).contains(&unit.initial_hp)
            || unit
                .initial_energy
                .is_some_and(|e| !e.is_finite() || e < 0.)
        {
            return Err(format!("invalid starting resources for {}", build.id));
        }
        if let Some(cone) = unit.light_cone {
            if !(1..=5).contains(&cone.superimposition) {
                return Err(format!(
                    "invalid light cone superimposition {} for {:?}",
                    cone.superimposition, build.id
                ));
            }
            self.cone(cone.id)?;
        }
        let (mut cavern, mut planar) = (4u8, 2u8);
        for (i, set) in unit.relic_sets.iter().enumerate() {
            let Some(set) = set else { continue };
            if !matches!(set.pieces, 2 | 4)
                || unit.relic_sets[..i]
                    .iter()
                    .flatten()
                    .any(|s| s.id == set.id)
            {
                return Err(format!("invalid or duplicate relic set {}", set.id.raw()));
            }
            let slots = match self.relic(set.id)?.kind {
                RelicKind::Cavern => &mut cavern,
                RelicKind::Planar => &mut planar,
            };
            *slots = slots
                .checked_sub(set.pieces)
                .ok_or_else(|| format!("too many relic pieces for {:?}", build.id))?;
        }
        Ok(())
    }
    pub(super) fn install(
        &self,
        scene: &mut Scenario,
        index: usize,
        build: &CharacterBuild,
        reg: &CharacterRegistration,
        unit: Option<&UnitDefinition>,
        after_install: &mut setup::AfterInstall,
    ) -> Result<UnitDefinition, String> {
        let row = scene.mechanics.ally_row(index);

        let light_cone = unit.and_then(|u| u.light_cone);
        let mut relic_sets = unit.map(|u| u.relic_sets).unwrap_or_default();
        relic_sets.sort_by_key(|s| s.map_or(u32::MAX, |s| u32::from(s.id.raw())));
        #[cfg(feature = "diagnostics")]
        let mut names = UnitNames {
            character: reg.name.into(),
            light_cone: None,
            relic_sets: Default::default(),
        };
        if let Some(cone) = light_cone {
            let rule = self.cone(cone.id)?;
            #[cfg(feature = "diagnostics")]
            {
                names.light_cone = Some(rule.name.into());
            }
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
        for (slot, &set) in relic_sets.iter().flatten().enumerate() {
            let rule = self.relic(set.id)?;
            #[cfg(feature = "diagnostics")]
            {
                names.relic_sets[slot] = Some(rule.name.into());
            }
            (rule.install)(
                &mut UnitSetup::new(
                    index,
                    UnitSource::RelicSet(set.id),
                    &scene.allies[index],
                    &mut scene.mechanics,
                    after_install,
                ),
                set,
            )
            .map_err(|err| {
                format!(
                    "ally {index} relic set #{}, id {}: {err}",
                    slot + 1,
                    set.id.raw()
                )
            })?;
        }
        #[cfg(feature = "diagnostics")]
        scene
            .mechanics
            .characters
            .names
            .insert(build.owner.clone(), names);
        let ally = &scene.allies[index];
        let mut character = build.config.clone();
        character.id = reg.id;
        Ok(UnitDefinition {
            stats: unit.map_or(&ally.stats, |u| &u.stats).clone(),
            initial_hp: unit.map_or(ally.initial_hp, |u| u.initial_hp),
            initial_energy: build.initial_energy,
            character,
            light_cone,
            relic_sets,
        })
    }
}

impl Scenario {
    /// 读取最终友方下标对应的养成。固定队友、未参战角色和越界下标返回空。
    pub fn unit_definition(&self, index: usize) -> Option<&UnitDefinition> {
        self.mechanics.characters.units.get(index)?.1.as_ref()
    }
}

impl CharacterRules {
    pub(super) fn validate_units(&self, scene: &Scenario) -> Result<(), String> {
        if self.units.is_empty() && !self.lineup_installed {
            return Ok(());
        }
        if self.lineup_installed && self.units.is_empty() && !scene.allies.is_empty() {
            return Err(
                "missing unit records: reassemble the lineup and export the scenario again".into(),
            );
        }
        if self.units.len() != scene.allies.len() || !self.lineup_installed {
            return Err("unit lineup length mismatch".into());
        }
        for (i, (owner, entry)) in self.units.iter().enumerate() {
            if scene.allies[i].id != *owner {
                return Err(format!("invalid owner at {i}"));
            }
            if let Some(u) = entry {
                if !scene.is_participant(i) || character_registration(u.character.id).is_none() {
                    return Err(format!("invalid unit at {i}"));
                }
            }
        }
        Ok(())
    }
}
