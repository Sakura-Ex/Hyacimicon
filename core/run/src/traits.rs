mod moon_lord;
pub use moon_lord::{MoonLordProgress, MoonLordRules};
mod aha;
mod trailblaze;
pub use trailblaze::{TrailblazeOffer, TrailblazeProduct, TrailblazeShop};
mod garden;
pub(crate) use garden::GardenDefinition;
pub use garden::{Chimera, ChimeraId, ChimeraKind, Garden, Recruitment};
mod wish;
pub use wish::WishProgress;
mod phainon;
mod silver_wolf;
mod svarog;
pub use svarog::SvarogProgress;
mod imbibitor;
mod targets;
use std::collections::HashMap;
pub use targets::TargetRule;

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
}

#[derive(Clone, Debug)]
pub struct TraitDefinition {
    /// S2 游戏数据编号。本地自定义羁绊可省略。
    pub s2_id: Option<u32>,
    pub kind: TraitKind,
    pub thresholds: Box<[usize]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TraitStatus {
    pub members: usize,
    /// 当前达到的最高人数门槛，0 表示尚未激活。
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
    garden: Option<Box<Garden>>,
    wish: Option<Box<wish::Wish>>,
    svarog: SvarogProgress,
    console: silver_wolf::Console,
    phainon: phainon::Phainon,
    imbibitor: Option<imbibitor::Choice>,
    targets: Vec<targets::Selection>,
    changes: Vec<TraitThresholdChange>,
    counts: Box<[TraitStatus]>,
    extra: HashMap<CharacterId, Vec<TraitId>>,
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
            garden: catalog.garden.as_ref().map(Garden::new),
            wish: None,
            svarog: SvarogProgress::default(),
            console: Default::default(),
            phainon: phainon::Phainon::default(),
            imbibitor: None,
            targets: Vec::new(),
            changes: Vec::new(),
            counts: vec![TraitStatus::default(); catalog.trait_count()].into(),
            extra: HashMap::new(),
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
    catalog: &CharacterCatalog,
    id: TraitId,
    add: bool,
) {
    let status = &mut counts[id.index()];
    let previous = status.active_threshold;
    if add {
        status.members += 1;
    } else {
        status.members -= 1;
    }
    let thresholds = &catalog.trait_definition(id).thresholds;
    let reached = thresholds.partition_point(|&min| min <= status.members);
    status.active_threshold = if reached == 0 {
        0
    } else {
        thresholds[reached - 1]
    };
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
    /// 取出自上次读取以来的净档位变化。逐动作监听时在每个动作完成后读取。
    pub fn drain_trait_changes(&mut self) -> impl Iterator<Item = TraitThresholdChange> + '_ {
        self.traits.changes.drain(..)
    }

    pub fn trait_status(&self, id: TraitId) -> TraitStatus {
        self.traits.status(id)
    }

    pub fn extra_traits(&self, character: CharacterId) -> &[TraitId] {
        self.traits.extra.get(&character).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn battle_trait_ids(&self, character: CharacterId) -> Vec<u32> {
        let mut ids: Vec<_> = member_traits(&self.catalog, &self.traits.extra, character)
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
        ids
    }

    /// 同一额外羁绊只登记一次。同一角色对一个羁绊最多贡献一人。
    pub fn add_extra_trait(&mut self, character: CharacterId, id: TraitId) {
        debug_assert!(id.index() < self.catalog.trait_count());
        let extra = self.traits.extra.entry(character).or_default();
        if extra.contains(&id) {
            return;
        }
        extra.push(id);
        if !self.catalog.get(character).innate_traits.contains(&id)
            && !self.imbibitor_contributes(character, id)
            && self.character_is_fielded(character)
        {
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                &self.catalog,
                id,
                true,
            );
            self.sync_trait_effects();
        }
    }

    pub fn remove_extra_trait(&mut self, character: CharacterId, id: TraitId) {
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
            && self.character_is_fielded(character)
        {
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                &self.catalog,
                id,
                false,
            );
            self.sync_trait_effects();
        }
    }

    fn sync_trait_effects(&mut self) {
        self.sync_moon_lord();
        self.sync_aha();
        self.sync_garden();
        self.sync_trailblaze();
    }

    fn character_is_fielded(&self, character: CharacterId) -> bool {
        self.field()
            .iter()
            .flatten()
            .any(|&unit| self.unit(unit).character == character)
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
            for id in member_traits(&self.catalog, &self.traits.extra, character) {
                update_count(
                    &mut self.traits.counts,
                    &mut self.traits.changes,
                    &self.catalog,
                    id,
                    add,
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
