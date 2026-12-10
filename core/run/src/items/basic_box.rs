use crate::{Consumable, ConsumableId, EquipmentKind, RunState};

impl RunState {
    /// 四个候选按显示顺序传入，choice 为从零开始的选项下标。
    /// 成功消耗指定箱子，将选中的装备放进部品栏并返回实例 ID。
    pub fn open_basic_equipment_box(
        &mut self,
        box_id: ConsumableId,
        offers: &[u32; 4],
        choice: usize,
    ) -> Option<u32> {
        let &definition = offers.get(choice)?;
        let index = self
            .items
            .consumables
            .iter()
            .position(|item| item.id == box_id && item.kind == Consumable::BasicEquipmentBox)?;
        if !offers
            .iter()
            .all(|&id| self.items.catalog.kind(id) == Some(EquipmentKind::Basic))
        {
            return None;
        }
        let instance = self.add_equipment(definition);
        self.items.consumables.remove(index);
        Some(instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CrystalQuality, CrystalReward, EquipmentCatalog, EquipmentLocation, ReforgePool};

    #[test]
    fn chooses_one_of_four_basics_and_consumes_only_the_selected_box() {
        let catalog = EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![9, 7, 1, 3], vec![4], vec![5], vec![6], [10, 11]),
            Default::default(),
        );
        for (id, kind) in [
            (9, EquipmentKind::Basic),
            (4, EquipmentKind::Advanced),
            (5, EquipmentKind::Privilege),
            (6, EquipmentKind::StarEmblem),
            (11, EquipmentKind::Diamond),
        ] {
            assert_eq!(catalog.kind(id), Some(kind));
        }
        let mut run = crate::tests::state().with_equipment_catalog(catalog.into());
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            [
                Consumable::BasicEquipmentBox,
                Consumable::PrecisionWrench,
                Consumable::BasicEquipmentBox,
            ]
            .map(CrystalReward::Item),
        );
        run.open_crystal(crystal).unwrap();
        let inventory = run.consumables().to_vec();
        let box_id = inventory[2].id;
        let offers = [7, 1, 9, 3];
        assert_eq!(run.open_basic_equipment_box(box_id, &offers, 4), None);
        assert_eq!(
            run.open_basic_equipment_box(inventory[1].id, &offers, 0),
            None
        );
        for invalid in [4, 5, 6, 10, 99] {
            assert_eq!(
                run.open_basic_equipment_box(box_id, &[7, 1, 9, invalid], 0),
                None
            );
        }
        assert_eq!(run.consumables(), inventory);
        assert!(run.equipment().is_empty());
        let id = run.open_basic_equipment_box(box_id, &offers, 3).unwrap();
        assert_eq!(
            run.equipment(),
            &[crate::Equipment {
                instance_id: id,
                definition_id: 3,
                location: EquipmentLocation::Bag
            }]
        );
        assert_eq!(run.consumables(), &inventory[..2]);
        assert_eq!(run.open_basic_equipment_box(box_id, &offers, 3), None);
    }
}
