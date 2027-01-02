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
