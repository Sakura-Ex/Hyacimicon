//! 装备与道具库存。上阵、出售或合成时由运营状态同步羁绊和人口。
mod aha;
mod catalog;
mod consumable;
mod craft;
pub(crate) mod crystal;
mod diamond;
mod dice;
mod equipment_box;
mod implant;
mod projector;
mod reforge;
mod templates;
mod temporary;
mod wear;

pub use aha::{AhaEquipment, AhaEquipmentId};
pub use catalog::EquipmentCatalog;
pub use consumable::{Consumable, ConsumableId, ConsumableInstance};
pub use crystal::Crystals;
pub use crystal::{
    CrystalDrop, CrystalId, CrystalQuality, CrystalReward, GrantedCrystalReward, InvestmentCrystal,
};
pub use equipment_box::{EquipmentBox, EquipmentBoxKind};
pub use projector::ProjectorKind;
pub use reforge::{EquipmentKind, ReforgePool, ReforgeTarget};
pub use templates::TraitEquipment;

pub(crate) use crate::generated_run_catalog::DICE;
pub(crate) use aha::AhaWear;
pub(crate) use diamond::WEALTH_DIAMOND;
pub(crate) use implant::PAM;

use crate::{RunState, UnitId, event::RunEvent, generated_run_catalog::star_emblem};

const EQUIPMENT_SLOTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentLocation {
    Bag,
    /// 场上角色独立的普通改件位。
    Implant {
        unit: UnitId,
    },
    Equipped {
        unit: UnitId,
        slot: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equipment {
    pub instance_id: u32,
    pub definition_id: u32,
    pub location: EquipmentLocation,
}

impl Equipment {
    // 复制装备保留原持有者，改件使用独立位置。
    pub(crate) fn worn_by(&self, owner: UnitId) -> bool {
        matches!(self.location,EquipmentLocation::Equipped{unit,..} if unit==owner)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Items {
    catalog: std::sync::Arc<EquipmentCatalog>,
    furnace_uses: u32,
    lucky_tokens: u32,
    projector_uses: [u32; ProjectorKind::ALL.len()],
    last_instance_id: u32,
    gold_trash_count: u8,
    first_advanced: Option<craft::FirstAdvanced>,
    templates: Option<Box<templates::Templates>>,
    equipment: Vec<Equipment>,
    dice: Vec<dice::DiceRoll>,
    diamonds: Vec<(diamond::DiamondSource, u8)>,
    aha_bag: Vec<AhaEquipment>,
    // 角色穿戴中的阿哈原件，以实例和定义同时匹配。合成、分解后的成品走普通装备规则。
    shared_aha: Vec<AhaEquipment>,
    aha_reforges: Vec<aha::Reforge>,
    removal_wrench_uses: u32,
    last_consumable_id: u32,
    consumables: Vec<ConsumableInstance>,
}

pub(crate) struct ReturnedEquipment {
    ordinary: std::ops::Range<usize>,
    aha: std::ops::Range<usize>,
}
impl ReturnedEquipment {
    pub(crate) fn is_empty(&self) -> bool {
        self.ordinary.is_empty() && self.aha.is_empty()
    }
}

impl Items {
    pub(crate) fn kind(&self, definition: u32) -> Option<EquipmentKind> {
        self.catalog.kind(definition)
    }

    pub(crate) fn knows_equipment(&self, definition: u32) -> bool {
        self.kind(definition).is_some()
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

    // 升星合装会批量移除材料，先写入成品并记录是否需要重算人口。
    fn apply_recipe(&mut self, keep: usize, consume: usize, product: u32) -> bool {
        let first = std::mem::replace(&mut self.equipment[keep].definition_id, product);
        [first, self.equipment[consume].definition_id, product].contains(&WEALTH_DIAMOND)
    }

    pub(crate) fn return_to_bag(&mut self, owner: UnitId) -> ReturnedEquipment {
        self.return_slots_to_bag(owner, 0)
    }

    pub(crate) fn return_slots_to_bag(&mut self, owner: UnitId, first: usize) -> ReturnedEquipment {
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
        let aha = self.aha_bag.len();
        for piece in slots.into_iter().flatten() {
            if !self.return_shared_aha(piece) {
                self.equipment.push(piece);
            }
        }
        ReturnedEquipment {
            ordinary: start..self.equipment.len(),
            aha: aha..self.aha_bag.len(),
        }
    }

    fn ordinary_bag_count(&self, limit: usize) -> usize {
        self.equipment()
            .iter()
            .filter(|e| {
                e.location == EquipmentLocation::Bag && !implant::is_implant(e.definition_id)
            })
            .take(limit)
            .count()
    }

    pub fn equipment(&self) -> &[Equipment] {
        &self.equipment
    }

    pub(super) fn worn_slots(&self, unit: UnitId) -> [Option<usize>; EQUIPMENT_SLOTS] {
        let mut slots = [None; EQUIPMENT_SLOTS];
        for (index, piece) in self.equipment.iter().enumerate() {
            if let EquipmentLocation::Equipped { unit: owner, slot } = piece.location
                && owner == unit
            {
                slots[slot] = Some(index);
            }
        }
        slots
    }

    pub(crate) fn allocate_suit(&mut self) -> [u32; 3] {
        std::array::from_fn(|_| self.next_equipment_id())
    }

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
    /// 初始化时传入共享定义表。后续动作直接查询该表。
    pub fn with_equipment_catalog(mut self, catalog: std::sync::Arc<EquipmentCatalog>) -> Self {
        self.items.catalog = catalog;
        self
    }

    pub(crate) fn rust_stacks(&self) -> u8 {
        if !self.has_affix(crate::affix::RUST) {
            return 0;
        }
        self.items.ordinary_bag_count(10) as u8
    }

    pub(crate) fn grant_equipment(&mut self, definition: u32) {
        self.grant_resolved(crate::reward::ResolvedReward::Equipment(definition));
    }

    pub(crate) fn receive_equipment(
        &mut self,
        definition: u32,
    ) -> crate::items::GrantedCrystalReward {
        let definition = self.effects.received_item(definition);
        if let Some(kind) = self.effects.modifiers().basic_box.or_else(|| {
            (self.companion.effect() == 110002).then_some(crate::items::EquipmentBoxKind::Basic)
        }) && self.items.catalog.kind(definition) == Some(EquipmentKind::Basic)
        {
            self.grant_reward_box(kind);
            return crate::items::GrantedCrystalReward::Box(kind);
        }
        let definition = self.companion.turbulent_item(definition);
        let definition = self.convert_equipment(definition);
        self.store_equipment(definition);
        crate::items::GrantedCrystalReward::Equipment(definition)
    }

    /// 在部品栏创建装备，返回本局签发的稳定实例 ID。
    pub fn add_equipment(&mut self, definition_id: u32) -> u32 {
        self.store_equipment(self.convert_equipment(definition_id))
    }

    fn store_equipment(&mut self, definition_id: u32) -> u32 {
        let id = self.items.add_equipment(definition_id);
        self.on_new_equipment(definition_id);
        if definition_id == WEALTH_DIAMOND {
            self.sync_diamonds();
        }
        id
    }

    fn sync_diamonds(&mut self) {
        if self.items.sync_diamonds() {
            self.sync_field_slots();
        }
    }

    fn equipment_sale(&self, instance: u32) -> Option<(usize, u32)> {
        if !self.effects.shop().equipment_sales || self.items.is_borrowed(instance) {
            return None;
        }
        let index = self.items.bag_index(instance)?;
        let price = crate::generated_run_catalog::equipment_sale_price(
            self.items.equipment()[index].definition_id,
        )?;
        Some((index, price))
    }

    /// 装备变现的部品栏报价。已穿戴、未开放出售或物品类型不符时返回 None。
    pub fn equipment_sale_price(&self, instance: u32) -> Option<u32> {
        self.equipment_sale(instance).map(|(_, price)| price)
    }

    /// 按实例编号出售一件部品栏装备，收回宝钻提供的人口并发放金币。返回本次报价。
    pub fn sell_equipment(&mut self, instance: u32) -> Option<u32> {
        let (index, price) = self.equipment_sale(instance)?;
        self.remove_equipment(index);
        self.economy.credit(price);
        Some(price)
    }

    pub fn remove_equipment(&mut self, index: usize) -> Equipment {
        self.items.forget_shared_aha(index);
        let item = self.items.equipment.remove(index);
        if item.definition_id == WEALTH_DIAMOND {
            self.sync_diamonds();
        } else if star_emblem(item.definition_id).is_some() {
            self.dispatch(RunEvent::EmblemMoved {
                from: item.location,
                to: EquipmentLocation::Bag,
            });
        }
        item
    }

    /// 以对应简易或进阶定义创建阿哈版装备，放入专属部品栏。
    pub fn add_aha_equipment(&mut self, definition_id: u32) -> Option<AhaEquipmentId> {
        if implant::is_implant(definition_id) {
            return None;
        }
        if !matches!(
            self.items.catalog.kind(definition_id),
            Some(EquipmentKind::Basic | EquipmentKind::Advanced)
        ) {
            return None;
        }
        let piece = self.items.new_aha_piece(definition_id);
        self.items.aha_bag.push(piece);
        Some(piece.instance_id)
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
                .items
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
                run.items
                    .equipment()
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
        let before = run.items.equipment().to_vec();
        for (first, second) in [(a, a), (a, other), (a, worn), (worn, a)] {
            assert!(!run.combine_in_bag(first, second));
            assert_eq!(run.items.equipment(), before);
        }
        assert!(run.combine_in_bag(a, b));
    }

    #[test]
    fn rust_skips_ordinary_mods_and_worn_equipment() {
        let mut run = crate::simulation::s2_fixture();
        let ch = run.catalog().character_id(1, 0);
        let unit = run.insert_unit(crate::Unit {
            character: ch,
            stars: 1,
        });
        run.set_position(crate::Position::Field(0), Some(unit))
            .unwrap();
        let item = run.add_equipment(350201);
        run.add_equipment(353201);
        run.add_equipment(353103);
        assert_eq!(run.items.ordinary_bag_count(10), 1);
        assert!(run.equip_from_bag(item, unit));
        assert_eq!(run.items.ordinary_bag_count(10), 0);
    }

    #[test]
    fn individual_precision_wrenches_can_be_reused_immediately() {
        use crate::{
            Unit,
            items::{CrystalQuality, CrystalReward},
        };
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
        let other = run.items.consumables()[0].id;
        let a = run.items.consumables()[1].id;
        let b = run.items.consumables()[2].id;
        assert_ne!(a, b);
        let unit = run.insert_unit(Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let gear = [2, 0, 1]
            .map(|slot| place_equipment(&mut run, 10, EquipmentLocation::Equipped { unit, slot }));
        assert!(!run.use_precision_wrench(other, unit));
        assert!(run.use_removal_wrench(unit));
        let wrenches = run.items.consumables().to_vec();
        for wrench in [a, a, b, b] {
            for id in gear {
                assert!(run.equip_from_bag(id, unit));
            }
            assert!(run.use_precision_wrench(wrench, unit));
            assert!(
                run.items
                    .equipment()
                    .iter()
                    .all(|item| item.location == EquipmentLocation::Bag)
            );
            assert_eq!(run.items.consumables(), wrenches);
        }
    }

    #[test]
    fn crystal_wrench_returns_all_target_slots_in_order() {
        use crate::{
            Position, Unit,
            items::{CrystalQuality, CrystalReward},
        };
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
        assert_eq!(run.items.removal_wrench_uses(), 2);
        assert!(run.use_removal_wrench(target));
        assert!(!run.use_removal_wrench(target));
        assert_eq!(
            run.items
                .consumables()
                .iter()
                .map(|item| item.kind)
                .collect::<Vec<_>>(),
            [Consumable::Other(7)]
        );
        assert_eq!(run.board.field()[0], Some(target));
        assert_eq!(
            run.items
                .equipment()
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
        assert_eq!(run.items.removal_wrench_uses(), 1);
        assert!(run.use_removal_wrench(other));
        assert_eq!(run.items.removal_wrench_uses(), 0);
        assert!(run.equip_from_bag(first, target));
        assert!(!run.use_removal_wrench(target));
        let refill = run.add_crystal(
            CrystalQuality::Blue,
            [CrystalReward::Item(Consumable::RemovalWrench)],
        );
        run.open_crystal(refill).unwrap();
        assert_eq!(run.items.removal_wrench_uses(), 1);
        assert!(run.use_removal_wrench(target));
        assert_eq!(run.items.removal_wrench_uses(), 0);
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
        let before = run.items.equipment().to_vec();
        assert!(!run.equip_from_bag(unmatched, unit));
        assert_eq!(run.items.equipment(), before);
        assert!(run.equip_from_bag(matching, unit));
        assert_eq!(
            run.items.equipment(),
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
        assert_eq!(run.items.equipment()[1].definition_id, 12);
        assert!(!run.equip_from_bag(material, unit));
        assert!(run.equip_from_bag(third, unit));
        assert_eq!(
            run.items.equipment()[2],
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
        assert_eq!(run.items.equipment()[0].instance_id, first);
    }
}
