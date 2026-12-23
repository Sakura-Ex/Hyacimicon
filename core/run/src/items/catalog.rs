use super::{EquipmentKind, ReforgePool};
use std::collections::HashMap;

/// 所有局面共用的只读装备规则，局内实例与次数由各个局面持有。
#[derive(Debug, Default)]
pub struct EquipmentCatalog {
    completions: HashMap<u32, Vec<u32>>,
    recipes: Box<[(u32, u32, u32)]>,
    pub(super) reforge_pool: ReforgePool,
    pub(super) privilege_upgrades: HashMap<u32, u32>,
}

impl EquipmentCatalog {
    /// 4.7 S2 含红钻或蓝钻的配方（材料、材料、产物）。传给 new，可与其他材料配方合并。
    pub const S2_DIAMOND_RECIPES: [(u32, u32, u32); 21] = [
        (350601, 350601, super::WEALTH_CROWN),
        (350601, 350602, super::WEALTH_CROWN),
        (350602, 350602, super::WEALTH_CROWN),
        (350601, 350201, 355100202),
        (350601, 350202, 355100102),
        (350601, 350203, 355100302),
        (350601, 350204, 355100902),
        (350601, 350205, 355101002),
        (350601, 350206, 355100802),
        (350601, 350207, 355100402),
        (350601, 350208, 355100502),
        (350602, 350201, 355200102),
        (350602, 350202, 355200402),
        (350602, 350203, 355200802),
        (350602, 350204, 355200302),
        (350602, 350205, 355200602),
        (350602, 350206, 355200202),
        (350602, 350207, 355200502),
        (350602, 350208, 355200902),
        (350602, 352101, 355200702),
        (350601, 352101, 355200702),
    ];

    pub fn new(
        entries: impl IntoIterator<Item = (u32, u32, u32)>,
        reforge_pool: ReforgePool,
        privilege_upgrades: HashMap<u32, u32>,
    ) -> Self {
        let mut recipes: Vec<_> = entries
            .into_iter()
            .filter(|&(a, b, product)| ![a, b, product].into_iter().any(super::pam::implant))
            .map(|(a, b, product)| (a.min(b), a.max(b), product))
            .collect();
        recipes.sort_unstable();
        assert!(
            recipes
                .windows(2)
                .all(|pair| (pair[0].0, pair[0].1) != (pair[1].0, pair[1].1)),
            "duplicate equipment recipe"
        );
        let mut completions = HashMap::<u32, Vec<u32>>::new();
        for &(a, b, product) in &recipes {
            if reforge_pool.kind(a) == Some(EquipmentKind::Basic)
                && reforge_pool.kind(b) == Some(EquipmentKind::Basic)
                && reforge_pool.kind(product) == Some(EquipmentKind::Advanced)
            {
                for ingredient in [a, b] {
                    let choices = completions.entry(ingredient).or_default();
                    if !choices.contains(&product) {
                        choices.push(product);
                    }
                }
            }
        }
        Self {
            completions,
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

impl super::Items {
    pub(crate) fn complete_equipment(
        &mut self,
        ascended: bool,
        mut below: impl FnMut(usize) -> usize,
    ) -> bool {
        use super::EquipmentLocation;
        fn pick<T>(
            mut choices: impl Iterator<Item = T> + Clone,
            below: &mut impl FnMut(usize) -> usize,
        ) -> Option<T> {
            match choices.clone().count() {
                0 => None,
                1 => choices.next(),
                n => choices.nth(below(n)),
            }
        }

        let catalog = &self.catalog;
        let materials = |start| {
            self.equipment
                .iter()
                .enumerate()
                .skip(start)
                .filter_map(|(i, item)| {
                    if item.location != EquipmentLocation::Bag {
                        return None;
                    }
                    let products = catalog.completions.get(&item.definition_id)?;
                    Some((i, item.definition_id, products))
                })
        };
        if ascended {
            // 每对实例只计一次，保留靠前的物品栏位置。
            let pairs = materials(0).flat_map(|(i, a, _)| {
                materials(i + 1).filter_map(move |(j, b, _)| {
                    let product = catalog.product(a, b)?;
                    (catalog.kind(product) == Some(EquipmentKind::Advanced))
                        .then_some((i, j, product))
                })
            });
            let Some((i, j, product)) = pick(pairs, &mut below) else {
                return false;
            };
            self.equipment[i].definition_id = product;
            self.equipment.remove(j);
        } else {
            let Some((i, _, products)) = pick(materials(0), &mut below) else {
                return false;
            };
            let index = if products.len() == 1 {
                0
            } else {
                below(products.len())
            };
            self.equipment[i].definition_id = products[index];
        }
        true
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
