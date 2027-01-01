use super::{EquipmentKind, ReforgePool};
use crate::generated_run_catalog::EQUIPMENT_RECIPES;
use std::collections::HashMap;

type Recipe = (u32, u32, u32);

/// 局面共享的只读装备规则。默认使用 S2 配方，重铸池和特权升级表默认为空。
#[derive(Debug, Default)]
pub struct EquipmentCatalog {
    completions: HashMap<u32, Vec<u32>>,
    products: Vec<u32>,
    custom_recipes: Option<Box<[Recipe]>>,
    pub(super) reforge_pool: ReforgePool,
    pub(super) privilege_upgrades: HashMap<u32, u32>,
}

impl EquipmentCatalog {
    /// 复用 S2 静态配方，按传入的装备池和升级表开放重铸、补全和特权升级。
    ///
    /// ```
    /// use run_core::{Layout, RunState, board::CharacterCatalog, items::{EquipmentCatalog, ReforgePool}};
    /// let pool = ReforgePool::new(vec![350207], vec![], vec![], vec![355200502], [350601, 350602]);
    /// let catalog = EquipmentCatalog::s2(pool, Default::default());
    /// let roles = CharacterCatalog::new(Default::default());
    /// let layout = Layout { field: 4, bench: 2, offers: 1 };
    /// let mut run = RunState::empty(layout, roles.into()).with_equipment_catalog(catalog.into());
    /// let [a, b] = [350602, 350207].map(|id| run.add_equipment(id));
    /// assert!(run.combine_in_bag(a, b));
    /// assert_eq!(run.items().equipment()[0].definition_id, 355200502);
    /// ```
    pub fn s2(reforge_pool: ReforgePool, privilege_upgrades: HashMap<u32, u32>) -> Self {
        Self::build(None, reforge_pool, privilege_upgrades)
    }

    /// 使用自定义配方。传入空表时关闭合成。
    pub fn new(
        entries: impl IntoIterator<Item = (u32, u32, u32)>,
        reforge_pool: ReforgePool,
        privilege_upgrades: HashMap<u32, u32>,
    ) -> Self {
        let mut recipes: Vec<_> = entries
            .into_iter()
            .filter(|&(a, b, product)| ![a, b, product].into_iter().any(super::implant::is_implant))
            .map(|(a, b, product)| (a.min(b), a.max(b), product))
            .collect();
        recipes.sort_unstable();
        assert!(
            recipes
                .windows(2)
                .all(|pair| (pair[0].0, pair[0].1) != (pair[1].0, pair[1].1)),
            "duplicate equipment recipe"
        );
        Self::build(Some(recipes.into()), reforge_pool, privilege_upgrades)
    }

    fn build(
        custom_recipes: Option<Box<[Recipe]>>,
        reforge_pool: ReforgePool,
        privilege_upgrades: HashMap<u32, u32>,
    ) -> Self {
        let mut products = Vec::new();
        let mut completions = HashMap::<u32, Vec<u32>>::new();
        for &(a, b, product) in custom_recipes.as_deref().unwrap_or(EQUIPMENT_RECIPES) {
            if reforge_pool.kind(a) == Some(EquipmentKind::Basic)
                && reforge_pool.kind(b) == Some(EquipmentKind::Basic)
                && reforge_pool.kind(product) == Some(EquipmentKind::Advanced)
            {
                if !products.contains(&product) {
                    products.push(product);
                }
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
            products,
            custom_recipes,
            reforge_pool,
            privilege_upgrades,
        }
    }

    /// 查询已登记的装备定义所属种类。
    pub fn kind(&self, definition: u32) -> Option<EquipmentKind> {
        self.reforge_pool.kind(definition)
    }

    // 注入的升级关系优先。赛季表补齐未随局面加载的进阶装备。
    pub(super) fn privilege(&self, definition: u32) -> Option<u32> {
        self.privilege_upgrades
            .get(&definition)
            .copied()
            .or_else(|| crate::generated_run_catalog::s2_privilege(definition))
    }

    pub(super) fn converted(
        &self,
        definition: u32,
        rule: Option<&'static crate::route::session::Dissolution>,
    ) -> u32 {
        let Some(rule) = rule else { return definition };
        match self.kind(definition) {
            Some(EquipmentKind::Advanced) => rule.equipment[0],
            Some(EquipmentKind::Privilege) => rule.equipment[1],
            None if crate::generated_run_catalog::s2_privilege(definition).is_some() => {
                rule.equipment[0]
            }
            None if crate::generated_run_catalog::is_privilege(definition) => rule.equipment[1],
            _ => definition,
        }
    }

    fn materials(&self, product: u32) -> Option<[u32; 2]> {
        if let Some(recipes) = &self.custom_recipes
            && let Some(&(a, b, _)) = recipes.iter().find(|&&(_, _, id)| id == product)
        {
            return (self.kind(product) == Some(EquipmentKind::Advanced)
                && self.kind(a) == Some(EquipmentKind::Basic)
                && self.kind(b) == Some(EquipmentKind::Basic))
            .then_some([a, b]);
        }
        crate::generated_run_catalog::basic_materials(product)
    }
    pub(super) fn product(&self, a: u32, b: u32) -> Option<u32> {
        let recipes = self.custom_recipes.as_deref().unwrap_or(EQUIPMENT_RECIPES);
        recipes
            .binary_search_by_key(&(a.min(b), a.max(b)), |&(left, right, _)| (left, right))
            .ok()
            .map(|index| recipes[index].2)
    }
}

impl super::Items {
    pub(crate) fn endorsement_pool(&self) -> &[u32] {
        &self.catalog.products
    }

    pub(crate) fn basic_materials(&self, item: u32) -> Option<[u32; 2]> {
        self.catalog.materials(item)
    }

    // 进阶和对应特权版沿用同一配方，两个相同材料各计一次。
    pub(crate) fn material_count(&self, item: u32, material: u32) -> u16 {
        if item == material {
            return 1;
        }
        let base = match item {
            35040000..=35049999 | 47040000..=47049999 => item - 10000,
            _ => item,
        };
        let recipe = self.basic_materials(base).or_else(|| {
            self.catalog
                .custom_recipes
                .as_deref()
                .unwrap_or(EQUIPMENT_RECIPES)
                .iter()
                .find(|&&(_, _, id)| id == base)
                .map(|&(a, b, _)| [a, b])
        });
        recipe.map_or(0, |[a, b]| {
            u16::from(a == material) + u16::from(b == material)
        })
    }

    pub(crate) fn is_diamond(&self, item: u32) -> bool {
        matches!(item, 350601 | 350602)
            || self.catalog.kind(item) == Some(EquipmentKind::Diamond)
            || crate::generated_run_catalog::diamond_product(item)
            || self.catalog.custom_recipes.as_ref().is_some_and(|recipes| {
                recipes.iter().any(|&(a, b, p)| {
                    p == item
                        && [a, b]
                            .into_iter()
                            .any(|i| self.catalog.kind(i) == Some(EquipmentKind::Diamond))
                })
            })
    }
    /// 出售时按穿戴槽顺序拆装，保留第一件材料的实例编号。
    pub(crate) fn recycle_sale(&mut self, owner: crate::UnitId) {
        let returned = self.return_to_bag(owner);
        for index in returned.ordinary.rev() {
            if self.is_borrowed(self.equipment[index].instance_id) {
                continue;
            }
            if let Some([first, second]) =
                self.catalog.materials(self.equipment[index].definition_id)
            {
                self.equipment[index].definition_id = first;
                let instance_id = self.next_equipment_id();
                self.equipment.insert(
                    index + 1,
                    super::Equipment {
                        instance_id,
                        definition_id: second,
                        location: super::EquipmentLocation::Bag,
                    },
                );
            }
        }
    }
    pub(crate) fn complete_equipment(
        &mut self,
        ascended: bool,
        dissolution: Option<&'static crate::route::session::Dissolution>,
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
            self.equipment[i].definition_id = catalog.converted(product, dissolution);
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
            self.equipment[i].definition_id = catalog.converted(products[index], dissolution);
        }
        true
    }

    // 共享装备保留原穿戴者，只在该角色身上统计一次。
    pub(crate) fn worn_material_count(
        &self,
        unit: crate::UnitId,
        gear: &[super::Equipment],
        material: u32,
    ) -> u16 {
        gear.iter()
            .filter(|item| item.worn_by(unit))
            .map(|item| self.material_count(item.definition_id, material))
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Unit,
        items::{Consumable, CrystalQuality, CrystalReward, EquipmentLocation, ReforgeTarget},
    };
    use std::sync::Arc;

    #[test]
    fn shared_catalog_drives_all_three_actions_with_independent_run_state() {
        let catalog = Arc::new(EquipmentCatalog::new(
            [(1, 2, 3)],
            ReforgePool::new(vec![1, 2], vec![3, 4], vec![5], vec![], [8, 9]),
            [(4, 5)].into(),
        ));
        assert_eq!(catalog.product(350602, 350207), None);
        let mut run = crate::tests::state().with_equipment_catalog(Arc::clone(&catalog));
        let other = crate::tests::state().with_equipment_catalog(catalog);
        assert!(Arc::ptr_eq(&run.items.catalog, &other.items.catalog));
        let rewards = [Consumable::Furnace, Consumable::PrivilegeCard].map(CrystalReward::Item);
        let crystal = run.add_crystal(CrystalQuality::White, rewards);
        run.open_crystal(crystal).unwrap();
        let card = run.items.consumables()[0].id;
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
        let item = run.items.equipment()[0];
        assert_eq!(
            (item.instance_id, item.definition_id, item.location),
            (first, 5, EquipmentLocation::Bag)
        );
        assert!(other.items.equipment().is_empty());
    }
}
