//! 将账号面板、角色养成和装备规则组装成参战单位。
//!
//! 按原阵容顺序创建 [`UnitDefinition`]，连同 [`UnitCatalog`] 交给
//! [`crate::model::Scenario::install_units`]。转化后用最终友方下标调用
//! [`crate::model::Scenario::unit_definition`] 读取装配记录。
use super::*;
use std::num::NonZeroU16;

/// 遗器套装的游戏编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct RelicSetId(NonZeroU16);

impl RelicSetId {
    /// 接受任意非零编号，零返回 `None`。装配时再查找对应套装规则。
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
    /// 套装编号。同一队员的三个条目中只能出现一次。
    pub id: RelicSetId,
    /// 激活档位。外圈填 2 或 4，位面饰品填 2，散件省略。
    pub pieces: u8,
}

/// 一位队员的完整输入，包含账号算好的静态面板和本场养成。
///
/// 用 [`Self::new`] 创建队员，再覆盖受损生命、入场能量和装备。
/// [`crate::model::Scenario::install_units`] 按输入位置生成实例 ID，同角色的多份输入各有独立身份。
///
/// # 示例
///
/// 让克拉拉以半血、零能量入场。这里仅装配友方，省略敌方波次。
///
/// ```
/// use battle_core::content::{TeamBuild, UnitCatalog, UnitDefinition};
/// use battle_core::model::{Scenario, SkillPoints, Stats};
/// let stats = Stats {
///     level: 80, max_hp: 3000., attack: 1500., defense: 900., speed: 100., taunt: 1.,
///     crit_rate: 0., crit_damage: 0., damage_bonus: 0., defense_reduction: 0.,
///     defense_ignore: 0., resistance: 0., resistance_penetration: 0., vulnerability: 0.,
///     damage_reduction: 0., independent_multiplier: 1., toughness_broken: false,
///     healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
/// };
/// let mut scene = Scenario {
///     mechanics: Default::default(), max_av: 1000., max_actions: 100,
///     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
///     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
///     allies: vec![], waves: vec![],
/// };
/// let mut clara = UnitDefinition::new(1107, stats);
/// clara.initial_hp *= 0.5;
/// clara.initial_energy = Some(0.);
/// scene.install_units(&[clara], TeamBuild::default(), UnitCatalog::default()).unwrap();
///
/// assert_eq!(scene.allies[0].id, UnitDefinition::ally_key(0));
/// assert_eq!(scene.allies[0].initial_hp, 1500.);
/// assert_eq!(scene.allies[0].initial_energy, 0.);
/// assert_eq!(scene.unit_definition(0).unwrap().character.id, 1107);
/// assert!(scene.unit_definition(1).is_none());
/// ```
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct UnitDefinition {
    /// 账号已合并静态加成的面板。运营装备回调可继续调整场景中的面板。
    pub stats: Stats,
    /// 入场生命点数，须为有限值，范围为零至输入面板的生命上限，含两端。
    pub initial_hp: f64,
    /// 入场能量点数。缺省时通常使用实际形态的入场值，显式零值会保留。
    /// 指定值须有限且非负，准备参战角色时再检查实际形态的能量上限。
    pub initial_energy: Option<f64>,
    /// 角色编号和本场养成。装配记录中的编号对应转化后实际安装的形态。
    pub character: CharacterConfig,
    /// 已装备的光锥。`None` 表示未装备，命途不符时保留装备记录。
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

    /// 按从零开始的输入下标生成 `ally.<下标>`，供队伍联动和具名场景参数引用。
    /// 转化移除前面的队员时，留场者保留原 ID。已有具名队友使用场景中的实例 ID。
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
    /// 前台角色的实际命途须与指定命途相同。缺少命途时跳过被动。
    Front(CharacterPath),
    /// 任意后台参战者，匹配时无需检查命途。
    Back,
}

/// 一个光锥编号对应一条安装规则。回调读取叠影等级，登记战斗效果。
#[derive(Clone, Copy)]
pub struct LightConeRule {
    /// 诊断场景显示的光锥名称。
    #[cfg(feature = "diagnostics")]
    pub name: &'static str,
    /// 与队员光锥编号匹配的目录键。
    pub id: LightConeId,
    /// 按转化后的站位和形态判断被动是否生效。
    pub target: LightConeTarget,
    /// 为每位匹配的持有者调用一次。按叠影等级登记被动，返回错误会撤销本次整队装配。
    pub install: fn(&mut UnitSetup<'_>, LightConeBuild) -> Result<(), String>,
}

/// 外圈四件和位面饰品两件分别计数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelicKind {
    /// 外圈遗器，各套合计至多四件。
    Cavern,
    /// 位面饰品，至多一套两件。
    Planar,
}

/// 每个已成套来源安装一次，四件时由同一回调处理两档效果。
#[derive(Clone, Copy)]
pub struct RelicSetRule {
    /// 诊断场景显示的套装名称。
    #[cfg(feature = "diagnostics")]
    pub name: &'static str,
    /// 与队员套装编号匹配的目录键。
    pub id: RelicSetId,
    /// 决定装配校验时占用哪类槽位。
    pub kind: RelicKind,
    /// 按传入件数登记所有已激活档位。失败时错误附带最终友方下标、排序后从一开始的序号和套装编号。
    pub install: fn(&mut UnitSetup<'_>, RelicSetBuild) -> Result<(), String>,
}

/// 装配期间借用的光锥和套装规则表。全队都未装备时可用空的默认目录。
///
/// 转化前逐人校验，每个穿戴的编号在对应表中须恰好匹配一条规则，包括命途不符的光锥。
/// 全队角色安装后，按最终友方下标逐人安装匹配的光锥，再按编号升序安装该人的套装。
/// 全部成功后才绑定队伍联动。回调返回错误时丢弃场景副本，回调写入的外部状态由调用方处理。
///
/// # 示例
///
/// 用两个示例编号登记自定义被动。光锥和套装可各自使用同名变量，四件套一次登记两档效果。
/// 示例光锥在装备者的终结技结束时，按攻击白值增加 20% 攻击力。
/// 每次装备者回合结束扣一次计数，扣满两次到期。再次触发刷新计数。
///
/// ```
/// use battle_core::content::*;
/// use battle_core::expression::Expression;
/// use battle_core::model::{ActionKind, BattleEvent, Effect, Target, Trigger};
/// use battle_core::modifiers::{
///     Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
/// };
/// use battle_core::variables::VariableRegistrar;
/// # use battle_core::model::{Scenario, SkillPoints, Stats};
/// # let stats = Stats {
/// #     level: 80, max_hp: 3000., attack: 1500., defense: 900., speed: 100., taunt: 1.,
/// #     crit_rate: 0., crit_damage: 0., damage_bonus: 0., defense_reduction: 0.,
/// #     defense_ignore: 0., resistance: 0., resistance_penetration: 0., vulnerability: 0.,
/// #     damage_reduction: 0., independent_multiplier: 1., toughness_broken: false,
/// #     healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
/// # };
/// # let mut scene = Scenario {
/// #     mechanics: Default::default(), max_av: 1000., max_actions: 100,
/// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     allies: vec![], waves: vec![],
/// # };
/// let cone = LightConeId::new(1).unwrap();
/// let set = RelicSetId::new(1).unwrap();
/// let catalog = UnitCatalog {
///     light_cones: &[LightConeRule {
///         #[cfg(feature = "diagnostics")]
///         name: "示例光锥",
///         id: cone,
///         target: LightConeTarget::Front(CharacterPath::Destruction),
///         install: |setup, build| {
///             assert_eq!(setup.source(), UnitSource::LightCone);
///             assert!(!setup.unit().actions.is_empty());
///             setup.variable("stacks", f64::from(build.superimposition))?;
///             let boost = setup.register_modifier("boost", ModifierDefinition {
///                 stack_mode: StackMode::ReplaceBySource,
///                 max_stacks: 1,
///                 lifetime: Some(Lifetime {
///                     event: BattleEvent::TurnEnd, unit: TickUnit::Owner, ticks: 2,
///                 }),
///                 properties: vec![PropertyChange {
///                     property: Property::AttackAddedRatio,
///                     value: Expression::Constant { value: 0.20 },
///                 }],
///             }, None)?;
///             let ultimates: Vec<_> = setup.unit().actions.iter()
///                 .filter(|a| a.kind == ActionKind::Ultimate)
///                 .map(|a| a.id.clone()).collect();
///             for action in ultimates {
///                 let mut trigger = Trigger::new(setup.owner(), BattleEvent::ActionEnd, vec![
///                     Effect::AddModifier {
///                         id: boost.clone(), target: Target::SelfUnit,
///                         stacks: Expression::Constant { value: 1.0 },
///                     },
///                 ]);
///                 trigger.subject = Some(setup.owner().to_owned());
///                 trigger.action = Some(action);
///                 setup.add_trigger_at(0, trigger)?;
///             }
///             Ok(())
///         },
///     }],
///     relic_sets: &[RelicSetRule {
///         #[cfg(feature = "diagnostics")]
///         name: "示例外圈",
///         id: set,
///         kind: RelicKind::Cavern,
///         install: |setup, build| {
///             assert_eq!(setup.source(), UnitSource::RelicSet(build.id));
///             setup.variable("stacks", 2.)?;
///             if build.pieces == 4 {
///                 setup.variable("bonus", 1.)?;
///             }
///             Ok(())
///         },
///     }],
/// };
/// let mut clara = UnitDefinition::new(1107, stats);
/// clara.light_cone = Some(LightConeBuild { id: cone, superimposition: 3 });
/// clara.relic_sets[2] = Some(RelicSetBuild { id: set, pieces: 4 });
/// scene.install_units(&[clara], TeamBuild::default(), catalog).unwrap();
///
/// let values = &scene.mechanics.dynamic_values["ally.0"];
/// assert_eq!(values[&"cone.stacks".into()], 3.);
/// assert!(scene.mechanics.triggers.iter().any(|t|
///     t.subject.as_deref() == Some("ally.0") && t.event == BattleEvent::ActionEnd
///     && matches!(&t.effects[..], [Effect::AddModifier { id, .. }] if id == "unit.0.cone.boost")
/// ));
/// assert_eq!(values[&"relic.1.stacks".into()], 2.);
/// assert_eq!(values[&"relic.1.bonus".into()], 1.);
/// assert_eq!(scene.unit_definition(0).unwrap().relic_sets[0].unwrap().id, set);
/// ```
#[derive(Default, Clone, Copy)]
pub struct UnitCatalog<'a> {
    /// 按光锥编号查找，目标命途和站位用于决定是否调用安装函数。
    pub light_cones: &'a [LightConeRule],
    /// 按套装编号查找，外圈和位面饰品共用这张表。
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
    /// 读取最终友方下标对应的装配记录。装配前、固定队友、未参战角色和越界下标返回空。
    ///
    /// 套装按编号升序排列，空位在末尾。能量保留输入的可选值。
    /// 通过单位定义装配时，面板和生命保留输入值。查看运营装备调整后的入场值请读取
    /// [`Self::allies`] 中相同下标的单位。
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
