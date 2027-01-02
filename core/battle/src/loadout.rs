//! 把外部登记的角色和装备规则装入已有场景。调用方先填好阵容、波次、站位、
//! 基础属性和最终静态面板，再用 [Catalog::install] 一次提交本批装配。
//! 返回值按本场 [UnitId] 保存装备和激活记录。运行时直接读取 [Mechanics]。
//!
//! ```
//! use battle_core::{elements::Element, loadout::*, model::*};
//! let id = CharacterId::new(7).unwrap();
//! let mut catalog = Catalog::default();
//! catalog.character(id, Some(BattlePath::Hunt), Element::Wind, |setup| {
//!     setup.mechanics.register_trigger(Trigger::new(setup.owner(), BattleEvent::BattleStart,
//!         vec![Effect::Energy { amount: 1., target: Target::SelfUnit }]));
//!     Ok(())
//! })?;
//! let build = Loadout::new(UnitId(0), id);
//! assert!(build.cone.is_none() && build.relics.is_empty());
//! assert!(catalog.character(id, None, Element::Fire, |_| Ok(())).is_err());
//! # Ok::<(), String>(())
//! ```
use crate::{elements::Element, engine::PreparedBattle, model::*};
use std::{
    collections::{btree_map::Entry, BTreeMap},
    num::NonZeroU32,
};

macro_rules! catalog_id {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(NonZeroU32);
        impl $name {
            /// 接受非零目录编号。是否有规则在装配时检查。
            pub const fn new(raw: u32) -> Option<Self> {
                match NonZeroU32::new(raw) {
                    Some(id) => Some(Self(id)),
                    None => None,
                }
            }
            /// 返回外部目录编号。
            pub const fn raw(self) -> u32 {
                self.0.get()
            }
        }
    };
}
catalog_id!(
    CharacterId,
    "角色实际形态编号，对应 [BattleProfile::character]。"
);
catalog_id!(LightConeId, "光锥目录编号。不同穿戴者可以使用同一编号。");
catalog_id!(RelicSetId, "遗器套装目录编号，独立于光锥编号。");

/// 光锥被动适用的站位和命途。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConeTarget {
    /// 前台需要实际命途一致。
    Front(BattlePath),
    /// 后台按站位激活。
    Back,
}

/// 穿戴者选中的光锥。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightCone {
    /// 已登记的光锥编号。
    pub id: LightConeId,
    /// 叠影等级，装配时检查 1 至 5，命途不符时也检查。
    pub superimposition: u8,
}

/// 套装占用的装备槽组。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelicKind {
    /// 外圈共四个槽位。
    Cavern,
    /// 内圈共两个槽位。
    Planar,
}

/// 同套装的实际穿戴量。每名穿戴者对同一编号提交一次。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelicSet {
    /// 已登记的套装编号。
    pub id: RelicSetId,
    /// 账号层汇总的正件数，保留未凑满下一档的散件。
    pub pieces: u8,
}

impl RelicSet {
    /// 返回达到的件数门槛，按升序排列。装配时另按槽组检查实际数量。
    ///
    /// ```
    /// use battle_core::loadout::{RelicSet, RelicSetId};
    /// let id = RelicSetId::new(1).unwrap();
    /// assert_eq!(RelicSet { id, pieces: 3 }.active_tiers(), &[2]);
    /// assert_eq!(RelicSet { id, pieces: 4 }.active_tiers(), &[2, 4]);
    /// ```
    pub const fn active_tiers(self) -> &'static [u8] {
        match self.pieces {
            0 | 1 => &[],
            2 | 3 => &[2],
            _ => &[2, 4],
        }
    }
}

/// 本次装配的输入。角色编号可跨实例复用。
#[derive(Clone, Debug)]
pub struct Loadout {
    /// 参战队员的声明编号。
    pub owner: UnitId,
    /// 调用方已确定的实际形态。
    pub character: CharacterId,
    /// 空值表示未装备光锥。
    pub cone: Option<LightCone>,
    /// 未装备遗器时留空。
    pub relics: Vec<RelicSet>,
}

impl Loadout {
    /// 创建未装备光锥和遗器的参战角色。
    pub fn new(owner: UnitId, character: CharacterId) -> Self {
        Self {
            owner,
            character,
            cone: None,
            relics: Vec::new(),
        }
    }
}

/// 通过校验的单人装配记录。按 [Self::build] 查看原始件数和未激活光锥。
#[derive(Debug)]
pub struct Installed {
    build: Loadout,
    active_cone: Option<LightCone>,
}

impl Installed {
    /// 返回按套装编号排序的配装。
    pub fn build(&self) -> &Loadout {
        &self.build
    }
    /// 返回本次实际安装被动的光锥。
    pub fn active_cone(&self) -> Option<LightCone> {
        self.active_cone
    }
    /// 按编号遍历激活套装，每套一次。四件包含两件和四件效果。
    pub fn active_sets(&self) -> impl Iterator<Item = RelicSet> + '_ {
        self.build
            .relics
            .iter()
            .copied()
            .filter(|set| !set.active_tiers().is_empty())
    }
}

/// 单次规则回调的装配上下文。用 [Mechanics::variables_for] 在持有者名下绑定变量，
/// 用 [Mechanics::register_trigger] 挂载监听。回调应将所有写入限制在副本内，
/// 对独占规则使用空位插入并传播冲突错误。外部副作用无法随场景回滚。
pub struct Setup<'a> {
    /// 本批全部输入和激活记录，以参战实例为键。
    pub team: &'a BTreeMap<UnitId, Installed>,
    /// 场景副本中的机制，已包含本批所有角色身份。
    pub mechanics: &'a mut Mechanics,
    units: &'a mut [Unit],
    owner: UnitId,
}

impl Setup<'_> {
    /// 当前规则的穿戴者。
    pub fn owner(&self) -> UnitId {
        self.owner
    }
    /// 读取场景中的初始友方阵容，包含仅上阵的成员。
    pub fn roster(&self) -> &[Unit] {
        self.units
    }
    /// 按阵容顺序读取有身份的参战队员，包括本批以外的手写队员。
    pub fn profiles(&self) -> impl Iterator<Item = (UnitId, &BattleProfile)> {
        self.mechanics
            .participants(self.units)
            .filter_map(|(_, unit)| {
                self.mechanics
                    .battle_profiles
                    .get(&unit.id)
                    .map(|profile| (unit.id, profile))
            })
    }
    /// 追加持有者动作。同名同类动作已占用时保留原动作并报错。
    pub fn add_action(&mut self, action: Action) -> Result<(), String> {
        let actions = &mut self.units[self.owner.index()].actions;
        if actions
            .iter()
            .any(|a| a.id == action.id && a.kind == action.kind)
        {
            return Err(format!("duplicate action {} for {}", action.id, self.owner));
        }
        actions.push(action);
        Ok(())
    }
}

/// 生成器提供的装备安装函数。第二个参数是已校验的单件光锥或整套遗器。
pub type Apply<T> = fn(&mut Setup<'_>, T) -> Result<(), String>;
struct Character {
    path: Option<BattlePath>,
    element: Element,
    install: fn(&mut Setup<'_>) -> Result<(), String>,
}

/// 外部生成的规则目录。登记时拒绝同类重复编号，保留首次登记。
#[derive(Default)]
pub struct Catalog {
    characters: BTreeMap<CharacterId, Character>,
    cones: BTreeMap<LightConeId, (ConeTarget, Apply<LightCone>)>,
    sets: BTreeMap<RelicSetId, (RelicKind, Apply<RelicSet>)>,
}

fn register<K: Ord + std::fmt::Debug, V>(
    map: &mut BTreeMap<K, V>,
    id: K,
    rule: V,
) -> Result<(), String> {
    match map.entry(id) {
        Entry::Vacant(slot) => {
            slot.insert(rule);
            Ok(())
        }
        Entry::Occupied(slot) => Err(format!("duplicate rule {:?}", slot.key())),
    }
}

impl Catalog {
    /// 登记角色身份和安装函数。特殊单位可传入空命途。
    pub fn character(
        &mut self,
        id: CharacterId,
        path: Option<BattlePath>,
        element: Element,
        install: fn(&mut Setup<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        register(
            &mut self.characters,
            id,
            Character {
                path,
                element,
                install,
            },
        )
    }

    /// 登记光锥。每名匹配的穿戴者调用一次安装函数，传入已验证的叠影。
    pub fn light_cone(
        &mut self,
        id: LightConeId,
        target: ConeTarget,
        install: Apply<LightCone>,
    ) -> Result<(), String> {
        register(&mut self.cones, id, (target, install))
    }

    /// 登记套装。每名穿戴者达到两件时调用一次，传入实际件数。
    /// 四件时在同一次回调中安装两档。整份配装可从 [Setup::team] 读取。
    pub fn relic_set(
        &mut self,
        id: RelicSetId,
        kind: RelicKind,
        install: Apply<RelicSet>,
    ) -> Result<(), String> {
        register(&mut self.sets, id, (kind, install))
    }

    fn resolve(&self, scene: &Scenario, mut build: Loadout) -> Result<Installed, String> {
        let owner = build.owner;
        if !scene.is_participant(owner.index())
            || scene.mechanics.battle_profiles.contains_key(&owner)
        {
            return Err(format!("unavailable or already configured ally {owner}"));
        }
        let character = self
            .characters
            .get(&build.character)
            .ok_or_else(|| format!("unknown {:?}", build.character))?;
        let mut active_cone = None;
        if let Some(cone) = build.cone {
            if !(1..=5).contains(&cone.superimposition) {
                return Err(format!("invalid superimposition for {owner}"));
            }
            let (target, _) = self
                .cones
                .get(&cone.id)
                .ok_or_else(|| format!("unknown {:?}", cone.id))?;
            let expected = match scene.mechanics.ally_row(owner.index()) {
                BattleRow::Front => character.path.map(ConeTarget::Front),
                BattleRow::Back => Some(ConeTarget::Back),
            };
            if expected == Some(*target) {
                active_cone = Some(cone);
            }
        }
        build.relics.sort_unstable_by_key(|set| set.id);
        let (mut cavern, mut planar) = (4u8, 2u8);
        let mut previous = None;
        for set in &build.relics {
            if previous == Some(set.id) || set.pieces == 0 {
                return Err(format!("duplicate or empty set {:?}", set.id));
            }
            previous = Some(set.id);
            let slots = match self
                .sets
                .get(&set.id)
                .ok_or_else(|| format!("unknown {:?}", set.id))?
                .0
            {
                RelicKind::Cavern => &mut cavern,
                RelicKind::Planar => &mut planar,
            };
            *slots = slots
                .checked_sub(set.pieces)
                .ok_or_else(|| format!("too many relic pieces for {owner}"))?;
        }
        Ok(Installed { build, active_cone })
    }

    /// 批量装配到已编号的场景。允许保留手写队友，待装配实例须参战且尚无身份。
    /// 先登记全部身份，再按实例顺序安装所有角色，最后逐人安装光锥和按编号排序的套装。
    /// 回调可补充身份的动作信息，须保留角色、命途、元素和站位。
    ///
    /// 输入冲突、回调报错或 [PreparedBattle::new] 校验失败时原场景保持原状，
    /// 可修正输入后重试。成功后从原始未装配场景开始换装。
    pub fn install(
        &self,
        scene: &mut Scenario,
        builds: impl IntoIterator<Item = Loadout>,
    ) -> Result<BTreeMap<UnitId, Installed>, String> {
        scene.validate_declared_order()?;
        let mut team = BTreeMap::new();
        for build in builds {
            let owner = build.owner;
            if team.insert(owner, self.resolve(scene, build)?).is_some() {
                return Err(format!("duplicate loadout for {owner}"));
            }
        }
        let mut draft = scene.clone();
        for (&owner, record) in &team {
            let id = record.build.character;
            let rule = &self.characters[&id];
            draft
                .mechanics
                .battle_profiles
                .insert(owner, BattleProfile::new(id.raw(), rule.path, rule.element));
        }
        for (&owner, record) in &team {
            let mut setup = Setup {
                team: &team,
                owner,
                units: &mut draft.allies,
                mechanics: &mut draft.mechanics,
            };
            (self.characters[&record.build.character].install)(&mut setup)
                .map_err(|e| format!("ally {owner} {:?}: {e}", record.build.character))?;
        }
        for (&owner, record) in &team {
            let mut setup = Setup {
                team: &team,
                owner,
                units: &mut draft.allies,
                mechanics: &mut draft.mechanics,
            };
            if let Some(cone) = record.active_cone {
                (self.cones[&cone.id].1)(&mut setup, cone)
                    .map_err(|e| format!("ally {owner} {:?}: {e}", cone.id))?;
            }
            for set in record.active_sets() {
                (self.sets[&set.id].1)(&mut setup, set)
                    .map_err(|e| format!("ally {owner} {:?}: {e}", set.id))?;
            }
        }
        for (&owner, record) in &team {
            let id = record.build.character;
            let rule = &self.characters[&id];
            if draft.mechanics.ally_row(owner.index()) != scene.mechanics.ally_row(owner.index())
                || !draft.participant_profile(owner).is_some_and(|p| {
                    (p.character, p.path, p.element) == (id.raw(), rule.path, rule.element)
                })
            {
                return Err(format!("changed loadout identity for {owner}"));
            }
        }
        PreparedBattle::new(&draft)?;
        *scene = draft;
        Ok(team)
    }
}
