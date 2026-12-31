mod battle;
pub use battle::{CounterKing, EnergyRules, UltimateTargets};
pub(crate) use battle::{
    CounterRules, TraitProperties, apply_trait_properties, select_counter_king,
};
mod combo;
pub use combo::ComboTiles;
mod contribution;
pub(crate) use contribution::{Contribution, SAVIOR};
mod chamber;
mod emblem;
pub use chamber::{Chamber, ChamberVault, VaultReward};
mod moon_lord;
pub use moon_lord::{MoonLordProgress, MoonLordRules};
mod aha;
mod jade;
pub use jade::{JadeMarket, JadeOffer, JadePrice, JadeProduct, JadeSku};
mod trailblaze;
pub(crate) use trailblaze::TrainEffect;
pub use trailblaze::{TrailblazeOffer, TrailblazeProduct, TrailblazeShop};
mod garden;
pub(crate) use garden::GardenDefinition;
pub use garden::{
    BattleChimera, BattleGarden, Chimera, ChimeraEffect, ChimeraId, ChimeraKind, ChimeraTrigger,
    Garden, Recruitment, RecruitmentChoice,
};
mod moon_game;
pub use moon_game::{MoonGame, MoonRoute};
mod wish;
pub use wish::WishProgress;
mod phainon;
mod silver_wolf;
pub use silver_wolf::ConsoleId;
mod svarog;
pub use svarog::SvarogProgress;
mod imbibitor;
mod targets;
use std::collections::HashMap;
pub use targets::TargetRule;
pub(crate) use targets::{DANCE, RANGER};

use crate::{CharacterCatalog, CharacterId, RunState, UnitId};

/// 使用签发此 ID 的角色定义表查询羁绊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraitId(usize);

impl TraitId {
    pub(crate) fn from_index(index: usize) -> Self {
        Self(index)
    }
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraitKind {
    Style,
    Faction,
    Unique,
    /// 由主角光环提供的羁绊。
    Spotlight,
}

#[derive(Clone, Debug)]
pub struct TraitDefinition {
    /// S2 游戏数据编号。本地自定义羁绊可省略。
    pub s2_id: Option<u32>,
    pub kind: TraitKind,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TraitStatus {
    pub members: usize,
    /// 当前生效档位，0 表示未激活。少女乐队仅在人数等于门槛时生效。
    pub active_threshold: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraitThresholdChange {
    pub id: TraitId,
    pub previous: usize,
    pub current: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Traits {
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
    grants: Vec<(CharacterId, TraitId, Option<crate::EffectHandle>)>,
}

impl Traits {
    pub(crate) fn status(&self, id: TraitId) -> TraitStatus {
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
    pub(crate) fn enable_character_offers(&mut self) {
        self.traits.fixed_offers = true;
    }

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

    pub(crate) fn has_svarog_offer(&self) -> bool {
        self.traits.fixed_offers && !self.svarog_choices().is_empty()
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

    pub fn trait_status(&self, id: TraitId) -> TraitStatus {
        self.traits.status(id)
    }

    /// 返回按角色登记的额外羁绊。星徽由具体上阵实例持有，计入 [Self::trait_status]。
    pub fn extra_traits(&self, character: CharacterId) -> &[TraitId] {
        self.traits.extra.get(&character).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn s2_tier(&self, number: u32) -> usize {
        self.catalog
            .s2_trait(number)
            .map_or(0, |id| self.trait_status(id).active_threshold)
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
            self.trait_status(id).active_threshold > 0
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
                .any(|&id| self.imbibitor_contributes(character, id) && active(id))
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
            .map(|id| self.trait_status(id).members)
            .max()
    }
    pub(crate) fn battle_trait_ids(&self, character: CharacterId) -> Vec<u32> {
        self.trait_ids_with_emblems(character, self.worn_emblems(character))
    }

    fn trait_ids_with_emblems(
        &self,
        character: CharacterId,
        emblems: impl Iterator<Item = u32>,
    ) -> Vec<u32> {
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
            if self.imbibitor_contributes(character, id)
                && let Some(number) = self.catalog.trait_definition(id).s2_id
                && !ids.contains(&number)
            {
                ids.push(number);
            }
        }
        for number in emblems {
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
        source: Option<crate::EffectHandle>,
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
        source: Option<crate::EffectHandle>,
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
            && !self.imbibitor_contributes(character, id)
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
            && !self.imbibitor_contributes(character, id)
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
        self.sync_aha();
        self.sync_garden();
        self.sync_trailblaze();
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
            self.unit_mut(back).stars = self.unit(source).stars;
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
            self.update_emblems(crate::FieldOccupant::Unit(unit));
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
mod tests {
    use super::*;
    use crate::{CharacterSpec, Layout, Position, Unit};

    fn check(run: &RunState, ids: &[TraitId]) {
        for &id in ids {
            let members = run
                .field()
                .iter()
                .flatten()
                .filter(|&&unit| {
                    run.catalog()
                        .get(run.unit(unit).character)
                        .innate_traits
                        .contains(&id)
                        || run.extra_traits(run.unit(unit).character).contains(&id)
                })
                .count();
            let active_threshold = run
                .catalog()
                .trait_definition(id)
                .thresholds
                .iter()
                .copied()
                .filter(|&min| members >= min)
                .max()
                .unwrap_or(0);
            assert_eq!(
                run.trait_status(id),
                TraitStatus {
                    members,
                    active_threshold
                }
            );
        }
    }

    #[test]
    fn girl_band_requires_exact_members_even_when_other_traits_stay_active() {
        let mut catalog = CharacterCatalog::new([
            vec![CharacterSpec { max_stars: 3 }; 4],
            vec![],
            vec![],
            vec![],
            vec![],
        ]);
        let band = catalog
            .define_s2_trait(101102, TraitKind::Faction, [1, 4])
            .unwrap();
        let ordinary = catalog.define_trait(TraitKind::Style, [1, 4]);
        let chars = [0, 1, 2, 3].map(|i| catalog.character_id(1, i));
        for ch in chars {
            catalog.set_innate_traits(ch, [band, ordinary]);
        }
        let mut run = RunState::empty(
            Layout {
                offers: 0,
                field: 4,
                bench: 1,
            },
            catalog.into(),
        );
        run.set_shop_progress(4, 0);
        for (i, character) in chars.into_iter().enumerate() {
            let card = run.insert_unit(Unit {
                character,
                stars: 1,
            });
            run.set_position(Position::Field(i), Some(card)).unwrap();
            assert_eq!(
                run.trait_status(band),
                TraitStatus {
                    members: i + 1,
                    active_threshold: [1, 0, 0, 4][i]
                }
            );
            assert_eq!(run.trait_status(ordinary).active_threshold, [1, 1, 1, 4][i]);
            assert_eq!(run.active_traits(false), [2, 1, 1, 2][i]);
        }
        run.drain_trait_changes().for_each(drop);
        run.swap_positions(Position::Field(3), Position::Bench(0))
            .unwrap();
        assert!(run.drain_trait_changes().any(|c| c
            == TraitThresholdChange {
                id: band,
                previous: 4,
                current: 0
            }));
        run.swap_positions(Position::Bench(0), Position::Field(3))
            .unwrap();
        assert_eq!(run.trait_status(band).active_threshold, 4);
    }

    #[test]
    fn notifications_report_only_net_threshold_changes() {
        let mut catalog = CharacterCatalog::new([
            vec![CharacterSpec { max_stars: 3 }; 2],
            vec![],
            vec![],
            vec![],
            vec![],
        ]);
        let shared = catalog.define_trait(TraitKind::Style, [1, 2]);
        let extra = catalog.define_trait(TraitKind::Faction, [1]);
        let chars = [0, 1].map(|n| catalog.character_id(1, n));
        for ch in chars {
            catalog.set_innate_traits(ch, [shared]);
        }
        let mut run = RunState::empty(
            Layout {
                offers: 0,
                field: 2,
                bench: 1,
            },
            catalog.into(),
        );
        run.set_shop_progress(3, 0);
        let [a, b] = chars.map(|character| {
            run.insert_unit(Unit {
                character,
                stars: 1,
            })
        });
        let change = |id, previous, current| TraitThresholdChange {
            id,
            previous,
            current,
        };
        run.set_position(Position::Field(0), Some(a)).unwrap();
        run.set_position(Position::Bench(0), Some(b)).unwrap();
        assert!(run.drain_trait_changes().eq([change(shared, 0, 1)]));
        run.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        assert_eq!(run.drain_trait_changes().count(), 0);
        run.add_extra_trait(chars[1], extra);
        run.remove_extra_trait(chars[1], extra);
        assert_eq!(run.drain_trait_changes().count(), 0);
        run.swap_positions(Position::Bench(0), Position::Field(1))
            .unwrap();
        assert!(run.drain_trait_changes().eq([change(shared, 1, 2)]));
        run.sell_unit(a);
        run.sell_unit(b);
        assert!(run.drain_trait_changes().eq([change(shared, 2, 0)]));
        assert_eq!(run.drain_trait_changes().count(), 0);
    }

    #[test]
    fn roster_changes_and_extra_traits_match_field_recount() {
        let mut catalog = CharacterCatalog::new([
            vec![CharacterSpec { max_stars: 3 }; 3],
            vec![],
            vec![],
            vec![],
            vec![],
        ]);
        let style = catalog.define_trait(TraitKind::Style, [3, 5]);
        let faction = catalog.define_trait(TraitKind::Faction, [1, 2]);
        let ids = [style, faction];
        let chars = [0, 1, 2].map(|n| catalog.character_id(1, n));
        for character in chars {
            catalog.set_innate_traits(character, [style]);
        }
        catalog.set_innate_traits(chars[0], [style, faction]);
        assert_eq!(catalog.trait_definition(style).kind, TraitKind::Style);
        assert_eq!(catalog.trait_definition(faction).kind, TraitKind::Faction);
        let mut run = RunState::empty(
            Layout {
                offers: 1,
                field: 3,
                bench: 3,
            },
            catalog.into(),
        );
        run.set_shop_progress(3, 0);
        let field = Position::Field;
        let bench = Position::Bench;
        let units = chars.map(|character| {
            run.insert_unit(Unit {
                character,
                stars: 1,
            })
        });
        for (i, &unit) in units.iter().enumerate() {
            assert!(run.extra_traits(run.unit(unit).character).is_empty());
            run.set_position(field(i), Some(unit)).unwrap();
            check(&run, &ids);
        }
        assert_eq!(run.trait_status(style).active_threshold, 3);
        run.add_extra_trait(chars[0], faction);
        run.add_extra_trait(chars[0], faction);
        assert_eq!(run.extra_traits(chars[0]), &[faction]);
        assert_eq!(run.trait_status(faction).members, 1);
        run.remove_extra_trait(chars[0], faction);
        check(&run, &ids);

        let replacement = run.insert_unit(Unit {
            character: chars[1],
            stars: 2,
        });
        run.set_position(bench(0), Some(replacement)).unwrap();
        run.add_extra_trait(chars[1], faction);
        check(&run, &ids);
        assert_eq!(run.trait_status(faction).members, 2);
        run.swap_positions(field(1), bench(0)).unwrap();
        check(&run, &ids);
        assert_eq!(run.trait_status(faction).active_threshold, 2);
        run.remove_extra_trait(chars[1], faction);
        check(&run, &ids);
        run.add_extra_trait(chars[1], faction);
        run.swap_positions(field(0), field(1)).unwrap();
        assert!(run.swap_positions(bench(0), field(2)).is_err());
        check(&run, &ids);

        // 备战席二星与新合出的二星作为材料，升星后仍使用该角色的额外羁绊。
        let spare = run.insert_unit(Unit {
            character: chars[1],
            stars: 2,
        });
        run.set_position(bench(1), Some(spare)).unwrap();
        let single = run.insert_unit(Unit {
            character: chars[1],
            stars: 1,
        });
        run.set_position(bench(2), Some(single)).unwrap();
        run.set_offer(0, Some(chars[1]));
        run.set_coins(1);
        assert_eq!(run.buy_shop_offer(0).unwrap(), replacement);
        assert_eq!(run.unit(replacement).stars, 3);
        assert_eq!(run.extra_traits(chars[1]), &[faction]);
        check(&run, &ids);
        let mut copy = run.clone();
        copy.sell_unit(replacement);
        assert_eq!(copy.extra_traits(chars[1]), &[faction]);
        assert_eq!(copy.trait_status(faction).members, 1);
        let reacquired = copy.insert_unit(Unit {
            character: chars[1],
            stars: 1,
        });
        copy.set_position(field(0), Some(reacquired)).unwrap();
        assert_eq!(copy.trait_status(faction).members, 2);
        copy.remove_extra_trait(chars[1], faction);
        assert_eq!(copy.trait_status(faction).members, 1);
        assert_eq!(run.extra_traits(chars[1]), &[faction]);
        copy.sell_unit(reacquired);
        check(&copy, &ids);
        assert_eq!(
            copy.trait_status(style),
            TraitStatus {
                members: 2,
                active_threshold: 0
            }
        );
        check(&run, &ids);
        run.swap_positions(field(0), bench(0)).unwrap();
        check(&run, &ids);
    }
}
