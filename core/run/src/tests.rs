use crate::*;

pub(super) fn state() -> RunState {
    RunState::empty(Layout {
        offers: 3,
        field: 1,
        bench: 2,
        crystal_kinds: 2,
    })
}

#[test]
fn scalar_values_and_crystals_are_independent() {
    let mut run = state();
    assert_eq!(run.crystals(), &[0, 0]);
    run.set_coins(12);
    run.set_health(Health {
        current: 75,
        maximum: 100,
    });
    run.set_shop_progress(4, 3);
    run.set_crystals(1, 7);
    assert_eq!(run.coins(), 12);
    assert_eq!(
        run.health(),
        Health {
            current: 75,
            maximum: 100
        }
    );
    assert_eq!((run.shop_level(), run.shop_experience()), (4, 3));
    assert_eq!(run.crystals(), &[0, 7]);
}

#[test]
fn swapping_positions_preserves_instances_and_equipment() {
    let mut run = state();
    let unit = Unit {
        character: CharacterId(42),
        stars: 1,
        max_stars: 3,
    };
    let first = run.insert_unit(unit);
    let second = run.insert_unit(Unit { stars: 2, ..unit });
    run.set_position(Position::Bench(0), Some(first));
    run.set_position(Position::Bench(1), Some(second));
    let location = EquipmentLocation::Equipped {
        unit: second,
        slot: 0,
    };
    let item = Equipment {
        instance_id: 7,
        definition_id: 13,
        location,
    };
    run.add_equipment(item);
    run.swap_positions(Position::Field(0), Position::Bench(1));
    assert_eq!(run.bench(), &[Some(first), None]);
    assert_eq!(run.field(), &[Some(second)]);
    run.swap_positions(Position::Field(0), Position::Bench(0));
    assert_eq!(run.bench(), &[Some(second), None]);
    assert_eq!(run.field(), &[Some(first)]);
    assert_eq!(run.unit(first), &unit);
    assert_eq!(run.unit(second), &Unit { stars: 2, ..unit });
    assert_eq!(run.equipment(), &[item]);
    run.set_equipment_location(0, EquipmentLocation::Bag);
    run.set_position(Position::Bench(0), None);
    assert_eq!(run.remove_unit(second), Unit { stars: 2, ..unit });
    assert_eq!(
        run.remove_equipment(0),
        Equipment {
            location: EquipmentLocation::Bag,
            ..item
        }
    );
}
