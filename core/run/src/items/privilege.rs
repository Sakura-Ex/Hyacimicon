use crate::{Consumable, ConsumableId, RunState};
use std::{collections::HashMap, sync::Arc};

impl RunState {
    /// 在局面初始化时提供进阶装备到对应特权装备的定义 ID 映射。
    pub fn with_privilege_upgrades(mut self, upgrades: Arc<HashMap<u32, u32>>) -> Self {
        self.items.privilege_upgrades = upgrades;
        self
    }

    /// 消耗选中的普通卡，原地升级部品栏或角色身上选中的一件装备。
    pub fn use_privilege_card(&mut self, card: ConsumableId, equipment_id: u32) -> bool {
        let items = &mut self.items;
        let Some(card_index) = items
            .consumables
            .iter()
            .position(|item| item.id == card && item.kind == Consumable::PrivilegeCard)
        else {
            return false;
        };
        let Some(equipment) = items
            .equipment
            .iter_mut()
            .find(|item| item.instance_id == equipment_id)
        else {
            return false;
        };
        let Some(&upgrade) = items.privilege_upgrades.get(&equipment.definition_id) else {
            return false;
        };
        equipment.definition_id = upgrade;
        items.consumables.remove(card_index);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CrystalQuality, CrystalReward, EquipmentLocation, Unit};

    #[test]
    fn privilege_card_upgrades_only_the_selected_instance_and_spends_only_the_selected_card() {
        let mut run = crate::tests::state()
            .with_privilege_upgrades(Arc::new(HashMap::from([(35030101, 35040101)])));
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
        let before = run.equipment().to_vec();
        assert!(!run.use_privilege_card(wrench, selected));
        assert!(run.use_privilege_card(second, selected));
        assert_eq!(
            run.equipment()[2],
            crate::Equipment {
                definition_id: 35040101,
                ..before[2]
            }
        );
        assert_eq!(run.equipment()[..2], before[..2]);
        assert!(!run.use_privilege_card(first, selected));
        assert!(!run.use_privilege_card(second, bag));
        let removed = run.add_equipment(35030101);
        run.remove_equipment(3);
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
