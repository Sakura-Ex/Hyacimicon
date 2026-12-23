use super::*;
use run_core::{
    EquipmentKind, EquipmentLocation,
    environment::{
        Peppy,
        PeppyEmblem::{Transferred, Worn},
        PeppyReplay,
    },
};

const A: u32 = 355201102;
const B: u32 = 355101202;

fn records(entries: [Option<usize>; 3]) -> EnvironmentInputs {
    EnvironmentInputs {
        peppy: Some(PeppyReplay {
            emblems: [A, B, A],
            transfer_on_entry: entries,
        }),
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![355100102],
                vec![],
                vec![],
                vec![A, B, 355101220],
                [51, 52],
            ),
            Default::default(),
        )
        .into(),
        ..Default::default()
    }
}

#[test]
fn validate_all_slots_before_dealing_and_retry_the_same_selection() {
    use EnvironmentError::*;
    let mut selection = EnvironmentSelection::new(91, 2, [115, 116, 113]).unwrap();
    let before = *selection.options().unwrap();
    let mut reject = |option, input: &EnvironmentInputs, error| {
        assert_eq!(
            selection
                .choose(action(0, option), &opening(), input, |_| unreachable!())
                .unwrap_err(),
            error
        );
        assert_eq!(selection.revision(), 0);
        assert_eq!(selection.options(), Some(&before));
    };
    reject(0, &Default::default(), MissingPeppyReplay);
    let mut input = records([None, None, Some(20)]);
    reject(0, &input, InvalidPeppyTransfer(2));
    input.blue_ocean_result = Some(115);
    reject(2, &input, InvalidPeppyTransfer(2));
    for entry in [0, 21, usize::MAX] {
        reject(
            1,
            &records([None, Some(entry), None]),
            InvalidPeppyTransfer(1),
        );
    }
    for (definition, error) in [
        (355101220, InvalidPeppyEmblem(355101220)),
        (
            355100102,
            MissingEquipment {
                definition: 355100102,
                expected: EquipmentKind::StarEmblem,
            },
        ),
        (
            355100602,
            MissingEquipment {
                definition: 355100602,
                expected: EquipmentKind::StarEmblem,
            },
        ),
    ] {
        let mut bad = records([None; 3]);
        bad.peppy.as_mut().unwrap().emblems[2] = definition;
        reject(1, &bad, error);
    }
    input.blue_ocean_result = Some(116);
    let (run, _) = selection
        .choose(action(0, 2), &opening(), &input, |_| 0)
        .unwrap();
    assert_eq!(run.selected_environment(), Some(id(113)));
    assert_eq!(run.environment(), Some(id(116)));
    assert_eq!(run.peppy().unwrap().npc_id, 7);
}

#[test]
fn peppy_is_independent_of_the_player_lineup_and_stock() {
    let plain = start(120, &records([Some(0); 3]));
    assert!(plain.run().peppy().is_none());
    let mut input = records([None; 3]);
    input.blue_ocean_result = Some(115);
    for portal in [115, 113] {
        let mut game = start(portal, &input);
        let run = game.run();
        assert_eq!(
            run.peppy(),
            Some(Peppy {
                npc_id: 4,
                slots: [Worn(A), Worn(B), Worn(A)]
            })
        );
        assert_eq!(run.field(), plain.run().field());
        assert_eq!(run.bench(), plain.run().bench());
        assert_eq!(run.offers(), plain.run().offers());
        assert_eq!(run.units().count(), 4);
        for (_, unit) in run.units() {
            let remaining = |r: &RunState| r.card_pool().unwrap().remaining(unit.character);
            assert_eq!(remaining(run), remaining(plain.run()));
        }
        while game.route().entered_nodes() < 20 {
            advance(&mut game);
        }
        assert!(game.run().equipment().is_empty());
        assert_eq!(
            game.run().peppy().unwrap().slots,
            [Worn(A), Worn(B), Worn(A)]
        );
    }
}

#[test]
fn formal_entry_orders_equal_deadlines_and_hides_future_drops() {
    let mut input = records([Some(5), Some(5), Some(3)]);
    let mut game = start(116, &input);
    let shown = format!("{input:?}");
    input.peppy.as_mut().unwrap().transfer_on_entry = [None, Some(20), Some(3)];
    let mut other = start(116, &input);
    assert_eq!(shown, format!("{input:?}"));
    for _ in 0..=5 {
        assert_eq!(format!("{game:?}"), format!("{other:?}"));
        if game.route().stage() == RouteStage::SupplyChoice {
            break;
        }
        advance(&mut game);
        advance(&mut other);
        if game.route().stage() == RouteStage::InvestmentChoice {
            assert!(game.run().equipment().is_empty());
        }
    }
    assert_eq!(game.route().stage(), RouteStage::SupplyChoice);
    let third = Transferred {
        definition: A,
        instance_id: 1,
        entry: 3,
    };
    assert_eq!(game.run().peppy().unwrap().slots, [Worn(A), Worn(B), third]);
    advance(&mut game);
    advance(&mut other);
    assert_eq!(
        game.run().peppy().unwrap().slots,
        [
            Transferred {
                definition: A,
                instance_id: 2,
                entry: 5
            },
            Transferred {
                definition: B,
                instance_id: 3,
                entry: 5
            },
            third,
        ]
    );
    assert_eq!(
        other.run().peppy().unwrap().slots,
        [Worn(A), Worn(B), third]
    );
    while other.route().entered_nodes() < 20 {
        advance(&mut other);
    }
    assert_eq!(
        other.run().peppy().unwrap().slots,
        [
            Worn(A),
            Transferred {
                definition: B,
                instance_id: 2,
                entry: 20
            },
            third,
        ]
    );
}

#[test]
fn a_real_bag_item_tracks_the_wearing_copy_through_moves_sale_and_retry() {
    let mut game = start(116, &records([Some(1), None, Some(2)]));
    let run = game.preparation().unwrap();
    let original = run.field()[0].unwrap();
    let copy = run.buy_shop_offer(0).unwrap();
    let character = run.unit(original).character;
    assert_eq!(run.unit(copy).character, character);
    assert_ne!(copy, original);
    assert!(run.equip_from_bag(1, copy));
    assert!(!run.equip_from_bag(1, original));
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    run.set_shop_locked(true);
    game.reposition(Position::Bench(1), Position::Field(0))
        .unwrap();
    let stale = game.start_battle(|| 7).unwrap();
    game.restart_battle().unwrap();
    game.leave_battle().unwrap();
    assert_eq!(
        game.reposition(Position::Bench(1), Position::Field(0)),
        Err(run_core::PositionError::MovementLocked)
    );
    assert_eq!(game.run().field()[0], Some(copy));
    assert_eq!(
        game.run().equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: copy,
            slot: 0
        }
    );
    assert!(game.run().extra_traits(character).is_empty());
    let last = game.reenter_battle(|| 8).unwrap();
    assert_eq!(
        game.finish_battle(
            stale.id,
            NodeResult::Win,
            100.0,
            &mut vec![],
            |_| unreachable!()
        ),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(game.run().equipment().len(), 1);
    game.finish_battle(
        last.id,
        NodeResult::Win,
        100.0,
        &mut vec![],
        |_| unreachable!(),
    )
    .unwrap();
    let run = game.preparation().unwrap();
    let state = run.peppy().unwrap();
    assert_eq!(
        state.slots,
        [
            Transferred {
                definition: A,
                instance_id: 1,
                entry: 1
            },
            Worn(B),
            Transferred {
                definition: A,
                instance_id: 2,
                entry: 2
            },
        ]
    );
    run.sell_unit(original);
    assert_eq!(
        run.equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: copy,
            slot: 0
        }
    );
    run.sell_unit(copy);
    assert_eq!(run.equipment().len(), 2);
    for instance_id in [1, 2] {
        assert!(
            run.equipment()
                .iter()
                .any(|item| item.instance_id == instance_id
                    && item.definition_id == A
                    && item.location == EquipmentLocation::Bag)
        );
    }
    assert_eq!(run.peppy(), Some(state));
    while game.route().entered_nodes() < 20 {
        advance(&mut game);
    }
    assert_eq!(game.run().equipment().len(), 2);
    assert_eq!(game.run().peppy(), Some(state));
}

#[test]
fn peppy_counts_only_bound_emblems_when_explicitly_enabled() {
    let (op, mut input, [guard, style, faction]) = emblems::setup();
    input.peppy = Some(PeppyReplay {
        emblems: [A, emblems::STYLE, emblems::FACTION],
        transfer_on_entry: [None; 3],
    });
    input.blue_ocean_result = Some(115);
    let plain = emblems::choose(115, &op, &input);
    assert_eq!(plain.run().trait_status(guard).members, 0);
    input.count_peppy_emblems = true;
    let mut selection = EnvironmentSelection::new(91, 2, [113, 115, 116]).unwrap();
    let (untyped, _) = contract::setup(true);
    let before = *selection.options().unwrap();
    assert_eq!(
        selection
            .choose(action(0, 0), &untyped, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::InvalidEmblemBinding(A)
    );
    assert_eq!(selection.options(), Some(&before));
    let (run, route) = selection.choose(action(0, 0), &op, &input, |_| 0).unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    loop {
        assert_eq!(game.run().trait_status(guard).members, 1);
        assert_eq!(game.run().trait_status(style).active_threshold, 2);
        assert_eq!(game.run().trait_status(faction).members, 2);
        if game.route().stage() == RouteStage::Finished {
            break;
        }
        advance(&mut game);
    }
}

#[test]
fn transferred_slots_stop_counting_only_after_the_last_copy_leaves_peppy() {
    let (op, mut input, [guard, style, _]) = emblems::setup();
    input.count_peppy_emblems = true;
    input.peppy = Some(PeppyReplay {
        emblems: [A, A, emblems::STYLE],
        transfer_on_entry: [Some(2), Some(3), Some(2)],
    });
    let mut game = emblems::choose(116, &op, &input);
    assert_eq!(game.run().trait_status(guard).members, 1);
    assert_eq!(game.run().trait_status(style).members, 2);
    advance(&mut game);
    let run = game.preparation().unwrap();
    assert_eq!(run.trait_status(guard).members, 1);
    assert_eq!(run.trait_status(style).members, 1);
    let unit = run.field()[0].unwrap();
    for i in 0..2 {
        assert!(run.equip_from_bag(run.equipment()[i].instance_id, unit));
    }
    assert_eq!(run.trait_status(guard).active_threshold, 2);
    assert_eq!(run.trait_status(style).active_threshold, 2);
    let old = game.start_battle(|| 7).unwrap();
    let retry = game.restart_battle().unwrap();
    assert_eq!(
        game.finish_battle(
            old.id,
            NodeResult::Win,
            100.0,
            &mut vec![],
            |_| unreachable!()
        ),
        Err(FinishNodeError::StaleAttempt)
    );
    game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
    assert_eq!(game.run().trait_status(guard).members, 2);
    advance(&mut game);
    assert_eq!(game.run().equipment().len(), 3);
    assert_eq!(game.run().trait_status(guard).members, 1);
    assert_eq!(game.run().trait_status(style).members, 2);
}

#[test]
fn garden_uses_the_emblems_that_remain_after_the_entry_transfer() {
    let mut op = opening();
    let catalog = std::sync::Arc::get_mut(&mut op.catalog).unwrap();
    catalog
        .bind_s2_roles(&[140502, 141302, 120402, 110502, 121102, 120802])
        .unwrap();
    let garden = catalog
        .define_s2_trait(100202, run_core::TraitKind::Faction, [3, 5, 7, 10])
        .unwrap();
    for role in [140502, 141302] {
        catalog.set_innate_traits(catalog.s2_character(role).unwrap(), [garden]);
    }
    assert!(catalog.set_garden(garden, &[run_core::ChimeraKind::Ordinary; 3], &[]));
    let emblem = 355100202;
    let mut input = EnvironmentInputs {
        count_peppy_emblems: true,
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![], vec![], vec![], vec![emblem], [51, 52]),
            Default::default(),
        )
        .into(),
        ..Default::default()
    };
    for entry in [1, 2] {
        input.peppy = Some(PeppyReplay {
            emblems: [emblem; 3],
            transfer_on_entry: [Some(entry); 3],
        });
        let mut game = emblems::choose(116, &op, &input);
        let expected = u32::from(entry == 2);
        let state = game.run().garden().unwrap();
        assert_eq!((state.pending(), state.energy()), (expected, expected));
        advance(&mut game);
        let state = game.run().garden().unwrap();
        assert_eq!(game.run().trait_status(garden).members, 2);
        assert_eq!((state.pending(), state.energy()), (expected, expected));
    }
}
