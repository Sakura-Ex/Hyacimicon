use crate::{Consumable, ConsumableId, RunState};

impl RunState {
    /// 升级一件装备，使用普通卡或扣除一次商会卡充能。已穿戴的产物回到部品栏。
    pub fn use_privilege_card(&mut self, card: ConsumableId, equipment_id: u32) -> bool {
        let charged = self
            .items
            .consumable_index(card, Consumable::ChamberCard)
            .is_some();
        if charged && self.chamber().charges == 0 {
            return false;
        }
        let items = &mut self.items;
        if items.is_borrowed(equipment_id) {
            return false;
        }
        let Some(card_index) = items.consumable_index(
            card,
            if charged {
                Consumable::ChamberCard
            } else {
                Consumable::PrivilegeCard
            },
        ) else {
            return false;
        };
        let Some(index) = items
            .equipment
            .iter()
            .position(|item| item.instance_id == equipment_id)
        else {
            return false;
        };
        let equipment = &mut items.equipment[index];
        let upgrade = if equipment.definition_id == crate::generated_run_catalog::TRASH {
            Some(crate::generated_run_catalog::GOLD_TRASH)
        } else {
            items.catalog.privilege(equipment.definition_id)
        };
        let Some(upgrade) = upgrade else {
            return false;
        };
        equipment.definition_id = items.catalog.converted(upgrade, self.effects.dissolution());
        if equipment.location != crate::EquipmentLocation::Bag {
            let mut upgraded = items.equipment.remove(index);
            upgraded.location = crate::EquipmentLocation::Bag;
            items.equipment.push(upgraded);
        }
        items.forget_shared_id(equipment_id);
        if charged {
            self.consume_chamber_charge();
        } else {
            items.consumables.remove(card_index);
        }
        self.on_new_equipment(upgrade);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CrystalQuality, CrystalReward, EquipmentLocation, Unit};

    #[test]
    fn privilege_card_upgrades_only_the_selected_instance_and_spends_only_the_selected_card() {
        let mut run = crate::tests::state().with_equipment_catalog(
            crate::EquipmentCatalog::new([], Default::default(), [(35030101, 35040101)].into())
                .into(),
        );
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            [
                Consumable::PrivilegeCard,
                Consumable::PrecisionWrench,
                Consumable::PrivilegeCard,
            ]
            .map(CrystalReward::Item),
        );
        run.open_crystal(crystal).unwrap();
        let first = run.consumables()[0].id;
        let wrench = run.consumables()[1].id;
        let second = run.consumables()[2].id;
        let bag = run.add_equipment(35030101);
        let unit = run.insert_unit(Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let slot = |slot| EquipmentLocation::Equipped { unit, slot };
        crate::tests::place_equipment(&mut run, 35030101, slot(0));
        let selected = crate::tests::place_equipment(&mut run, 35030101, slot(1));
        run.add_equipment(77);
        let before = run.equipment().to_vec();
        assert!(!run.use_privilege_card(wrench, selected));
        assert!(run.use_privilege_card(second, selected));
        assert_eq!(
            run.equipment()[3],
            crate::Equipment {
                definition_id: 35040101,
                location: EquipmentLocation::Bag,
                ..before[2]
            }
        );
        assert_eq!(run.equipment()[2], before[3]);
        assert_eq!(run.equipment()[..2], before[..2]);
        assert!(!run.use_privilege_card(first, selected));
        assert!(!run.use_privilege_card(second, bag));
        let removed = run.add_equipment(35030101);
        run.remove_equipment(4);
        assert!(!run.use_privilege_card(first, removed));
        assert!(run.use_privilege_card(first, bag));
        assert_eq!(
            run.equipment()[0],
            crate::Equipment {
                definition_id: 35040101,
                ..before[0]
            }
        );
        assert_eq!(run.consumables().len(), 1);
        assert_eq!(run.consumables()[0].id, wrench);
    }
}
