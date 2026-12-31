//! 手动穿戴、身上合成和升星合装共用装备限制。
use super::{Equipment, EquipmentLocation, implant};
use crate::{
    CharacterId, RunState, UnitId,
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
            && !self.equipment().iter().any(|other| {
                other.instance_id != item.instance_id
                    && matches!(other.location, EquipmentLocation::Equipped { unit: held, .. } if held == unit)
                    && conflict(other.definition_id, item.definition_id)
            })
    }

    // 额外羁绊由同名角色共享，备战席上的星徽也要退回。
    pub(crate) fn return_conflicting_emblems(&mut self, character: CharacterId) {
        for index in 0..self.equipment().len() {
            let piece = self.equipment()[index];
            if let EquipmentLocation::Equipped { unit, .. } = piece.location
                && self.unit(unit).character == character
                && !self.can_wear_as(character, piece.definition_id)
            {
                self.set_equipment_location(index, EquipmentLocation::Bag);
            }
        }
    }

    pub(crate) fn return_incompatible_equipment(&mut self, id: UnitId, target: CharacterId) {
        for index in 0..self.equipment().len() {
            let piece = self.equipment()[index];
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
}

#[test]
fn incompatible_products_return_to_the_bag() {
    let mut run = crate::tests::state();
    crate::tests::place_front(&mut run);
    let unit = run.field()[0].unwrap();
    let unique = run.add_equipment(35030308);
    assert!(run.equip_from_bag(unique, unit));
    for (a, b, product) in [(350208, 350203, 35030308), (350204, 350204, 35030404)] {
        let [held, incoming] = [a, b].map(|id| run.add_equipment(id));
        assert!(run.equip_from_bag(held, unit));
        assert!(run.equip_from_bag(incoming, unit));
        let piece = run.equipment().last().unwrap();
        assert_eq!(piece.instance_id, held);
        assert_eq!(piece.definition_id, product);
        assert_eq!(piece.location, EquipmentLocation::Bag);
        assert!(!run.equip_from_bag(held, unit));
    }
    let radiant = run.add_equipment(35040404);
    assert!(!run.equip_from_bag(radiant, unit));
}
