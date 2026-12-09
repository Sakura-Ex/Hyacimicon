use super::*;

fn state() -> RunState {
    RunState::empty(Layout {
        offers: 3,
        field: 1,
        bench: 2,
        crystal_kinds: 2,
    })
}

#[test]
fn scalar_values_and_crystal_counts_are_independent() {
    let mut run = state();
    assert_eq!(&*run.items.crystals, &[0, 0]);
    run.coins = 12;
    run.health = Health {
        current: 75,
        maximum: 100,
    };
    run.shop.level = 4;
    run.shop.experience = 3;
    run.items.crystals[1] = 7;
    assert_eq!(
        (run.coins, run.health.current, run.health.maximum),
        (12, 75, 100)
    );
    assert_eq!((run.shop.level, run.shop.experience), (4, 3));
    assert_eq!(&*run.items.crystals, &[0, 7]);
}

#[test]
fn empty_offer_keeps_neighboring_positions() {
    let mut run = state();
    assert_eq!(&*run.shop.offers, &[None; 3]);
    let a = CharacterId(4);
    let b = CharacterId(8);
    run.shop
        .offers
        .copy_from_slice(&[Some(a), Some(a), Some(b)]);
    run.shop.offers[1] = None;
    assert_eq!(&*run.shop.offers, &[Some(a), None, Some(b)]);
}

#[test]
fn identical_characters_keep_their_own_positions_and_equipment() {
    let mut run = state();
    let unit = Unit {
        character: CharacterId(42),
        stars: 1,
    };
    let first = run.units.insert(unit);
    let second = run.units.insert(Unit { stars: 2, ..unit });
    run.board
        .bench
        .copy_from_slice(&[Some(first), Some(second)]);
    run.items.add_equipment(Equipment {
        instance_id: 7,
        definition_id: 13,
        location: EquipmentLocation::Equipped {
            unit: second,
            slot: 0,
        },
    });
    run.items.add_equipment(Equipment {
        instance_id: 8,
        definition_id: 13,
        location: EquipmentLocation::Bag,
    });

    run.board.field[0] = run.board.bench[1].take();
    assert_eq!(&*run.board.bench, &[Some(first), None]);
    assert_eq!(&*run.board.field, &[Some(second)]);
    assert_eq!(run.units[first], Some(unit));
    assert_eq!(run.units[second], Some(Unit { stars: 2, ..unit }));
    assert_eq!(
        run.items.equipment[0].location,
        EquipmentLocation::Equipped {
            unit: second,
            slot: 0
        }
    );
    assert_eq!(run.items.equipment[1].location, EquipmentLocation::Bag);
}

#[test]
fn departed_unit_leaves_a_hole_and_new_units_get_fresh_ids() {
    let mut units = Units::default();
    let unit = Unit {
        character: CharacterId(5),
        stars: 1,
    };
    let first = units.insert(unit);
    let second = units.insert(unit);
    units[first] = None;
    let third = units.insert(unit);
    assert_ne!(third, first);
    assert_eq!(units[second], Some(unit));
    assert_eq!(units.slots(), &[None, Some(unit), Some(unit)]);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "duplicate equipment instance ID: 7")]
fn duplicate_equipment_id_trips_debug_assertion() {
    let mut run = state();
    let item = Equipment {
        instance_id: 7,
        definition_id: 13,
        location: EquipmentLocation::Bag,
    };
    run.items.add_equipment(item);
    run.items.add_equipment(item);
}
