use crate::{RunState, UnitId};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReforgeTarget {
    BagEquipment(u32),
    Character(UnitId),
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

impl RunState {
    pub fn furnace_uses(&self) -> u32 {
        self.items.furnace_uses
    }

    /// 随机源返回 0..n 中的整数。对角色使用时按装备槽位顺序处理。
    pub fn use_furnace(
        &mut self,
        target: ReforgeTarget,
        mut below: impl FnMut(usize) -> usize,
    ) -> bool {
        let items = &mut self.items;
        if items.furnace_uses == 0 {
            return false;
        }
        match target {
            ReforgeTarget::BagEquipment(id) => {
                let Some(index) = items.bag_index(id) else {
                    return false;
                };
                let item = &mut items.equipment[index];
                let Some(new) = items
                    .catalog
                    .reforge_pool
                    .replacement(item.definition_id, &mut below)
                else {
                    return false;
                };
                item.definition_id = new;
            }
            ReforgeTarget::Character(unit) => {
                let returned = items.return_to_bag(unit);
                if returned.is_empty() {
                    return false;
                }
                for item in &mut items.equipment[returned] {
                    if let Some(new) = items
                        .catalog
                        .reforge_pool
                        .replacement(item.definition_id, &mut below)
                    {
                        item.definition_id = new;
                    }
                }
            }
        }
        items.furnace_uses -= 1;
        self.sync_equipment_effects();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Consumable, CrystalQuality, CrystalReward, EquipmentLocation, Unit};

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
            crate::EquipmentCatalog::new(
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
        assert_eq!(run.furnace_uses(), 2);
        assert!(run.use_furnace(ReforgeTarget::Character(unit), |n| {
            assert_eq!(n, 2);
            1
        }));
        assert_eq!(run.furnace_uses(), 1);
        assert!(
            run.equipment()
                .iter()
                .all(|e| e.location == EquipmentLocation::Bag)
        );
        assert_eq!(
            run.equipment()
                .iter()
                .map(|e| (e.instance_id, e.definition_id))
                .collect::<Vec<_>>(),
            [(bag, 11), (other, 99), (first, 10), (middle, 99), (last, 3)]
        );
        assert!(!run.use_furnace(ReforgeTarget::Character(unit), |_| unreachable!()));
        assert!(run.equip_from_bag(middle, unit));
        assert!(run.use_furnace(ReforgeTarget::Character(unit), |_| unreachable!()));
        assert_eq!(run.furnace_uses(), 0);
        assert_eq!(run.equipment().last().unwrap().definition_id, 99);
        assert!(!run.use_furnace(ReforgeTarget::BagEquipment(bag), |_| unreachable!()));
    }
}
