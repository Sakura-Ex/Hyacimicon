use super::*;

#[test]
fn ordinary_purchase_is_atomic() {
    let mut run = crate::tests::state();
    let held = Unit {
        character: fixture_character(2),
        stars: 1,
    };
    let first = run.insert_unit(held);
    run.set_position(Position::Bench(0), Some(first)).unwrap();
    let card = run.catalog().character_id(2, 0);
    run.set_offer(0, Some(held.character));
    run.set_offer(1, Some(card));
    run.set_coins(1);

    assert_eq!(
        run.buy_shop_offer(run.shop.offers().len()),
        Err(PurchaseError::EmptyOffer)
    );
    assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.economy.coins(), 1);
    assert_eq!(run.shop.offers(), &[Some(held.character), Some(card), None]);
    assert_eq!(
        run.board.bench(),
        &[Some(crate::board::BenchOccupant::Unit(first)), None]
    );
    assert_eq!(run.unit_slots(), &[Some(held)]);

    run.set_coins(2);
    let bought = run.buy_shop_offer(1).unwrap();
    assert_eq!(
        run.unit(bought),
        &Unit {
            character: card,
            stars: 1,
        }
    );
    assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::EmptyOffer));
    run.set_coins(1);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::BenchFull));
    assert_eq!(run.economy.coins(), 1);
    assert_eq!(run.shop.offers(), &[Some(held.character), None, None]);
    assert_eq!(
        run.board.bench(),
        &[
            Some(crate::board::BenchOccupant::Unit(first)),
            Some(crate::board::BenchOccupant::Unit(bought))
        ]
    );
    assert_eq!(
        run.unit_slots(),
        &[
            Some(held),
            Some(Unit {
                character: card,
                stars: 1,
            })
        ]
    );
}

#[test]
fn clearing_offer_keeps_neighboring_positions() {
    let mut run = crate::tests::state();
    assert_eq!(run.shop.offers(), &[None; 3]);
    for (index, id) in [4, 4, 8].into_iter().enumerate() {
        run.set_offer(index, Some(fixture_character(id)));
    }
    run.set_offer(1, None);
    assert_eq!(
        run.shop.offers(),
        &[Some(fixture_character(4)), None, Some(fixture_character(8))]
    );
}

#[test]
fn full_bench_can_buy_two_cards_in_one_click() {
    let mut run = crate::tests::state();
    let target = run.catalog().character_id(2, 0);
    let survivor = crate::tests::place_unit(&mut run, Position::Field(0), target, 1);
    for slot in 0..2 {
        crate::tests::place_unit(&mut run, Position::Bench(slot), fixture_character(4), 1);
    }
    for index in 0..3 {
        run.set_offer(index, Some(target));
    }
    run.set_coins(3);
    assert_eq!(run.buy_shop_offer(2), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.economy.coins(), 3);
    assert_eq!(run.shop.offers(), &[Some(target); 3]);
    assert_eq!(run.unit(survivor).stars, 1);
    run.set_coins(4);
    let promoted = run.buy_shop_offer(2).unwrap();
    assert_eq!(
        run.unit(promoted),
        &Unit {
            character: target,
            stars: 2,
        }
    );
    assert_eq!(run.board.field(), &[Some(promoted)]);
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop.offers()[2], None);
    assert_eq!(run.shop.offers().iter().flatten().count(), 1);
}

#[test]
fn full_bench_buys_one_and_merges_equipment_across_advanced_items() {
    use crate::items::EquipmentLocation;
    let mut run = crate::tests::state().with_equipment_catalog(
        crate::items::EquipmentCatalog::new([(1, 2, 12)], Default::default(), Default::default())
            .into(),
    );
    let character = run.catalog().character_id(3, 0);
    let copy = Unit {
        character,
        stars: 1,
    };
    let bench = run.insert_unit(copy);
    let field = run.insert_unit(copy);
    let filler = run.insert_unit(Unit {
        character,
        stars: 2,
    });
    run.set_position(Position::Field(0), Some(field)).unwrap();
    run.set_position(Position::Bench(0), Some(bench)).unwrap();
    run.set_position(Position::Bench(1), Some(filler)).unwrap();
    // 装备的插入顺序故意与位置顺序相反。
    let [bag_right, bag_left, _, field_right, field_middle, product] = [
        (60, bench, 2),
        (50, bench, 1),
        (2, bench, 0),
        (30, field, 2),
        (20, field, 1),
        (1, field, 0),
    ]
    .map(|(definition, unit, slot)| {
        crate::tests::place_equipment(
            &mut run,
            definition,
            EquipmentLocation::Equipped { unit, slot },
        )
    });
    run.set_offer(0, Some(character));
    run.set_offer(2, Some(character));
    run.set_coins(3);
    let keep = run.buy_shop_offer(2).unwrap();
    assert_eq!(keep, field);
    assert_eq!(run.unit(keep).stars, 2);
    assert_eq!(run.board.field(), &[Some(field)]);
    assert_eq!(
        run.board.bench(),
        &[None, Some(crate::board::BenchOccupant::Unit(filler))]
    );
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop.offers(), &[Some(character), None, None]);
    let gear = run.items.equipment();
    assert_eq!(gear.len(), 5);
    for (id, definition, location) in [
        (
            product,
            12,
            EquipmentLocation::Equipped {
                unit: field,
                slot: 0,
            },
        ),
        (
            field_middle,
            20,
            EquipmentLocation::Equipped {
                unit: field,
                slot: 1,
            },
        ),
        (
            field_right,
            30,
            EquipmentLocation::Equipped {
                unit: field,
                slot: 2,
            },
        ),
        (bag_left, 50, EquipmentLocation::Bag),
        (bag_right, 60, EquipmentLocation::Bag),
    ] {
        let item = gear.iter().find(|e| e.instance_id == id).unwrap();
        assert_eq!((item.definition_id, item.location), (definition, location));
    }
}

#[test]
fn bench_only_purchase_uses_leftmost_result_and_minimum_cards() {
    let character = fixture_character(3);
    let unit = Unit {
        character,
        stars: 1,
    };
    for full in [false, true] {
        let mut run = RunState::empty(
            crate::Layout {
                offers: 2,
                field: 0,
                bench: 3,
            },
            crate::tests::fixtures(),
        );
        let right = run.insert_unit(unit);
        let middle = run.insert_unit(unit);
        run.set_position(Position::Bench(2), Some(right)).unwrap();
        run.set_position(Position::Bench(1), Some(middle)).unwrap();
        if full {
            crate::tests::place_unit(&mut run, Position::Bench(0), fixture_character(9), 1);
        }
        run.set_offer(0, Some(character));
        run.set_offer(1, Some(character));
        run.set_coins(1);
        let keep = run.buy_shop_offer(1).unwrap();
        assert_eq!(
            run.board.bench()[usize::from(full)],
            Some(crate::board::BenchOccupant::Unit(keep))
        );
        assert_eq!(run.unit(keep).stars, 2);
        assert_eq!(
            run.units()
                .filter(|(_, u)| u.character == character)
                .count(),
            1
        );
        assert_eq!(run.shop.offers(), &[Some(character), None]);
    }
}

#[test]
fn overflow_equipment_from_first_merge_cannot_combine_in_second_merge() {
    use crate::{
        Layout,
        items::{EquipmentCatalog, EquipmentLocation},
    };
    let mut run = RunState::empty(
        Layout {
            offers: 3,
            field: 1,
            bench: 3,
        },
        crate::tests::fixtures(),
    )
    .with_equipment_catalog(
        EquipmentCatalog::new([(10, 20, 30)], Default::default(), Default::default()).into(),
    );
    let character = fixture_character(0);
    for (pos, stars, items) in [
        (Position::Field(0), 2, &[10][..]),
        (Position::Bench(0), 1, &[40, 50, 60]),
        (Position::Bench(1), 1, &[20]),
        (Position::Bench(2), 2, &[]),
    ] {
        let unit = crate::tests::place_unit(&mut run, pos, character, stars);
        for (slot, &definition) in items.iter().enumerate() {
            crate::tests::place_equipment(
                &mut run,
                definition,
                EquipmentLocation::Equipped { unit, slot },
            );
        }
    }
    run.set_offer(0, Some(character));
    run.set_coins(1);
    let keep = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(keep).stars, 3);
    let mut equipped = [0; 3];
    let mut bag = vec![];
    for item in run.items.equipment() {
        match item.location {
            EquipmentLocation::Equipped { unit, slot } => {
                assert_eq!(unit, keep);
                equipped[slot] = item.definition_id;
            }
            EquipmentLocation::Implant { .. } => unreachable!(),
            EquipmentLocation::Bag => bag.push(item.definition_id),
        }
    }
    assert_eq!(equipped, [10, 40, 50]);
    bag.sort_unstable();
    assert_eq!(bag, [20, 60]);
}

#[test]
fn purchase_chains_to_three_stars_with_equipment_in_position_order() {
    use crate::{
        Layout,
        items::{Equipment, EquipmentLocation},
    };
    // 有空格买一张、满席买一张、满席补买两张均走同一段二星升三星逻辑。
    for (bench_size, singles, cost) in [(3, 2, 1), (2, 2, 1), (1, 1, 2)] {
        let run = RunState::empty(
            Layout {
                offers: 3,
                field: 2,
                bench: bench_size + 1,
            },
            crate::tests::fixtures(),
        );
        let mut run = run.with_equipment_catalog(
            crate::items::EquipmentCatalog::new(
                [(10, 20, 30)],
                Default::default(),
                Default::default(),
            )
            .into(),
        );
        let character = fixture_character(5);
        let double = Unit {
            character,
            stars: 2,
        };
        let front = run.insert_unit(double);
        let back = run.insert_unit(double);
        run.set_position(Position::Field(0), Some(front)).unwrap();
        run.set_position(Position::Bench(bench_size), Some(back))
            .unwrap();
        for (unit, definition) in [(front, 10), (back, 90)] {
            crate::tests::place_equipment(
                &mut run,
                definition,
                EquipmentLocation::Equipped { unit, slot: 0 },
            );
        }
        for slot in 0..singles {
            let id = crate::tests::place_unit(&mut run, Position::Bench(slot), character, 1);
            if slot == singles - 1 {
                crate::tests::place_equipment(
                    &mut run,
                    20,
                    EquipmentLocation::Equipped { unit: id, slot: 0 },
                );
            }
        }
        for index in 0..3 {
            run.set_offer(index, Some(character));
        }
        run.set_coins(5);
        let result = run.buy_shop_offer(2).unwrap();
        assert_eq!(result, front);
        assert_eq!(run.unit(result).stars, 3);
        assert_eq!(run.units().count(), 1);
        assert_eq!(run.board.field(), &[Some(front), None]);
        assert!(run.board.bench().iter().all(Option::is_none));
        assert_eq!(run.economy.coins(), 5 - cost);
        assert_eq!(
            run.shop.offers().iter().flatten().count(),
            3 - cost as usize
        );
        assert_eq!(
            run.items.equipment(),
            &[
                Equipment {
                    instance_id: 1,
                    definition_id: 30,
                    location: EquipmentLocation::Equipped {
                        unit: front,
                        slot: 0
                    }
                },
                Equipment {
                    instance_id: 2,
                    definition_id: 90,
                    location: EquipmentLocation::Equipped {
                        unit: front,
                        slot: 1
                    }
                },
            ]
        );
    }
}

#[test]
fn character_data_controls_the_last_promotion() {
    for cap in [3, 4] {
        let defs = crate::tests::catalog([1, 0, 0, 0, 0], cap);
        let character = defs.character_id(1, 0);
        let mut run = RunState::empty(
            crate::Layout {
                offers: 1,
                field: 1,
                bench: 6,
            },
            defs,
        );
        for (slot, stars) in [3, 3, 2, 2, 1, 1].into_iter().enumerate() {
            let id = run.insert_unit(Unit { character, stars });
            let pos = if slot == 0 {
                Position::Field(0)
            } else {
                Position::Bench(slot - 1)
            };
            run.set_position(pos, Some(id)).unwrap();
        }
        run.set_offer(0, Some(character));
        run.set_coins(1);
        let id = run.buy_shop_offer(0).unwrap();
        assert_eq!(
            (
                run.unit(id).stars,
                run.catalog().get(run.unit(id).character).max_stars
            ),
            (cap, cap)
        );
        assert_eq!(run.units().count(), if cap == 4 { 1 } else { 3 });
    }
}
