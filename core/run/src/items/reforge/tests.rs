use super::*;
use crate::{
    Unit,
    items::{Consumable, CrystalQuality, CrystalReward, EquipmentLocation},
};

#[test]
fn pools_select_every_other_definition_and_swap_diamonds() {
    let pool = ReforgePool::new(vec![1, 2, 3], vec![4, 5], vec![6, 7], vec![8, 9], [10, 11]);
    for (id, choices) in [(1, [2, 3]), (2, [1, 3]), (3, [1, 2])] {
        for (roll, expected) in choices.into_iter().enumerate() {
            assert_eq!(
                pool.replacement(id, &mut |n| {
                    assert_eq!(n, 2);
                    roll
                }),
                Some(expected)
            );
        }
    }
    for (a, b) in [(4, 5), (6, 7), (8, 9), (10, 11)] {
        assert_eq!(pool.replacement(a, &mut |_| unreachable!()), Some(b));
        assert_eq!(pool.replacement(b, &mut |_| unreachable!()), Some(a));
    }
}

#[test]
fn bag_and_character_targets_charge_once_and_only_reroll_eligible_gear() {
    let mut run = crate::tests::state().with_equipment_catalog(
        crate::items::EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![1, 2, 3], vec![], vec![], vec![], [10, 11]),
            Default::default(),
        )
        .into(),
    );
    let crystal = run.add_crystal(
        CrystalQuality::Blue,
        [Consumable::Furnace; 3].map(CrystalReward::Item),
    );
    run.open_crystal(crystal).unwrap();
    let unit = run.insert_unit(Unit {
        character: crate::tests::character(0),
        stars: 1,
    });
    let bag = run.add_equipment(10);
    let other = run.add_equipment(99);
    let worn = |slot| EquipmentLocation::Equipped { unit, slot };
    let last = crate::tests::place_equipment(&mut run, 1, worn(2));
    let middle = crate::tests::place_equipment(&mut run, 99, worn(1));
    let first = crate::tests::place_equipment(&mut run, 11, worn(0));
    assert!(!run.use_furnace(ReforgeTarget::BagEquipment(other), |_| unreachable!()));
    assert!(run.use_furnace(ReforgeTarget::BagEquipment(bag), |_| unreachable!()));
    assert_eq!(run.items.furnace_uses(), 2);
    assert!(run.use_furnace(ReforgeTarget::Character(unit), |n| {
        assert_eq!(n, 2);
        1
    }));
    assert_eq!(run.items.furnace_uses(), 1);
    assert!(
        run.items
            .equipment()
            .iter()
            .all(|e| e.location == EquipmentLocation::Bag)
    );
    assert_eq!(
        run.items
            .equipment()
            .iter()
            .map(|e| (e.instance_id, e.definition_id))
            .collect::<Vec<_>>(),
        [(bag, 11), (other, 99), (first, 10), (middle, 99), (last, 3)]
    );
    assert!(!run.use_furnace(ReforgeTarget::Character(unit), |_| unreachable!()));
    assert!(run.equip_from_bag(middle, unit));
    assert!(run.use_furnace(ReforgeTarget::Character(unit), |_| unreachable!()));
    assert_eq!(run.items.furnace_uses(), 0);
    assert_eq!(run.items.equipment().last().unwrap().definition_id, 99);
    assert!(!run.use_furnace(ReforgeTarget::BagEquipment(bag), |_| unreachable!()));
}
#[test]
fn losing_two_diamonds_waits_for_the_player_to_reposition_the_twin_dragons() {
    use crate::{
        Layout, Position, Unit,
        board::{BenchOccupant, FieldOccupant},
        items::{EquipmentCatalog, WEALTH_DIAMOND},
    };
    let mut catalog = crate::tests::catalog([2, 0, 0, 0, 2], 3);
    std::sync::Arc::get_mut(&mut catalog)
        .unwrap()
        .bind_s2_roles(&[121002, 140502, 121302, 141402])
        .unwrap();
    let pool = ReforgePool::new(vec![], vec![], vec![], vec![], [WEALTH_DIAMOND, 350702]);
    let mut run = RunState::empty(
        Layout {
            field: 5,
            bench: 1,
            offers: 0,
        },
        catalog,
    )
    .with_equipment_catalog(EquipmentCatalog::new([], pool, Default::default()).into());
    for _ in 0..2 {
        run.add_equipment(WEALTH_DIAMOND);
    }
    let [front, other, dragon] = [(1, 0), (1, 1), (5, 0)].map(|(cost, i)| {
        let character = run.catalog().character_id(cost, i);
        run.insert_unit(Unit {
            character,
            stars: 1,
        })
    });
    for (slot, id) in [(0, front), (1, other), (5, dragon)] {
        run.set_position(Position::Field(slot), Some(id)).unwrap();
    }
    assert!(run.twin_dragons().is_some());
    let peppy = run.add_npc(1, [None; 3]);
    let worn = run.add_equipment(42);
    assert!(run.equip_from_bag(worn, dragon));
    let before = run.board.field().to_vec();
    let pair = run.twin_dragons();
    run.reroll_bag(|_| 0);
    assert!(run.has_overflow_occupants());
    assert_eq!(run.twin_dragons(), pair);
    assert_eq!(run.board.field(), &before[..7]);
    assert_eq!(run.board.field_occupant(6), Some(FieldOccupant::Npc(peppy)));
    assert_eq!(run.field_overflow(), 2);
    assert_eq!(run.board.bench(), &[None]);
    assert!(run.board.overflow().is_empty());
    run.swap_positions(Position::Field(5), Position::Bench(0))
        .unwrap();
    assert!(run.has_overflow_occupants());
    assert_eq!(run.sell_unit(other), 1);
    assert!(!run.has_overflow_occupants());
    assert_eq!(run.twin_dragons(), None);
    assert_eq!((run.population_limit(), run.board.field().len()), (2, 6));
    assert_eq!(run.board.front()[0], Some(front));
    assert_eq!(run.board.field_occupant(5), Some(FieldOccupant::Npc(peppy)));
    assert_eq!(run.board.bench(), &[Some(BenchOccupant::Unit(dragon))]);
    assert!(run.board.overflow().is_empty());
    assert_eq!(run.battle_equipment(dragon)[0].instance_id, worn);
}
