use crate::{RunState, UnitId};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum ReforgeTarget<U = UnitId> {
    BagEquipment(u32),
    Character(U),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentKind {
    Basic,
    Advanced,
    Privilege,
    StarEmblem,
    Diamond,
}

/// 同类装备的定义分组。材料和候选顺序由调用方提供。
#[derive(Clone, Debug, Default)]
pub struct ReforgePool {
    definitions: [Vec<u32>; 5],
    positions: HashMap<u32, (EquipmentKind, usize)>,
}

impl ReforgePool {
    pub fn new(
        basic: Vec<u32>,
        advanced: Vec<u32>,
        privilege: Vec<u32>,
        star_emblems: Vec<u32>,
        diamonds: [u32; 2],
    ) -> Self {
        let definitions = [basic, advanced, privilege, star_emblems, diamonds.into()];
        let mut positions = HashMap::new();
        let kinds = [
            EquipmentKind::Basic,
            EquipmentKind::Advanced,
            EquipmentKind::Privilege,
            EquipmentKind::StarEmblem,
            EquipmentKind::Diamond,
        ];
        for (group, ids) in kinds.into_iter().zip(&definitions) {
            for (index, &id) in ids.iter().enumerate() {
                assert!(
                    positions.insert(id, (group, index)).is_none(),
                    "duplicate reforge definition"
                );
            }
        }
        Self {
            definitions,
            positions,
        }
    }

    pub(super) fn definitions(&self, kind: EquipmentKind) -> &[u32] {
        &self.definitions[kind as usize]
    }

    pub(super) fn kind(&self, definition: u32) -> Option<EquipmentKind> {
        self.positions.get(&definition).map(|&(kind, _)| kind)
    }

    fn furnace_result(
        &self,
        id: u32,
        upgrade: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) -> Option<u32> {
        if upgrade && self.kind(id) == Some(EquipmentKind::Basic) {
            let pool = self.definitions(EquipmentKind::Advanced);
            return (!pool.is_empty()).then(|| pool[below(pool.len())]);
        }
        self.replacement(id, below)
    }
    fn replacement(&self, definition: u32, below: &mut impl FnMut(usize) -> usize) -> Option<u32> {
        self.replacements::<1>(definition, below).map(|[id]| id)
    }

    /// 在同类池中跳过原装备，普通炉抽一件，阿哈炉抽四件。
    pub(super) fn replacements<const N: usize>(
        &self,
        definition: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Option<[u32; N]> {
        let &(group, current) = self.positions.get(&definition)?;
        let ids = &self.definitions[group as usize];
        if ids.len() <= N {
            return None;
        }
        let rolls = crate::sampling::distinct_indices(ids.len() - 1, below);
        Some(rolls.map(|i| ids[i + usize::from(i >= current)]))
    }
}

impl super::Items {
    pub fn furnace_uses(&self) -> u32 {
        self.furnace_uses
    }
}

impl RunState {
    pub(crate) fn reroll_bag(&mut self, mut below: impl FnMut(usize) -> usize) {
        let items = &mut self.items;
        for item in &mut items.equipment {
            if item.location == super::EquipmentLocation::Bag
                && let Some(new) = items
                    .catalog
                    .reforge_pool
                    .replacement(item.definition_id, &mut below)
            {
                item.definition_id = items
                    .catalog
                    .converted(new, self.effects.modifiers().dissolution);
            }
        }
        self.sync_diamonds();
    }

    /// 随机源返回 0..n 中的整数。对角色使用时按装备槽位顺序处理。
    pub fn use_furnace(
        &mut self,
        target: ReforgeTarget,
        mut below: impl FnMut(usize) -> usize,
    ) -> bool {
        let upgrade = self.effects.modifiers().upgrade_basic;
        let items = &mut self.items;
        let borrowed = match target {
            ReforgeTarget::BagEquipment(id) => items.is_borrowed(id),
            ReforgeTarget::Character(unit) => items
                .equipment
                .iter()
                .any(|e| e.worn_by(unit) && items.is_borrowed(e.instance_id)),
        };
        if borrowed || items.furnace_uses == 0 {
            return false;
        }
        match target {
            ReforgeTarget::BagEquipment(id) => {
                let Some(index) = items.bag_index(id) else {
                    return false;
                };
                let item = &mut items.equipment[index];
                let Some(new) = items.catalog.reforge_pool.furnace_result(
                    item.definition_id,
                    upgrade,
                    &mut below,
                ) else {
                    return false;
                };
                item.definition_id = items
                    .catalog
                    .converted(new, self.effects.modifiers().dissolution);
            }
            ReforgeTarget::Character(unit) => {
                if upgrade && items.catalog.reforge_pool.definitions(EquipmentKind::Advanced).is_empty()
                    && items.equipment.iter().any(|piece| {
                        matches!(piece.location, super::EquipmentLocation::Equipped { unit: owner, .. } if owner == unit)
                            && items.catalog.kind(piece.definition_id) == Some(EquipmentKind::Basic)
                    }) {
                    return false;
                }
                let returned = items.return_to_bag(unit);
                if returned.is_empty() {
                    return false;
                }
                for item in &mut items.equipment[returned.ordinary] {
                    if let Some(new) = items.catalog.reforge_pool.furnace_result(
                        item.definition_id,
                        upgrade,
                        &mut below,
                    ) {
                        item.definition_id = items
                            .catalog
                            .converted(new, self.effects.modifiers().dissolution);
                    }
                }
                for item in &mut items.aha_bag[returned.aha] {
                    if let Some(new) = items.catalog.reforge_pool.furnace_result(
                        item.definition_id,
                        upgrade,
                        &mut below,
                    ) {
                        item.definition_id = new;
                    }
                }
            }
        }
        items.furnace_uses = items.furnace_uses.saturating_sub(1);
        if let ReforgeTarget::Character(unit) = target {
            self.sync_equipped_emblems(unit);
        }
        self.sync_diamonds();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Unit,
        items::{Consumable, CrystalQuality, CrystalReward, EquipmentLocation},
    };

    #[test]
    fn pools_select_every_other_definition_and_swap_diamonds() {
        let pool = ReforgePool::new(vec![1, 2, 3], vec![4, 5], vec![6, 7], vec![8, 9], [10, 11]);
        for (id, choices) in [(1, [2, 3]), (2, [1, 3]), (3, [1, 2])] {
            for (roll, expected) in choices.into_iter().enumerate() {
                assert_eq!(
                    pool.replacement(id, &mut |n| {
                        assert_eq!(n, 2);
                        roll
                    }),
                    Some(expected)
                );
            }
        }
        for (a, b) in [(4, 5), (6, 7), (8, 9), (10, 11)] {
            assert_eq!(pool.replacement(a, &mut |_| unreachable!()), Some(b));
            assert_eq!(pool.replacement(b, &mut |_| unreachable!()), Some(a));
        }
    }

    #[test]
    fn bag_and_character_targets_charge_once_and_only_reroll_eligible_gear() {
        let mut run = crate::tests::state().with_equipment_catalog(
            crate::items::EquipmentCatalog::new(
                [],
                ReforgePool::new(vec![1, 2, 3], vec![], vec![], vec![], [10, 11]),
                Default::default(),
            )
            .into(),
        );
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            [Consumable::Furnace; 3].map(CrystalReward::Item),
        );
        run.open_crystal(crystal).unwrap();
        let unit = run.insert_unit(Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let bag = run.add_equipment(10);
        let other = run.add_equipment(99);
        let worn = |slot| EquipmentLocation::Equipped { unit, slot };
        let last = crate::tests::place_equipment(&mut run, 1, worn(2));
        let middle = crate::tests::place_equipment(&mut run, 99, worn(1));
        let first = crate::tests::place_equipment(&mut run, 11, worn(0));
        assert!(!run.use_furnace(ReforgeTarget::BagEquipment(other), |_| unreachable!()));
        assert!(run.use_furnace(ReforgeTarget::BagEquipment(bag), |_| unreachable!()));
        assert_eq!(run.items.furnace_uses(), 2);
        assert!(run.use_furnace(ReforgeTarget::Character(unit), |n| {
            assert_eq!(n, 2);
            1
        }));
        assert_eq!(run.items.furnace_uses(), 1);
        assert!(
            run.items
                .equipment()
                .iter()
                .all(|e| e.location == EquipmentLocation::Bag)
        );
        assert_eq!(
            run.items
                .equipment()
                .iter()
                .map(|e| (e.instance_id, e.definition_id))
                .collect::<Vec<_>>(),
            [(bag, 11), (other, 99), (first, 10), (middle, 99), (last, 3)]
        );
        assert!(!run.use_furnace(ReforgeTarget::Character(unit), |_| unreachable!()));
        assert!(run.equip_from_bag(middle, unit));
        assert!(run.use_furnace(ReforgeTarget::Character(unit), |_| unreachable!()));
        assert_eq!(run.items.furnace_uses(), 0);
        assert_eq!(run.items.equipment().last().unwrap().definition_id, 99);
        assert!(!run.use_furnace(ReforgeTarget::BagEquipment(bag), |_| unreachable!()));
    }
    #[test]
    fn losing_two_diamonds_waits_for_the_player_to_reposition_the_twin_dragons() {
        use crate::{
            Layout, Position, Unit,
            board::{BenchOccupant, FieldOccupant},
            items::{EquipmentCatalog, WEALTH_DIAMOND},
        };
        let mut catalog = crate::tests::catalog([2, 0, 0, 0, 2], 3);
        std::sync::Arc::get_mut(&mut catalog)
            .unwrap()
            .bind_s2_roles(&[121002, 140502, 121302, 141402])
            .unwrap();
        let pool = ReforgePool::new(vec![], vec![], vec![], vec![], [WEALTH_DIAMOND, 350702]);
        let mut run = RunState::empty(
            Layout {
                field: 5,
                bench: 1,
                offers: 0,
            },
            catalog,
        )
        .with_equipment_catalog(EquipmentCatalog::new([], pool, Default::default()).into());
        for _ in 0..2 {
            run.add_equipment(WEALTH_DIAMOND);
        }
        let [front, other, dragon] = [(1, 0), (1, 1), (5, 0)].map(|(cost, i)| {
            let character = run.catalog().character_id(cost, i);
            run.insert_unit(Unit {
                character,
                stars: 1,
            })
        });
        for (slot, id) in [(0, front), (1, other), (5, dragon)] {
            run.set_position(Position::Field(slot), Some(id)).unwrap();
        }
        assert!(run.twin_dragons().is_some());
        let peppy = run.add_npc(1, [None; 3]);
        let worn = run.add_equipment(42);
        assert!(run.equip_from_bag(worn, dragon));
        let before = run.board.field().to_vec();
        let pair = run.twin_dragons();
        run.reroll_bag(|_| 0);
        assert!(run.has_overflow_occupants());
        assert_eq!(run.twin_dragons(), pair);
        assert_eq!(run.board.field(), &before[..7]);
        assert_eq!(run.board.field_occupant(6), Some(FieldOccupant::Npc(peppy)));
        assert_eq!(run.field_overflow(), 2);
        assert_eq!(run.board.bench(), &[None]);
        assert!(run.board.overflow().is_empty());
        run.swap_positions(Position::Field(5), Position::Bench(0))
            .unwrap();
        assert!(run.has_overflow_occupants());
        assert_eq!(run.sell_unit(other), 1);
        assert!(!run.has_overflow_occupants());
        assert_eq!(run.twin_dragons(), None);
        assert_eq!((run.population_limit(), run.board.field().len()), (2, 6));
        assert_eq!(run.board.front()[0], Some(front));
        assert_eq!(run.board.field_occupant(5), Some(FieldOccupant::Npc(peppy)));
        assert_eq!(run.board.bench(), &[Some(BenchOccupant::Unit(dragon))]);
        assert!(run.board.overflow().is_empty());
        assert_eq!(run.battle_equipment(dragon)[0].instance_id, worn);
    }
}
