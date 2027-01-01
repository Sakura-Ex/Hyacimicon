//! 按上阵成员统计羁绊，保存指定对象、角色成长和专属商店进度。
//!
//! 在 [`crate::board::CharacterCatalog`] 中登记门槛和固有羁绊，布阵后从 [`Traits::status`] 读取人数与档位。
//! 需要跟踪每次操作产生的变化时，操作后读取 [`crate::RunState::drain_trait_changes`]。
//! 战斗端使用 [`crate::route::session::BattleRoster`] 中已经计算的档位。
//!
//! # 换位时更新羁绊
//!
//! ```
//! use run_core::{Layout, Position, RunState, Unit};
//! use run_core::board::{CharacterCatalog, CharacterSpec};
//! use run_core::traits::TraitKind;
//!
//! let card = CharacterSpec { max_stars: 3 };
//! let mut catalog = CharacterCatalog::new([vec![card], vec![], vec![], vec![], vec![]]);
//! let role = catalog.character_id(1, 0);
//! let bond = catalog.define_trait(TraitKind::Unique, vec![1]);
//! catalog.set_innate_traits(role, vec![bond]);
//! let mut run = RunState::empty(Layout { offers: 0, field: 1, bench: 1 }, catalog.into());
//! let id = run.insert_unit(Unit { character: role, stars: 1 });
//! run.set_position(Position::Field(0), Some(id))?;
//! assert_eq!(run.traits().status(bond).active_threshold, 1);
//! run.swap_positions(Position::Field(0), Position::Bench(0))?;
//! assert_eq!(run.traits().status(bond).active_threshold, 0);
//! # Ok::<(), run_core::board::PositionError>(())
//! ```

mod aha;
mod battle;
mod chamber;
mod combo;
mod contribution;
mod emblem;
mod garden;
mod imbibitor;
mod jade;
mod moon_game;
mod moon_lord;
mod phainon;
mod silver_wolf;
mod svarog;
mod targets;
mod trailblaze;
mod wish;

pub use battle::{CounterKing, EnergyRules, UltimateTargets};
pub use chamber::{Chamber, ChamberVault, VaultReward};
pub use combo::ComboTiles;
pub use garden::{
    BattleChimera, BattleGarden, Chimera, ChimeraEffect, ChimeraId, ChimeraKind, ChimeraTrigger,
    Garden, Recruitment, RecruitmentChoice,
};
pub use jade::{JadeMarket, JadeOffer, JadePrice, JadeProduct, JadeSku};
pub use moon_game::{MoonGame, MoonRoute};
pub use moon_lord::{MoonLordProgress, MoonLordRules};
pub use silver_wolf::ConsoleId;
pub use svarog::SvarogProgress;
pub use targets::TargetRule;
pub use trailblaze::{TrailblazeOffer, TrailblazeProduct, TrailblazeShop};
pub use wish::WishProgress;

pub(crate) use battle::{
    CounterRules, TraitProperties, apply_trait_properties, select_counter_king,
};
pub(crate) use contribution::{Contribution, SAVIOR};
pub(crate) use garden::GardenDefinition;
pub(crate) use targets::{DANCE, RANGER};
pub(crate) use trailblaze::TrainEffect;

use crate::{CharacterId, RunState, UnitId, board::CharacterCatalog};
use std::collections::HashMap;

/// 使用签发此 ID 的角色定义表查询羁绊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraitId(usize);

impl TraitId {
    pub(crate) fn from_index(index: usize) -> Self {
        Self(index)
    }
    /// 返回本局羁绊定义表中的零基下标。跨目录识别请使用 [`TraitDefinition::s2_id`]。
    pub fn index(self) -> usize {
        self.0
    }
}

/// 角色参与的羁绊类别，用于区分成员计数和效果来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraitKind {
    /// 按战斗流派归类，例如召唤或连击。
    Style,
    /// 按角色所属阵营归类。
    Faction,
    /// 由特定角色提供的独有羁绊。
    Unique,
    /// 由主角光环提供的羁绊。
    Spotlight,
}

/// 角色目录中一项羁绊的类别、赛季编号和人数门槛。
#[derive(Clone, Debug)]
pub struct TraitDefinition {
    /// S2 游戏数据编号。本地自定义羁绊可省略。
    pub s2_id: Option<u32>,
    /// 该羁绊的归类。
    pub kind: TraitKind,
    /// 按升序排列的各档人数门槛。档位值直接使用门槛人数。
    pub thresholds: Box<[usize]>,
}

impl TraitDefinition {
    fn active_threshold(&self, members: usize, cap: usize) -> usize {
        // 4.8 GridFightTraitBasicInfo 中只有少女乐队按实际人数精确匹配。
        const GIRL_BAND: u32 = 101102;
        if self.s2_id == Some(GIRL_BAND) {
            return if members <= cap && self.thresholds.contains(&members) {
                members
            } else {
                0
            };
        }
        let reached = self
            .thresholds
            .partition_point(|&min| min <= members.min(cap));
        self.thresholds[..reached].last().copied().unwrap_or(0)
    }
}

/// 当前局面中一项羁绊的实际计数与生效档位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TraitStatus {
    /// 计入星徽、额外贡献和人数修正后的成员数，可高于实际在场角色数。
    pub members: usize,
    /// 当前生效档位，0 表示未激活。少女乐队仅在人数等于门槛时生效。
    pub active_threshold: usize,
}

/// 两次读取之间同一羁绊的净档位变化。人数在同一档内变化时无需更新档位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraitThresholdChange {
    /// 本次变化所属的局内羁绊。
    pub id: TraitId,
    /// 变化前的生效门槛，零表示未激活。
    pub previous: usize,
    /// 变化后的生效门槛，降为零表示已失活。
    pub current: usize,
}

/// 本局羁绊的人数、档位、指定对象和专属玩法进度。站位和装备变化由 [`crate::RunState`] 同步。
#[derive(Clone, Debug)]
pub struct Traits {
    moon_lord: Option<Box<moon_lord::MoonLord>>,
    aha: Option<Box<aha::Aha>>,
    trailblaze: Option<Box<TrailblazeShop>>,
    jade: Option<Box<jade::Ledger>>,
    garden: Option<Box<Garden>>,
    moon: Option<MoonRoute>,
    ascended: bool,
    wish: Option<Box<wish::Wish>>,
    svarog: SvarogProgress,
    console: silver_wolf::Console,
    chamber: chamber::Progress,
    fixed_offers: bool,
    phainon: phainon::Phainon,
    imbibitor: Option<imbibitor::Choice>,
    targets: Vec<targets::Selection>,
    emblems: Vec<emblem::WornEmblems>,
    changes: Vec<TraitThresholdChange>,
    counts: Box<[TraitStatus]>,
    extra: HashMap<CharacterId, Vec<TraitId>>,
    grants: Vec<(CharacterId, TraitId, Option<crate::effect::EffectHandle>)>,
}

impl Traits {
    /// 返回指定羁绊当前的计数与档位。须传入本局目录签发的编号，下标越界时触发 panic。
    pub fn status(&self, id: TraitId) -> TraitStatus {
        self.counts[id.index()]
    }

    pub(crate) fn new(catalog: &CharacterCatalog) -> Self {
        Self {
            moon_lord: None,
            aha: None,
            trailblaze: None,
            jade: None,
            garden: catalog.garden.as_ref().map(Garden::new),
            moon: None,
            ascended: false,
            wish: None,
            svarog: SvarogProgress::default(),
            console: Default::default(),
            chamber: Default::default(),
            fixed_offers: false,
            phainon: phainon::Phainon::default(),
            imbibitor: None,
            targets: Vec::new(),
            emblems: Vec::new(),
            changes: Vec::new(),
            counts: vec![TraitStatus::default(); catalog.trait_count()].into(),
            extra: HashMap::new(),
            grants: Vec::new(),
        }
    }

    pub(crate) fn enable_character_offers(&mut self) {
        self.fixed_offers = true;
    }

    pub(crate) fn has_svarog_offer(&self) -> bool {
        self.fixed_offers && !self.svarog_choices().is_empty()
    }

    /// 返回按角色登记的额外羁绊。星徽由具体上阵实例持有，计入 [crate::traits::Traits::status]。
    pub fn extra_traits(&self, character: CharacterId) -> &[TraitId] {
        self.extra.get(&character).map_or(&[], Vec::as_slice)
    }
}

// 固有列表和额外列表各自已去重。上下阵计数与开战名单共用同一份成员归属。
fn member_traits<'a>(
    catalog: &'a CharacterCatalog,
    extra: &'a HashMap<CharacterId, Vec<TraitId>>,
    character: CharacterId,
) -> impl Iterator<Item = TraitId> + 'a {
    let innate = &catalog.get(character).innate_traits;
    let added = extra.get(&character).into_iter().flatten().copied();
    innate
        .iter()
        .copied()
        .chain(added.filter(move |id| !innate.contains(id)))
}

fn update_count(
    counts: &mut [TraitStatus],
    changes: &mut Vec<TraitThresholdChange>,
    cap: usize,
    catalog: &CharacterCatalog,
    id: TraitId,
    add: bool,
    amount: usize,
) {
    if amount == 0 {
        return;
    }
    let status = &mut counts[id.index()];
    if add {
        status.members += amount;
    } else {
        status.members -= amount;
    }
    update_threshold(status, changes, cap, catalog, id);
}

fn update_threshold(
    status: &mut TraitStatus,
    changes: &mut Vec<TraitThresholdChange>,
    cap: usize,
    catalog: &CharacterCatalog,
    id: TraitId,
) {
    let previous = status.active_threshold;
    status.active_threshold = catalog
        .trait_definition(id)
        .active_threshold(status.members, cap);
    let current = status.active_threshold;
    if previous == current {
        return;
    }
    if let Some(index) = changes.iter().position(|change| change.id == id) {
        if changes[index].previous == current {
            changes.swap_remove(index);
        } else {
            changes[index].current = current;
        }
    } else {
        changes.push(TraitThresholdChange {
            id,
            previous,
            current,
        });
    }
}

impl RunState {
    // 整局每次只生成一轮角色候选。输入回放由已有的逐项接口提供选择。
    pub(crate) fn open_character_offers(&mut self, below: crate::effect::Draw<'_>) {
        if !self.traits.fixed_offers {
            return;
        }
        self.sync_jade(below);
        if self.pending_silver_wolf_star().is_some() {
            self.open_console_offer(below);
        } else if self.traits.svarog.active && self.traits.svarog.pending > 0 {
            self.open_svarog_offer(below);
        } else {
            self.open_aha_templates(below);
        }
    }

    pub(crate) fn missing_character_choice(&self) -> bool {
        self.traits.fixed_offers
            && (self.pending_silver_wolf_star().is_some()
                || (self.traits.svarog.active && self.traits.svarog.pending > 0))
    }

    /// 取出自上次读取以来的净档位变化。逐动作监听时在每个动作完成后读取。
    pub fn drain_trait_changes(&mut self) -> impl Iterator<Item = TraitThresholdChange> + '_ {
        self.traits.changes.drain(..)
    }

    pub(crate) fn s2_tier(&self, number: u32) -> usize {
        self.catalog
            .s2_trait(number)
            .map_or(0, |id| self.traits.status(id).active_threshold)
    }
    pub(crate) fn belongs_to(&self, character: CharacterId, id: TraitId) -> bool {
        self.trait_contribution(character)
            .members(&self.catalog, id)
            != 0
            && (self.has_non_emblem_trait(character, id) || self.wears_trait(character, id))
    }

    pub(crate) fn has_active_group(&self, character: CharacterId) -> bool {
        if self.trait_contribution(character) == Contribution::Savior {
            return false;
        }
        let active = |id| {
            self.traits.status(id).active_threshold > 0
                && matches!(
                    self.catalog.trait_definition(id).kind,
                    TraitKind::Style | TraitKind::Faction
                )
        };
        member_traits(&self.catalog, &self.traits.extra, character).any(active)
            || self
                .worn_emblems(character)
                .filter_map(|number| self.catalog.s2_trait(number))
                .any(active)
            || self
                .imbibitor_traits()
                .iter()
                .any(|&id| self.traits.imbibitor_contributes(character, id) && active(id))
    }
    // 按角色对求最高共同羁绊人数，包含临时羁绊、星徽和饮月路径。
    pub(crate) fn largest_shared_trait(&self, a: CharacterId, b: CharacterId) -> Option<usize> {
        let has = |ch, contribution: Contribution, t| {
            contribution.members(&self.catalog, t) != 0
                && (self.has_non_emblem_trait(ch, t) || self.wears_trait(ch, t))
        };
        let ca = self.trait_contribution(a);
        let cb = self.trait_contribution(b);
        (0..self.catalog.trait_count())
            .map(TraitId::from_index)
            .filter(|&id| has(a, ca, id) && has(b, cb, id))
            .map(|id| self.traits.status(id).members)
            .max()
    }
    pub(crate) fn battle_trait_ids(&self, character: CharacterId) -> Vec<u32> {
        let contribution = self.trait_contribution(character);
        if contribution == Contribution::Savior {
            return vec![contribution::SAVIOR];
        }
        let mut ids: Vec<_> = member_traits(&self.catalog, &self.traits.extra, character)
            .filter(|&id| {
                contribution != Contribution::Summoned
                    || contribution.members(&self.catalog, id) > 0
            })
            .filter_map(|id| self.catalog.trait_definition(id).s2_id)
            .collect();
        for &id in self.imbibitor_traits() {
            if self.traits.imbibitor_contributes(character, id)
                && let Some(number) = self.catalog.trait_definition(id).s2_id
                && !ids.contains(&number)
            {
                ids.push(number);
            }
        }
        for number in self.worn_emblems(character) {
            if !ids.contains(&number) {
                ids.push(number);
            }
        }
        ids
    }

    /// 为一个来源增加角色羁绊。保留同一羁绊的其他来源。
    pub(crate) fn grant_member_trait(
        &mut self,
        character: CharacterId,
        id: TraitId,
        source: Option<crate::effect::EffectHandle>,
    ) {
        let key = (character, id, source);
        if self.traits.grants.contains(&key) {
            return;
        }
        self.traits.grants.push(key);
        self.attach_trait(character, id);
    }

    pub(crate) fn revoke_member_trait(
        &mut self,
        character: CharacterId,
        id: TraitId,
        source: Option<crate::effect::EffectHandle>,
    ) {
        let Some(i) = self
            .traits
            .grants
            .iter()
            .position(|&v| v == (character, id, source))
        else {
            return;
        };
        self.traits.grants.swap_remove(i);
        if !self
            .traits
            .grants
            .iter()
            .any(|&(ch, t, _)| ch == character && t == id)
        {
            self.detach_trait(character, id);
        }
    }

    /// 同名角色共享额外羁绊。获得时，所有同名角色身上对应的星徽退回部品栏。
    pub fn add_extra_trait(&mut self, character: CharacterId, id: TraitId) {
        self.grant_member_trait(character, id, None);
    }
    fn attach_trait(&mut self, character: CharacterId, id: TraitId) {
        debug_assert!(id.index() < self.catalog.trait_count());
        let extra = self.traits.extra.entry(character).or_default();
        if extra.contains(&id) {
            return;
        }
        extra.push(id);
        // 新羁绊接替星徽时，原有的人数和档位保持不变。
        let adds_member = !self.catalog.get(character).innate_traits.contains(&id)
            && !self.traits.imbibitor_contributes(character, id)
            && !self.wears_trait(character, id)
            && self.character_is_fielded(character);
        self.return_conflicting_emblems(character);
        if adds_member {
            let amount = self
                .trait_contribution(character)
                .members(&self.catalog, id);
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                self.effects.trait_cap(),
                &self.catalog,
                id,
                true,
                amount,
            );
            self.sync_trait_effects();
        }
    }

    /// 撤销通过 [`Self::add_extra_trait`] 给同名角色登记的羁绊。其他来源仍在时保留贡献，未登记时保持原状。
    pub fn remove_extra_trait(&mut self, character: CharacterId, id: TraitId) {
        self.revoke_member_trait(character, id, None);
    }
    fn detach_trait(&mut self, character: CharacterId, id: TraitId) {
        let Some(extra) = self.traits.extra.get_mut(&character) else {
            return;
        };
        let Some(i) = extra.iter().position(|&existing| existing == id) else {
            return;
        };
        extra.remove(i);
        if extra.is_empty() {
            self.traits.extra.remove(&character);
        }
        if !self.catalog.get(character).innate_traits.contains(&id)
            && !self.traits.imbibitor_contributes(character, id)
            && !self.wears_trait(character, id)
            && let Some(unit) = self.fielded_copy(character)
        {
            self.return_incompatible_implant(unit);
            let amount = self
                .trait_contribution(character)
                .members(&self.catalog, id);
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                self.effects.trait_cap(),
                &self.catalog,
                id,
                false,
                amount,
            );
            self.sync_trait_effects();
        }
    }

    /// 人数仍按在场成员记录。切换档位上限也会产生正常的净档位变化。
    pub(crate) fn refresh_trait_thresholds(&mut self) {
        let cap = self.effects.trait_cap();
        for (index, status) in self.traits.counts.iter_mut().enumerate() {
            update_threshold(
                status,
                &mut self.traits.changes,
                cap,
                &self.catalog,
                TraitId(index),
            );
        }
        self.sync_trait_effects();
    }

    fn sync_trait_effects(&mut self) {
        self.sync_apprentice();
        self.sync_moon_lord();
        self.traits.sync_aha();
        self.traits.sync_garden();
        self.traits.sync_trailblaze();
    }

    fn character_is_fielded(&self, character: CharacterId) -> bool {
        self.fielded_copy(character).is_some()
    }

    fn fielded_copy(&self, character: CharacterId) -> Option<UnitId> {
        self.board
            .fielded_units()
            .find(|&unit| self.unit(unit).character == character)
    }

    pub(crate) fn field_unit_promoted(&mut self, unit: UnitId) {
        if let Some((source, back)) = self.twin_dragons()
            && source == unit
        {
            self.units.get_mut(back).stars = self.unit(source).stars;
        }
        self.update_imbibitor(None, Some(unit));
        self.sync_console_trait();
        if self.unit(unit).stars == 3 {
            self.sync_trait_effects();
        } else {
            self.sync_moon_lord();
        }
    }

    pub(crate) fn field_traits_changed(
        &mut self,
        outgoing: Option<UnitId>,
        incoming: Option<UnitId>,
    ) {
        self.update_field_traits(outgoing, incoming);
        self.sync_twin_dragons(outgoing, incoming);
        if outgoing.is_some() {
            self.sync_field_slots();
        }
        self.sync_svarog();
        self.sync_console_trait();
        self.sync_trait_effects();
    }

    pub(crate) fn update_field_traits(
        &mut self,
        outgoing: Option<UnitId>,
        incoming: Option<UnitId>,
    ) {
        self.update_imbibitor(outgoing, incoming);
        for unit in outgoing.into_iter().chain(incoming) {
            self.update_emblems(crate::board::FieldOccupant::Unit(unit));
        }
        let outgoing = outgoing.map(|unit| self.unit(unit).character);
        let incoming = incoming.map(|unit| self.unit(unit).character);
        if outgoing == incoming {
            return;
        }
        if let Some(leaving) = outgoing {
            for selection in &mut self.traits.targets {
                selection.remove(leaving);
            }
        }
        for (character, add) in [(outgoing, false), (incoming, true)] {
            let Some(character) = character else { continue };
            let contribution = self.trait_contribution(character);
            for id in member_traits(&self.catalog, &self.traits.extra, character) {
                update_count(
                    &mut self.traits.counts,
                    &mut self.traits.changes,
                    self.effects.trait_cap(),
                    &self.catalog,
                    id,
                    add,
                    contribution.members(&self.catalog, id),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
