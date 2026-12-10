use std::collections::HashMap;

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
}

#[derive(Clone, Debug)]
pub struct TraitDefinition {
    pub kind: TraitKind,
    pub thresholds: Box<[usize]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TraitStatus {
    pub members: usize,
    /// 当前达到的最高人数门槛，0 表示尚未激活。
    pub active_threshold: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Traits {
    counts: Box<[TraitStatus]>,
    extra: HashMap<CharacterId, Vec<TraitId>>,
}

impl Traits {
    pub(crate) fn new(size: usize) -> Self {
        Self {
            counts: vec![TraitStatus::default(); size].into(),
            extra: HashMap::new(),
        }
    }
}

fn update_count(counts: &mut [TraitStatus], catalog: &CharacterCatalog, id: TraitId, add: bool) {
    let status = &mut counts[id.index()];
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
}

impl RunState {
    pub fn trait_status(&self, id: TraitId) -> TraitStatus {
        self.traits.counts[id.index()]
    }

    pub fn extra_traits(&self, character: CharacterId) -> &[TraitId] {
        self.traits.extra.get(&character).map_or(&[], Vec::as_slice)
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
            && self.character_is_fielded(character)
        {
            update_count(&mut self.traits.counts, &self.catalog, id, true);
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
            && self.character_is_fielded(character)
        {
            update_count(&mut self.traits.counts, &self.catalog, id, false);
        }
    }

    fn character_is_fielded(&self, character: CharacterId) -> bool {
        self.field()
            .iter()
            .flatten()
            .any(|&unit| self.unit(unit).character == character)
    }

    pub(crate) fn field_traits_changed(
        &mut self,
        outgoing: Option<UnitId>,
        incoming: Option<UnitId>,
    ) {
        let outgoing = outgoing.map(|unit| self.unit(unit).character);
        let incoming = incoming.map(|unit| self.unit(unit).character);
        if outgoing == incoming {
            return;
        }
        for (character, add) in [(outgoing, false), (incoming, true)] {
            let Some(character) = character else { continue };
            let native = &self.catalog.get(character).innate_traits;
            for &id in native.iter() {
                update_count(&mut self.traits.counts, &self.catalog, id, add);
            }
            if let Some(extra) = self.traits.extra.get(&character) {
                for &id in extra {
                    if !native.contains(&id) {
                        update_count(&mut self.traits.counts, &self.catalog, id, add);
                    }
                }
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
                crystal_kinds: 0,
            },
            catalog.into(),
        );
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
        assert_eq!(run.buy_shop_offer(0, |_, _| None).unwrap(), replacement);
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
