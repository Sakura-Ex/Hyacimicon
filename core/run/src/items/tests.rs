use super::*;
use crate::tests::place_equipment;

#[test]
fn bag_combination_keeps_first_selection_and_moves_only_consumed_material() {
    for reverse in [false, true] {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new([(2, 3, 20)], Default::default(), Default::default()).into(),
        );
        let a = run.add_equipment(2);
        let middle = run.add_equipment(7);
        let b = run.add_equipment(3);
        let (first, second) = if reverse { (b, a) } else { (a, b) };
        assert!(run.combine_in_bag(first, second));
        let result: Vec<_> = run
            .items
            .equipment()
            .iter()
            .map(|item| (item.instance_id, item.definition_id))
            .collect();
        let expected = if reverse {
            [(middle, 7), (first, 20)]
        } else {
            [(first, 20), (middle, 7)]
        };
        assert_eq!(result, expected);
        assert!(
            run.items
                .equipment()
                .iter()
                .all(|item| item.location == EquipmentLocation::Bag)
        );
        assert!(!run.combine_in_bag(first, second));
    }
}

#[test]
fn bag_combination_requires_two_distinct_bag_instances_and_a_recipe() {
    let mut run = crate::tests::state().with_equipment_catalog(
        EquipmentCatalog::new([(2, 2, 20)], Default::default(), Default::default()).into(),
    );
    let unit = run.insert_unit(crate::Unit {
        character: crate::tests::character(0),
        stars: 1,
    });
    let worn = place_equipment(&mut run, 2, EquipmentLocation::Equipped { unit, slot: 0 });
    let a = run.add_equipment(2);
    let b = run.add_equipment(2);
    let other = run.add_equipment(3);
    let before = run.items.equipment().to_vec();
    for (first, second) in [(a, a), (a, other), (a, worn), (worn, a)] {
        assert!(!run.combine_in_bag(first, second));
        assert_eq!(run.items.equipment(), before);
    }
    assert!(run.combine_in_bag(a, b));
}

#[test]
fn rust_skips_ordinary_mods_and_worn_equipment() {
    let mut run = crate::simulation::s2_fixture();
    let ch = run.catalog().character_id(1, 0);
    let unit = crate::tests::place_unit(&mut run, crate::Position::Field(0), ch, 1);
    let item = run.add_equipment(350201);
    run.add_equipment(353201);
    run.add_equipment(353103);
    assert_eq!(run.items.ordinary_bag_count(10), 1);
    assert!(run.equip_from_bag(item, unit));
    assert_eq!(run.items.ordinary_bag_count(10), 0);
}

#[test]
fn individual_precision_wrenches_can_be_reused_immediately() {
    use crate::{
        Unit,
        items::{CrystalQuality, CrystalReward},
    };
    let mut run = crate::tests::state();
    let crystal = run.add_crystal(
        CrystalQuality::Blue,
        [
            Consumable::RemovalWrench,
            Consumable::Other(5),
            Consumable::PrecisionWrench,
            Consumable::PrecisionWrench,
        ]
        .map(CrystalReward::Item),
    );
    run.open_crystal(crystal).unwrap();
    let other = run.items.consumables()[0].id;
    let a = run.items.consumables()[1].id;
    let b = run.items.consumables()[2].id;
    assert_ne!(a, b);
    let unit = run.insert_unit(Unit {
        character: crate::tests::character(0),
        stars: 1,
    });
    let gear = [2, 0, 1]
        .map(|slot| place_equipment(&mut run, 10, EquipmentLocation::Equipped { unit, slot }));
    assert!(!run.use_precision_wrench(other, unit));
    assert!(run.use_removal_wrench(unit));
    let wrenches = run.items.consumables().to_vec();
    for wrench in [a, a, b, b] {
        for id in gear {
            assert!(run.equip_from_bag(id, unit));
        }
        assert!(run.use_precision_wrench(wrench, unit));
        assert!(
            run.items
                .equipment()
                .iter()
                .all(|item| item.location == EquipmentLocation::Bag)
        );
        assert_eq!(run.items.consumables(), wrenches);
    }
}

#[test]
fn crystal_wrench_returns_all_target_slots_in_order() {
    use crate::{
        Position, Unit,
        items::{CrystalQuality, CrystalReward},
    };
    let mut run = crate::tests::state();
    let [target, other] = [0, 1].map(|i| {
        run.insert_unit(Unit {
            character: crate::tests::character(i),
            stars: 1,
        })
    });
    run.set_position(Position::Field(0), Some(target)).unwrap();
    let worn = |unit, slot| EquipmentLocation::Equipped { unit, slot };
    let last = place_equipment(&mut run, 9, worn(target, 2));
    let untouched = place_equipment(&mut run, 9, worn(other, 0));
    let bag = run.add_equipment(10);
    let first = place_equipment(&mut run, 9, worn(target, 0));
    let middle = place_equipment(&mut run, 11, worn(target, 1));
    assert!(!run.use_removal_wrench(target));
    let crystal = run.add_crystal(
        CrystalQuality::Blue,
        [
            Consumable::Other(7),
            Consumable::RemovalWrench,
            Consumable::RemovalWrench,
        ]
        .map(CrystalReward::Item),
    );
    run.open_crystal(crystal).unwrap();
    assert_eq!(run.items.removal_wrench_uses(), 2);
    assert!(run.use_removal_wrench(target));
    assert!(!run.use_removal_wrench(target));
    assert_eq!(
        run.items
            .consumables()
            .iter()
            .map(|item| item.kind)
            .collect::<Vec<_>>(),
        [Consumable::Other(7)]
    );
    assert_eq!(run.board.field()[0], Some(target));
    assert_eq!(
        run.items
            .equipment()
            .iter()
            .map(|e| (e.instance_id, e.location))
            .collect::<Vec<_>>(),
        [
            (untouched, worn(other, 0)),
            (bag, EquipmentLocation::Bag),
            (first, EquipmentLocation::Bag),
            (middle, EquipmentLocation::Bag),
            (last, EquipmentLocation::Bag)
        ]
    );
    assert_eq!(run.items.removal_wrench_uses(), 1);
    assert!(run.use_removal_wrench(other));
    assert_eq!(run.items.removal_wrench_uses(), 0);
    assert!(run.equip_from_bag(first, target));
    assert!(!run.use_removal_wrench(target));
    let refill = run.add_crystal(
        CrystalQuality::Blue,
        [CrystalReward::Item(Consumable::RemovalWrench)],
    );
    run.open_crystal(refill).unwrap();
    assert_eq!(run.items.removal_wrench_uses(), 1);
    assert!(run.use_removal_wrench(target));
    assert_eq!(run.items.removal_wrench_uses(), 0);
}

#[test]
fn full_loadout_combines_with_first_matching_slot_in_slot_order() {
    let mut run = crate::tests::state().with_equipment_catalog(
        EquipmentCatalog::new(
            [(9, 2, 20), (9, 3, 20)],
            Default::default(),
            Default::default(),
        )
        .into(),
    );
    let unit = run.insert_unit(crate::Unit {
        character: crate::tests::character(0),
        stars: 1,
    });
    let equipped = |slot| EquipmentLocation::Equipped { unit, slot };
    let matching = run.add_equipment(9);
    place_equipment(&mut run, 3, equipped(2));
    place_equipment(&mut run, 1, equipped(0));
    place_equipment(&mut run, 2, equipped(1));
    let unmatched = run.add_equipment(77);
    let before = run.items.equipment().to_vec();
    assert!(!run.equip_from_bag(unmatched, unit));
    assert_eq!(run.items.equipment(), before);
    assert!(run.equip_from_bag(matching, unit));
    assert_eq!(
        run.items.equipment(),
        &[
            before[1],
            before[2],
            Equipment {
                definition_id: 20,
                ..before[3]
            },
            before[4]
        ]
    );
}

#[test]
fn first_empty_slot_is_used_only_after_checking_recipes() {
    let mut run = crate::tests::state().with_equipment_catalog(
        EquipmentCatalog::new(
            [(2, 1, 12), (8, 3, 99)],
            Default::default(),
            Default::default(),
        )
        .into(),
    );
    let unit = run.insert_unit(crate::Unit {
        character: crate::tests::character(0),
        stars: 1,
    });
    let other = run.insert_unit(crate::Unit {
        character: crate::tests::character(1),
        stars: 1,
    });
    place_equipment(
        &mut run,
        8,
        EquipmentLocation::Equipped {
            unit: other,
            slot: 0,
        },
    );
    place_equipment(&mut run, 1, EquipmentLocation::Equipped { unit, slot: 2 });
    let material = run.add_equipment(2);
    let third = run.add_equipment(3);
    assert!(run.equip_from_bag(material, unit));
    assert_eq!(run.items.equipment()[1].definition_id, 12);
    assert!(!run.equip_from_bag(material, unit));
    assert!(run.equip_from_bag(third, unit));
    assert_eq!(
        run.items.equipment()[2],
        Equipment {
            instance_id: third,
            definition_id: 3,
            location: EquipmentLocation::Equipped { unit, slot: 0 }
        }
    );
    assert!(!run.equip_from_bag(third, other));
}

#[test]
fn removed_equipment_ids_are_not_reissued() {
    let mut run = crate::tests::state();
    let first = run.add_equipment(13);
    let second = run.add_equipment(13);
    assert_ne!(first, second);
    assert_eq!(run.remove_equipment(1).instance_id, second);
    let third = run.add_equipment(13);
    assert!(third > second);
    assert_eq!(run.items.equipment()[0].instance_id, first);
}
