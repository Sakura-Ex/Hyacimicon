mod aha;
pub use aha::{AhaEquipment, AhaEquipmentId};
pub(crate) use crystal::Crystals;
pub(crate) mod crystal;
pub use crystal::{CrystalDrop, CrystalId, CrystalQuality, CrystalReward, GrantedCrystalReward};
mod equipment_box;
pub use equipment_box::{EquipmentBox, EquipmentBoxKind};
mod catalog;
pub use catalog::EquipmentCatalog;
mod pam;
mod privilege;
mod projector;
pub use projector::ProjectorKind;
mod reforge;
pub use reforge::{EquipmentKind, ReforgePool, ReforgeTarget};

use crate::{RunState, UnitId};

const EQUIPMENT_SLOTS: usize = 3;
pub(crate) const WEALTH_CROWN: u32 = 350701;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumable {
    RemovalWrench,
    AhaRemovalWrench,
    AhaFurnace,
    AhaPrivilegeCard,
    PrecisionWrench,
    EmployeeProjector,
    InternProjector,
    PerfectProjector,
    Furnace,
    PrivilegeCard,
    ChimeraProjector,
    ChimeraSnack,
    Other(u32),
}

/// 由当前对局在领取道具时签发。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsumableId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsumableInstance {
    pub id: ConsumableId,
    pub kind: Consumable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentLocation {
    Bag,
    Equipped { unit: UnitId, slot: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equipment {
    pub instance_id: u32,
    pub definition_id: u32,
    pub location: EquipmentLocation,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Items {
    catalog: std::sync::Arc<EquipmentCatalog>,
    furnace_uses: u32,
    projector_uses: [u32; 3],
    last_instance_id: u32,
    equipment: Vec<Equipment>,
    aha_bag: Vec<AhaEquipment>,
    aha_reforges: Vec<aha::Reforge>,
    removal_wrench_uses: u32,
    last_consumable_id: u32,
    consumables: Vec<ConsumableInstance>,
}

impl Items {
    fn consumable_index(&self, id: ConsumableId, kind: Consumable) -> Option<usize> {
        self.consumables
            .iter()
            .position(|item| item.id == id && item.kind == kind)
    }

    fn next_equipment_id(&mut self) -> u32 {
        self.last_instance_id = self
            .last_instance_id
            .checked_add(1)
            .expect("equipment instance IDs exhausted");
        self.last_instance_id
    }

    fn bag_index(&self, instance_id: u32) -> Option<usize> {
        self.equipment.iter().position(|item| {
            item.instance_id == instance_id && item.location == EquipmentLocation::Bag
        })
    }

    fn combine_pair(&mut self, keep: usize, consume: usize) -> bool {
        let Some(product) = self.catalog.product(
            self.equipment[keep].definition_id,
            self.equipment[consume].definition_id,
        ) else {
            return false;
        };
        self.equipment[keep].definition_id = product;
        self.equipment.remove(consume);
        true
    }

    pub(crate) fn return_to_bag(&mut self, owner: UnitId) -> std::ops::Range<usize> {
        self.return_slots_to_bag(owner, 0)
    }

    pub(crate) fn return_slots_to_bag(
        &mut self,
        owner: UnitId,
        first: usize,
    ) -> std::ops::Range<usize> {
        let mut slots = [None; EQUIPMENT_SLOTS];
        self.equipment.retain(|item| {
            if let EquipmentLocation::Equipped { unit, slot } = item.location
                && unit == owner
                && slot >= first
            {
                slots[slot] = Some(Equipment {
                    location: EquipmentLocation::Bag,
                    ..*item
                });
                return false;
            }
            true
        });
        let start = self.equipment.len();
        self.equipment.extend(slots.into_iter().flatten());
        start..self.equipment.len()
    }
}

impl RunState {
    /// 初始化时传入共享定义表。后续动作直接查询该表。
    pub fn with_equipment_catalog(mut self, catalog: std::sync::Arc<EquipmentCatalog>) -> Self {
        self.items.catalog = catalog;
        self
    }

    /// 普通拆装扳手的剩余次数。道具栏在次数大于零时展示一叠。
    pub fn removal_wrench_uses(&self) -> u32 {
        self.items.removal_wrench_uses
    }

    /// 按领取顺序读取独立道具实例。普通扳手的叠数由 removal_wrench_uses 提供。
    pub fn consumables(&self) -> &[ConsumableInstance] {
        &self.items.consumables
    }

    /// 在花园中选中指定种类和星级的奇美拉，成功后消耗这件道具。
    pub fn use_garden_item(&mut self, item: ConsumableId, target: crate::Chimera) -> bool {
        let Some(index) = self
            .items
            .consumables
            .iter()
            .position(|entry| entry.id == item)
        else {
            return false;
        };
        if !self.apply_garden_item(self.items.consumables[index].kind, target) {
            return false;
        }
        self.items.consumables.remove(index);
        true
    }

    pub(crate) fn grant_consumable(&mut self, item: Consumable) {
        if item == Consumable::RemovalWrench {
            self.items.removal_wrench_uses += 1;
            return;
        }
        let projector = match item {
            Consumable::EmployeeProjector => Some(ProjectorKind::Employee),
            Consumable::InternProjector => Some(ProjectorKind::Intern),
            Consumable::PerfectProjector => Some(ProjectorKind::Perfect),
            _ => None,
        };
        if let Some(kind) = projector {
            self.items.projector_uses[kind as usize] += 1;
            return;
        }
        if item == Consumable::Furnace {
            self.items.furnace_uses += 1;
            return;
        }
        let next = self
            .items
            .last_consumable_id
            .checked_add(1)
            .expect("consumable IDs exhausted");
        self.items.last_consumable_id = next;
        self.items.consumables.push(ConsumableInstance {
            id: ConsumableId(next),
            kind: item,
        });
    }

    /// 从道具栏消耗一把拆装扳手，将目标角色的装备按槽位顺序追加到部品栏。
    pub fn use_removal_wrench(&mut self, unit: UnitId) -> bool {
        if self.items.removal_wrench_uses == 0 || self.items.return_to_bag(unit).is_empty() {
            return false;
        }
        self.items.removal_wrench_uses -= 1;
        true
    }

    /// 使用指定的精密扳手卸下全部装备，该实例立即可再次使用。
    pub fn use_precision_wrench(&mut self, wrench: ConsumableId, unit: UnitId) -> bool {
        self.items.consumables.contains(&ConsumableInstance {
            id: wrench,
            kind: Consumable::PrecisionWrench,
        }) && !self.items.return_to_bag(unit).is_empty()
    }

    pub fn equipment(&self) -> &[Equipment] {
        &self.items.equipment
    }

    fn wealth_crowns(&self) -> impl Iterator<Item = &Equipment> {
        self.equipment()
            .iter()
            .filter(|item| item.definition_id == WEALTH_CROWN)
    }

    pub(crate) fn equipment_population(&self) -> usize {
        // 持有即生效，多件暂按一份。
        usize::from(self.wealth_crowns().next().is_some())
    }

    /// 在部品栏创建装备，返回本局签发的稳定实例 ID。
    pub fn add_equipment(&mut self, definition_id: u32) -> u32 {
        let id = self.items.add_equipment(definition_id);
        if definition_id == WEALTH_CROWN {
            self.sync_team_slots();
        }
        id
    }
}
impl Items {
    pub(crate) fn add_equipment(&mut self, definition_id: u32) -> u32 {
        let instance_id = self.next_equipment_id();
        self.equipment.push(Equipment {
            instance_id,
            definition_id,
            location: EquipmentLocation::Bag,
        });
        instance_id
    }
}
impl RunState {
    /// 用两件部品栏装备的实例 ID 合成，产物沿用第一件的 ID。
    pub fn combine_in_bag(&mut self, first_id: u32, second_id: u32) -> bool {
        if first_id == second_id {
            return false;
        }
        let (Some(first), Some(second)) = (
            self.items.bag_index(first_id),
            self.items.bag_index(second_id),
        ) else {
            return false;
        };
        let combined = self.items.combine_pair(first, second);
        if combined {
            self.sync_team_slots();
        }
        combined
    }

    pub fn equipment_slot_count(&self, unit: UnitId) -> usize {
        if self.is_summoned(unit) {
            usize::from(self.unit(unit).stars).min(EQUIPMENT_SLOTS)
        } else {
            EQUIPMENT_SLOTS
        }
    }

    /// 按实例 ID 将部品栏装备穿给本局有效角色。成功穿戴或合成返回 true。
    pub fn equip_from_bag(&mut self, instance_id: u32, unit: UnitId) -> bool {
        if !self.has_unit(unit) {
            return false;
        }
        let Some(index) = self.items.bag_index(instance_id) else {
            return false;
        };
        if !self.can_wear(unit, self.items.equipment[index].definition_id) {
            return false;
        }

        let mut slots = [None; EQUIPMENT_SLOTS];
        for (held, item) in self.items.equipment.iter().enumerate() {
            if let EquipmentLocation::Equipped { unit: owner, slot } = item.location
                && owner == unit
            {
                slots[slot] = Some(held);
            }
        }
        for held in slots.iter().flatten().copied() {
            if self.items.combine_pair(held, index) {
                self.sync_team_slots();
                return true;
            }
        }
        let Some(slot) = slots[..self.equipment_slot_count(unit)]
            .iter()
            .position(Option::is_none)
        else {
            return false;
        };
        self.items.equipment[index].location = EquipmentLocation::Equipped { unit, slot };
        true
    }

    /// index 是 equipment() 切片中的位置。
    pub fn set_equipment_location(&mut self, index: usize, location: EquipmentLocation) {
        if !self.location_available(location, self.equipment()[index]) {
            return;
        }
        self.items.equipment[index].location = location;
    }

    pub fn remove_equipment(&mut self, index: usize) -> Equipment {
        let removed = self.items.equipment.remove(index);
        if removed.definition_id == WEALTH_CROWN {
            self.sync_team_slots();
        }
        removed
    }

    /// 依角色与原装备槽排序；产物占用较早材料的位置，再将前三件装回角色。
    pub(crate) fn merge_equipment(&mut self, keep: UnitId, consumed: &[UnitId]) {
        let equipment = &mut self.items.equipment;
        let mut ordered = Vec::new();
        for (index, item) in equipment.iter().enumerate() {
            if let EquipmentLocation::Equipped { unit, slot } = item.location {
                let rank = if unit == keep {
                    0
                } else if let Some(i) = consumed.iter().position(|&id| id == unit) {
                    i + 1
                } else {
                    continue;
                };
                ordered.push((rank, slot, index));
            }
        }
        ordered.sort_unstable();
        let mut kept: Vec<usize> = Vec::new();
        let mut used = Vec::new();
        for (_, _, index) in ordered {
            let definition = equipment[index].definition_id;
            if let Some((earlier, product)) = kept.iter().find_map(|&previous| {
                self.items
                    .catalog
                    .product(equipment[previous].definition_id, definition)
                    .map(|product| (previous, product))
            }) {
                equipment[earlier].definition_id = product;
                used.push(index);
            } else {
                kept.push(index);
            }
        }
        for (slot, index) in kept.into_iter().enumerate() {
            equipment[index].location = if slot < EQUIPMENT_SLOTS {
                EquipmentLocation::Equipped { unit: keep, slot }
            } else {
                EquipmentLocation::Bag
            };
        }
        used.sort_unstable();
        for index in used.into_iter().rev() {
            equipment.remove(index);
        }
        self.sync_team_slots();
    }

    fn location_available(&self, location: EquipmentLocation, item: Equipment) -> bool {
        match location {
            EquipmentLocation::Bag => true,
            EquipmentLocation::Equipped { unit, slot } => {
                self.has_unit(unit)
                    && self.can_wear(unit, item.definition_id)
                    && slot < self.equipment_slot_count(unit)
                    && self
                        .equipment()
                        .iter()
                        .all(|e| e.instance_id == item.instance_id || e.location != location)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::place_equipment;
    #[test]
    fn bag_combination_keeps_first_selection_and_moves_only_consumed_material() {
        for reverse in [false, true] {
            let mut run = crate::tests::state().with_equipment_catalog(
                EquipmentCatalog::new([(2, 3, 20)], Default::default(), Default::default()).into(),
            );
            let a = run.add_equipment(2);
            let middle = run.add_equipment(7);
            let b = run.add_equipment(3);
            let (first, second) = if reverse { (b, a) } else { (a, b) };
            assert!(run.combine_in_bag(first, second));
            let result: Vec<_> = run
                .equipment()
                .iter()
                .map(|item| (item.instance_id, item.definition_id))
                .collect();
            let expected = if reverse {
                [(middle, 7), (first, 20)]
            } else {
                [(first, 20), (middle, 7)]
            };
            assert_eq!(result, expected);
            assert!(
                run.equipment()
                    .iter()
                    .all(|item| item.location == EquipmentLocation::Bag)
            );
            assert!(!run.combine_in_bag(first, second));
        }
    }

    #[test]
    fn bag_combination_requires_two_distinct_bag_instances_and_a_recipe() {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new([(2, 2, 20)], Default::default(), Default::default()).into(),
        );
        let unit = run.insert_unit(crate::Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let worn = place_equipment(&mut run, 2, EquipmentLocation::Equipped { unit, slot: 0 });
        let a = run.add_equipment(2);
        let b = run.add_equipment(2);
        let other = run.add_equipment(3);
        let before = run.equipment().to_vec();
        for (first, second) in [(a, a), (a, other), (a, worn), (worn, a)] {
            assert!(!run.combine_in_bag(first, second));
            assert_eq!(run.equipment(), before);
        }
        assert!(run.combine_in_bag(a, b));
    }

    #[test]
    fn individual_precision_wrenches_can_be_reused_immediately() {
        use crate::{CrystalQuality, CrystalReward, Unit};
        let mut run = crate::tests::state();
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            [
                Consumable::RemovalWrench,
                Consumable::Other(5),
                Consumable::PrecisionWrench,
                Consumable::PrecisionWrench,
            ]
            .map(CrystalReward::Item),
        );
        run.open_crystal(crystal).unwrap();
        let other = run.consumables()[0].id;
        let a = run.consumables()[1].id;
        let b = run.consumables()[2].id;
        assert_ne!(a, b);
        let unit = run.insert_unit(Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let gear = [2, 0, 1]
            .map(|slot| place_equipment(&mut run, 10, EquipmentLocation::Equipped { unit, slot }));
        assert!(!run.use_precision_wrench(other, unit));
        assert!(run.use_removal_wrench(unit));
        let wrenches = run.consumables().to_vec();
        for wrench in [a, a, b, b] {
            for id in gear {
                assert!(run.equip_from_bag(id, unit));
            }
            assert!(run.use_precision_wrench(wrench, unit));
            assert!(
                run.equipment()
                    .iter()
                    .all(|item| item.location == EquipmentLocation::Bag)
            );
            assert_eq!(run.consumables(), wrenches);
        }
    }

    #[test]
    fn crystal_wrench_returns_all_target_slots_in_order() {
        use crate::{CrystalQuality, CrystalReward, Position, Unit};
        let mut run = crate::tests::state();
        let [target, other] = [0, 1].map(|i| {
            run.insert_unit(Unit {
                character: crate::tests::character(i),
                stars: 1,
            })
        });
        run.set_position(Position::Field(0), Some(target)).unwrap();
        let worn = |unit, slot| EquipmentLocation::Equipped { unit, slot };
        let last = place_equipment(&mut run, 9, worn(target, 2));
        let untouched = place_equipment(&mut run, 9, worn(other, 0));
        let bag = run.add_equipment(10);
        let first = place_equipment(&mut run, 9, worn(target, 0));
        let middle = place_equipment(&mut run, 11, worn(target, 1));
        assert!(!run.use_removal_wrench(target));
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            [
                Consumable::Other(7),
                Consumable::RemovalWrench,
                Consumable::RemovalWrench,
            ]
            .map(CrystalReward::Item),
        );
        run.open_crystal(crystal).unwrap();
        assert_eq!(run.removal_wrench_uses(), 2);
        assert!(run.use_removal_wrench(target));
        assert!(!run.use_removal_wrench(target));
        assert_eq!(
            run.consumables()
                .iter()
                .map(|item| item.kind)
                .collect::<Vec<_>>(),
            [Consumable::Other(7)]
        );
        assert_eq!(run.field()[0], Some(target));
        assert_eq!(
            run.equipment()
                .iter()
                .map(|e| (e.instance_id, e.location))
                .collect::<Vec<_>>(),
            [
                (untouched, worn(other, 0)),
                (bag, EquipmentLocation::Bag),
                (first, EquipmentLocation::Bag),
                (middle, EquipmentLocation::Bag),
                (last, EquipmentLocation::Bag)
            ]
        );
        assert_eq!(run.removal_wrench_uses(), 1);
        assert!(run.use_removal_wrench(other));
        assert_eq!(run.removal_wrench_uses(), 0);
        assert!(run.equip_from_bag(first, target));
        assert!(!run.use_removal_wrench(target));
        let refill = run.add_crystal(
            CrystalQuality::Blue,
            [CrystalReward::Item(Consumable::RemovalWrench)],
        );
        run.open_crystal(refill).unwrap();
        assert_eq!(run.removal_wrench_uses(), 1);
        assert!(run.use_removal_wrench(target));
        assert_eq!(run.removal_wrench_uses(), 0);
    }

    #[test]
    fn full_loadout_combines_with_first_matching_slot_in_slot_order() {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new(
                [(9, 2, 20), (9, 3, 20)],
                Default::default(),
                Default::default(),
            )
            .into(),
        );
        let unit = run.insert_unit(crate::Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let equipped = |slot| EquipmentLocation::Equipped { unit, slot };
        let matching = run.add_equipment(9);
        place_equipment(&mut run, 3, equipped(2));
        place_equipment(&mut run, 1, equipped(0));
        place_equipment(&mut run, 2, equipped(1));
        let unmatched = run.add_equipment(77);
        let before = run.equipment().to_vec();
        assert!(!run.equip_from_bag(unmatched, unit));
        assert_eq!(run.equipment(), before);
        assert!(run.equip_from_bag(matching, unit));
        assert_eq!(
            run.equipment(),
            &[
                before[1],
                before[2],
                Equipment {
                    definition_id: 20,
                    ..before[3]
                },
                before[4]
            ]
        );
    }

    #[test]
    fn first_empty_slot_is_used_only_after_checking_recipes() {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new(
                [(2, 1, 12), (8, 3, 99)],
                Default::default(),
                Default::default(),
            )
            .into(),
        );
        let unit = run.insert_unit(crate::Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let other = run.insert_unit(crate::Unit {
            character: crate::tests::character(1),
            stars: 1,
        });
        place_equipment(
            &mut run,
            8,
            EquipmentLocation::Equipped {
                unit: other,
                slot: 0,
            },
        );
        place_equipment(&mut run, 1, EquipmentLocation::Equipped { unit, slot: 2 });
        let material = run.add_equipment(2);
        let third = run.add_equipment(3);
        assert!(run.equip_from_bag(material, unit));
        assert_eq!(run.equipment()[1].definition_id, 12);
        assert!(!run.equip_from_bag(material, unit));
        assert!(run.equip_from_bag(third, unit));
        assert_eq!(
            run.equipment()[2],
            Equipment {
                instance_id: third,
                definition_id: 3,
                location: EquipmentLocation::Equipped { unit, slot: 0 }
            }
        );
        assert!(!run.equip_from_bag(third, other));
    }

    #[test]
    fn removed_equipment_ids_are_not_reissued() {
        let mut run = crate::tests::state();
        let first = run.add_equipment(13);
        let second = run.add_equipment(13);
        assert_ne!(first, second);
        assert_eq!(run.remove_equipment(1).instance_id, second);
        let third = run.add_equipment(13);
        assert!(third > second);
        assert_eq!(run.equipment()[0].instance_id, first);
    }
}
