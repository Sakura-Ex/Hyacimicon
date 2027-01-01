//! 手动穿戴、身上合成和升星合装共用装备限制。
use super::{AhaEquipmentId, EQUIPMENT_SLOTS, Equipment, EquipmentLocation, implant};
use crate::{
    CharacterId, RunState, UnitId,
    event::RunEvent,
    generated_run_catalog::{occupies_all_slots, star_emblem, unique_equipment},
};

pub(super) fn conflict(a: u32, b: u32) -> bool {
    occupies_all_slots(a) || occupies_all_slots(b) || (a == b && unique_equipment(a))
}

impl RunState {
    pub(super) fn can_wear_as(&self, character: CharacterId, definition: u32) -> bool {
        if implant::is_implant(definition) {
            return false;
        }
        let Some(emblem) = star_emblem(definition) else {
            return true;
        };
        // 子目录可能只绑定了角色，仍要排除赛季表中自带该羁绊的角色。
        if self
            .catalog
            .s2_role(character)
            .is_some_and(|role| emblem.members.contains(&role))
        {
            return false;
        }
        self.catalog
            .s2_trait(emblem.trait_number)
            .is_none_or(|id| !self.has_non_emblem_trait(character, id))
    }

    pub(super) fn can_wear(&self, unit: UnitId, item: Equipment) -> bool {
        self.suit_instances(unit).is_none() && self.can_wear_as(self.unit(unit).character, item.definition_id)
            && !self.items.equipment().iter().any(|other| {
                other.instance_id != item.instance_id
                    && matches!(other.location, EquipmentLocation::Equipped { unit: held, .. } if held == unit)
                    && conflict(other.definition_id, item.definition_id)
            })
    }

    // 额外羁绊由同名角色共享，备战席上的星徽也要退回。
    pub(crate) fn return_conflicting_emblems(&mut self, character: CharacterId) {
        for index in 0..self.items.equipment().len() {
            let piece = self.items.equipment()[index];
            if let EquipmentLocation::Equipped { unit, .. } = piece.location
                && self.unit(unit).character == character
                && !self.can_wear_as(character, piece.definition_id)
            {
                self.set_equipment_location(index, EquipmentLocation::Bag);
            }
        }
    }

    pub(crate) fn return_incompatible_equipment(&mut self, id: UnitId, target: CharacterId) {
        for index in 0..self.items.equipment().len() {
            let piece = self.items.equipment()[index];
            if match piece.location {
                EquipmentLocation::Implant { unit } => {
                    unit == id && !self.implant_compatible(target, piece.definition_id)
                }
                EquipmentLocation::Equipped { unit, .. } => {
                    unit == id && !self.can_wear_as(target, piece.definition_id)
                }
                EquipmentLocation::Bag => false,
            } {
                self.items.equipment[index].location = EquipmentLocation::Bag;
            }
        }
    }

    pub fn equipment_slot_count(&self, unit: UnitId) -> usize {
        if self.is_summoned(unit) {
            usize::from(self.unit(unit).stars).min(EQUIPMENT_SLOTS)
        } else {
            EQUIPMENT_SLOTS
        }
    }

    /// 按实例 ID 将部品栏装备穿给本局有效角色。成功穿戴或合成返回 true。
    /// 直接穿戴冲突时返回 false。合成会消耗材料，无法穿戴的成品退回部品栏。
    pub fn equip_from_bag(&mut self, instance_id: u32, unit: UnitId) -> bool {
        if !self.units.contains(unit) {
            return false;
        }
        let Some(index) = self.items.bag_index(instance_id) else {
            return false;
        };
        let definition = self.items.equipment[index].definition_id;
        if implant::is_implant(definition) {
            if !self.can_install_implant(unit, definition) {
                return false;
            }
            self.items.return_implant(unit);
            self.items.equipment[index].location = EquipmentLocation::Implant { unit };
            return true;
        }
        if !self.can_wear(unit, self.items.equipment[index]) {
            return false;
        }

        let slots = self.items.worn_slots(unit);
        for held in slots.iter().flatten().copied() {
            let piece = self.items.equipment()[held];
            let incoming = self.items.equipment()[index].definition_id;
            if let Some(product) = self
                .items
                .catalog
                .product(piece.definition_id, incoming)
                .or_else(|| self.fusion_product(held, index))
            {
                self.combine_pair(held, index, product);
                self.fuse_worn(unit);
                self.dispatch(RunEvent::EquipmentChanged(unit));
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
        if star_emblem(self.items.equipment()[index].definition_id).is_some() {
            self.dispatch(RunEvent::EquipmentChanged(unit));
        }
        true
    }

    /// index 是 equipment() 切片中的位置。
    pub fn set_equipment_location(&mut self, index: usize, location: EquipmentLocation) {
        if !self.location_available(location, self.items.equipment()[index]) {
            return;
        }
        let previous = self.items.equipment[index];
        if location == EquipmentLocation::Bag && self.items.return_shared_aha(previous) {
            self.items.equipment.remove(index);
            return;
        }
        self.items.equipment[index].location = location;
        if star_emblem(previous.definition_id).is_some() {
            self.dispatch(RunEvent::EmblemMoved {
                from: previous.location,
                to: location,
            });
        } else if let EquipmentLocation::Equipped { unit, .. } = location {
            self.fuse_worn(unit);
        }
    }

    fn location_available(&self, location: EquipmentLocation, item: Equipment) -> bool {
        match location {
            EquipmentLocation::Bag => true,
            EquipmentLocation::Implant { unit } => {
                self.can_install_implant(unit, item.definition_id)
                    && self.items.equipped_implant(unit).is_none()
            }
            EquipmentLocation::Equipped { unit, slot } => {
                self.units.contains(unit)
                    && self.can_wear(unit, item)
                    && (slot == 0 || !occupies_all_slots(item.definition_id))
                    && slot < self.equipment_slot_count(unit)
                    && self
                        .items
                        .equipment()
                        .iter()
                        .all(|e| e.instance_id == item.instance_id || e.location != location)
            }
        }
    }

    /// 独乐乐不如众乐乐。角色沿用普通穿戴限制和合装顺序，卸下未加工的原件时退回阿哈栏。
    pub fn equip_aha_on_character(&mut self, id: AhaEquipmentId, unit: UnitId) -> bool {
        if self.effects.shop().shared_aha.is_none()
            || !self.units.contains(unit)
            || self.is_summoned(unit)
        {
            return false;
        }
        let Some(index) = self.items.aha_bag.iter().position(|x| x.instance_id == id) else {
            return false;
        };
        let piece = self.items.aha_bag[index];
        // 两个栏共用装备实例编号。穿戴失败时仅清除本次临时放入的原件。
        let definition_id = self.convert_equipment(piece.definition_id);
        self.items.equipment.push(Equipment {
            instance_id: id.number(),
            definition_id,
            location: EquipmentLocation::Bag,
        });
        if !self.equip_from_bag(id.number(), unit) {
            self.items.equipment.pop();
            return false;
        }
        self.items.finish_aha_transfer(index);
        true
    }
}

#[test]
fn incompatible_products_return_to_the_bag() {
    let mut run = crate::tests::state();
    crate::tests::place_front(&mut run);
    let unit = run.board.field()[0].unwrap();
    let unique = run.add_equipment(35030308);
    assert!(run.equip_from_bag(unique, unit));
    for (a, b, product) in [(350208, 350203, 35030308), (350204, 350204, 35030404)] {
        let [held, incoming] = [a, b].map(|id| run.add_equipment(id));
        assert!(run.equip_from_bag(held, unit));
        assert!(run.equip_from_bag(incoming, unit));
        let piece = run.items.equipment().last().unwrap();
        assert_eq!(piece.instance_id, held);
        assert_eq!(piece.definition_id, product);
        assert_eq!(piece.location, EquipmentLocation::Bag);
        assert!(!run.equip_from_bag(held, unit));
    }
    let radiant = run.add_equipment(35040404);
    assert!(!run.equip_from_bag(radiant, unit));
}
