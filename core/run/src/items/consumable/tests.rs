use super::*;
use crate::{
    Unit,
    items::{CrystalQuality, CrystalReward, EquipmentLocation},
};

#[test]
fn privilege_card_upgrades_only_the_selected_instance_and_spends_only_the_selected_card() {
    let mut run = crate::tests::state().with_equipment_catalog(
        crate::items::EquipmentCatalog::new([], Default::default(), [(35030101, 35040101)].into())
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
    let first = run.items.consumables()[0].id;
    let wrench = run.items.consumables()[1].id;
    let second = run.items.consumables()[2].id;
    let bag = run.add_equipment(35030101);
    let unit = run.insert_unit(Unit {
        character: crate::tests::character(0),
        stars: 1,
    });
    let slot = |slot| EquipmentLocation::Equipped { unit, slot };
    crate::tests::place_equipment(&mut run, 35030101, slot(0));
    let selected = crate::tests::place_equipment(&mut run, 35030101, slot(1));
    run.add_equipment(77);
    let before = run.items.equipment().to_vec();
    assert!(!run.use_privilege_card(wrench, selected));
    assert!(run.use_privilege_card(second, selected));
    assert_eq!(
        run.items.equipment()[3],
        crate::items::Equipment {
            definition_id: 35040101,
            location: EquipmentLocation::Bag,
            ..before[2]
        }
    );
    assert_eq!(run.items.equipment()[2], before[3]);
    assert_eq!(run.items.equipment()[..2], before[..2]);
    assert!(!run.use_privilege_card(first, selected));
    assert!(!run.use_privilege_card(second, bag));
    let removed = run.add_equipment(35030101);
    run.remove_equipment(4);
    assert!(!run.use_privilege_card(first, removed));
    assert!(run.use_privilege_card(first, bag));
    assert_eq!(
        run.items.equipment()[0],
        crate::items::Equipment {
            definition_id: 35040101,
            ..before[0]
        }
    );
    assert_eq!(run.items.consumables().len(), 1);
    assert_eq!(run.items.consumables()[0].id, wrench);
}
