use super::{EquipmentKind, ReforgePool};
use std::collections::HashMap;

/// 所有局面共用的只读装备规则，局内实例与次数由各个局面持有。
#[derive(Debug, Default)]
pub struct EquipmentCatalog {
    recipes: Box<[(u32, u32, u32)]>,
    pub(super) reforge_pool: ReforgePool,
    pub(super) privilege_upgrades: HashMap<u32, u32>,
}

impl EquipmentCatalog {
    pub fn new(
        entries: impl IntoIterator<Item = (u32, u32, u32)>,
        reforge_pool: ReforgePool,
        privilege_upgrades: HashMap<u32, u32>,
    ) -> Self {
        let mut recipes: Vec<_> = entries
            .into_iter()
            .map(|(a, b, product)| (a.min(b), a.max(b), product))
            .collect();
        recipes.sort_unstable();
        assert!(
            recipes
                .windows(2)
                .all(|pair| (pair[0].0, pair[0].1) != (pair[1].0, pair[1].1)),
            "duplicate equipment recipe"
        );
        Self {
            recipes: recipes.into(),
            reforge_pool,
            privilege_upgrades,
        }
    }

    /// 查询已登记的装备定义所属种类。
    pub fn kind(&self, definition: u32) -> Option<EquipmentKind> {
        self.reforge_pool.kind(definition)
    }

    pub(super) fn product(&self, a: u32, b: u32) -> Option<u32> {
        self.recipes
            .binary_search_by_key(&(a.min(b), a.max(b)), |&(left, right, _)| (left, right))
            .ok()
            .map(|index| self.recipes[index].2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Consumable, CrystalQuality, CrystalReward, EquipmentLocation, ReforgeTarget, Unit,
    };
    use std::sync::Arc;

    #[test]
    fn shared_catalog_drives_all_three_actions_with_independent_run_state() {
        let catalog = Arc::new(EquipmentCatalog::new(
            [(1, 2, 3)],
            ReforgePool::new(vec![1, 2], vec![3, 4], vec![5], vec![], [8, 9]),
            [(4, 5)].into(),
        ));
        let mut run = crate::tests::state().with_equipment_catalog(Arc::clone(&catalog));
        let other = crate::tests::state().with_equipment_catalog(catalog);
        assert!(Arc::ptr_eq(&run.items.catalog, &other.items.catalog));
        let rewards = [Consumable::Furnace, Consumable::PrivilegeCard].map(CrystalReward::Item);
        let crystal = run.add_crystal(CrystalQuality::White, rewards);
        run.open_crystal(crystal).unwrap();
        let card = run.consumables()[0].id;
        let first = run.add_equipment(1);
        let second = run.add_equipment(2);
        assert!(run.combine_in_bag(first, second));
        assert!(run.use_furnace(ReforgeTarget::BagEquipment(first), |_| unreachable!()));
        let unit = run.insert_unit(Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        assert!(run.equip_from_bag(first, unit));
        assert!(run.use_privilege_card(card, first));
        let item = run.equipment()[0];
        assert_eq!(
            (item.instance_id, item.definition_id, item.location),
            (first, 5, EquipmentLocation::Bag)
        );
        assert!(other.equipment().is_empty());
    }
}
