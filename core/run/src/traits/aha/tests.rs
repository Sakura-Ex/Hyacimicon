use super::*;
use crate::{
    CharacterCatalog, CharacterSpec, Consumable, CrystalQuality, CrystalReward, EquipmentCatalog,
    EquipmentLocation, Layout, Position::*, ReforgePool, TraitKind, Unit,
};

fn setup(n: usize) -> (RunState, TraitId) {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 8],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let id = catalog.define_trait(TraitKind::Style, TIERS);
    for i in 0..8 {
        catalog.set_innate_traits(catalog.character_id(1, i), [id]);
    }
    let gear = EquipmentCatalog::new(
        [(1, 3, 10), (2, 3, 11)],
        ReforgePool::new(vec![1, 2, 3], vec![10, 11], vec![12], vec![], [13, 14]),
        Default::default(),
    );
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 9,
            offers: 0,
        },
        catalog.into(),
    )
    .with_equipment_catalog(gear.into());
    assert!(run.set_shop_progress(8, 0));
    for i in 0..n {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    let mut rolls = [0, 1, 0].into_iter();
    assert!(run.enable_aha(id, |bound| {
        assert_eq!(bound, 3);
        rolls.next().unwrap()
    }));
    assert_eq!(rolls.len(), 0);
    (run, id)
}

#[test]
fn slots_follow_tiers_without_rerolling_or_losing_gear() {
    let (mut run, id) = setup(8);
    assert!(!run.enable_aha(id, |_| unreachable!()));
    assert_eq!(run.aha_stars(), 4);
    assert_eq!(run.aha_slots()[3], None);
    let gear = run.add_aha_equipment(11).unwrap();
    assert!(run.equip_aha(gear));
    let slots = run.aha_slots().to_vec();
    assert_eq!(slots[3].unwrap().instance_id, gear);
    let extra = run.add_aha_equipment(10).unwrap();
    for (i, stars) in [(7, 3), (6, 3), (5, 2), (4, 1), (3, 1), (2, 0)] {
        run.swap_positions(Field(i), Bench(i)).unwrap();
        assert_eq!(run.aha_stars(), stars);
        assert_eq!(run.aha_slots(), &slots[..stars]);
        assert!(!run.equip_aha(extra));
    }
    for i in 2..8 {
        run.swap_positions(Bench(i), Field(i)).unwrap();
    }
    assert_eq!(run.aha_slots(), slots);
    assert_eq!(run.aha_bag()[0].instance_id, extra);
}

#[test]
fn full_slots_merge_left_to_right_without_touching_normal_gear() {
    let (mut run, _) = setup(6);
    let unit = run.field()[0].unwrap();
    let normal = run.add_equipment(1);
    assert!(run.equip_from_bag(normal, unit));
    let normal_material = run.add_equipment(3);
    let before = run.equipment().to_vec();
    let slots = run.aha_slots().to_vec();
    assert!(run.add_aha_equipment(12).is_none());
    assert!(run.add_aha_equipment(999).is_none());
    let material = run.add_aha_equipment(3).unwrap();
    assert!(run.equip_aha(material));
    assert!(!run.equip_aha(material));
    assert_eq!(run.aha_slots()[0].unwrap().definition_id, 10);
    assert_eq!(
        run.aha_slots()[0].unwrap().instance_id,
        slots[0].unwrap().instance_id
    );
    assert_eq!(run.aha_slots()[1..], slots[1..]);
    let next = run.add_aha_equipment(3).unwrap();
    assert!(run.equip_aha(next));
    assert_eq!(run.aha_slots()[1].unwrap().definition_id, 11);
    assert_eq!(run.equipment(), before);
    let aha = run.aha_slots().to_vec();
    assert!(run.equip_from_bag(normal_material, unit));
    assert_eq!(run.equipment()[0].definition_id, 10);
    assert_eq!(run.aha_slots(), aha);
    assert!(run.aha_bag().is_empty());
}

#[test]
fn special_wrench_is_single_use_and_only_returns_aha_pieces() {
    let (mut run, _) = setup(6);
    let unit = run.field()[0].unwrap();
    let normal = run.add_equipment(1);
    assert!(run.equip_from_bag(normal, unit));
    let drop = run.add_crystal(
        CrystalQuality::White,
        [
            Consumable::AhaRemovalWrench,
            Consumable::PrecisionWrench,
            Consumable::AhaRemovalWrench,
            Consumable::RemovalWrench,
        ]
        .map(CrystalReward::Item),
    );
    run.open_crystal(drop).unwrap();
    let wrench = run.consumables()[0].id;
    let precision = run.consumables()[1].id;
    let spare = run.consumables()[2].id;
    let original: Vec<_> = run.aha_slots().iter().flatten().copied().collect();
    assert!(!run.use_aha_removal_wrench(precision));
    assert!(!run.use_precision_wrench(wrench, unit));
    assert!(run.use_aha_removal_wrench(wrench));
    assert_eq!(run.aha_bag(), original);
    assert_eq!(run.aha_slots(), [None; 3]);
    assert_eq!(
        run.equipment()[0].location,
        EquipmentLocation::Equipped { unit, slot: 0 }
    );
    assert_eq!(run.removal_wrench_uses(), 1);
    assert!(!run.use_aha_removal_wrench(spare));
    assert!(run.equip_aha(original[1].instance_id));
    assert!(!run.use_aha_removal_wrench(wrench));
    assert!(run.use_removal_wrench(unit));
    assert_eq!(run.aha_slots()[0], Some(original[1]));
    assert_eq!(run.aha_bag(), [original[0], original[2]]);
    assert_eq!(run.consumables().len(), 2);
}

#[test]
fn wrench_skips_unseen_slots_and_inactive_aha_preserves_inventory() {
    let (mut run, _) = setup(6);
    let third = run.aha_slots()[2];
    for i in 2..6 {
        run.swap_positions(Field(i), Bench(i)).unwrap();
    }
    run.grant_consumable(Consumable::AhaRemovalWrench);
    let wrench = run.consumables()[0].id;
    assert!(!run.use_aha_removal_wrench(wrench));
    run.swap_positions(Bench(2), Field(2)).unwrap();
    assert!(run.use_aha_removal_wrench(wrench));
    assert_eq!(run.aha_bag().len(), 3);
    assert_eq!(run.aha_bag()[2], third.unwrap());
    let (mut low, _) = setup(3);
    low.grant_consumable(Consumable::AhaRemovalWrench);
    assert!(low.use_aha_removal_wrench(low.consumables()[0].id));
    assert_eq!(low.aha_bag().len(), 1);
    for i in 3..5 {
        let character = low.catalog().character_id(1, i);
        let unit = low.insert_unit(Unit {
            character,
            stars: 1,
        });
        low.set_position(Field(i), Some(unit)).unwrap();
    }
    assert_eq!(low.aha_slots()[0], None);
    assert_eq!(low.aha_slots()[1].unwrap().definition_id, 2);
}
