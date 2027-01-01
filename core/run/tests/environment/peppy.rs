use super::*;
use run_core::{
    environment::{
        Peppy,
        PeppyEmblem::{Transferred, Worn},
        PeppyReplay,
    },
    items::{EquipmentKind, EquipmentLocation},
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
    reject(0, &Default::default(), Missing(RequiredInput::PeppyReplay));
    let mut input = records([None, None, Some(20)]);
    reject(0, &input, Replay(ReplayError::PeppyTransfer(2)));
    input.blue_ocean_result = Some(115);
    reject(2, &input, Replay(ReplayError::PeppyTransfer(2)));
    for entry in [0, 21, usize::MAX] {
        reject(
            1,
            &records([None, Some(entry), None]),
            Replay(ReplayError::PeppyTransfer(1)),
        );
    }
    for (definition, error) in [
        (355101220, Replay(ReplayError::PeppyEmblem(355101220))),
        (
            355100102,
            Missing(RequiredInput::Equipment {
                definition: 355100102,
                expected: EquipmentKind::StarEmblem,
            }),
        ),
        (
            355100602,
            Missing(RequiredInput::Equipment {
                definition: 355100602,
                expected: EquipmentKind::StarEmblem,
            }),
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
    assert_eq!(run.environment().map(|env| env.selected), Some(id(113)));
    assert_eq!(run.environment().map(|env| env.id), Some(id(116)));
    assert_eq!(run.peppy().unwrap().npc_id, 7);
}

#[test]
fn peppy_extends_the_back_row_without_drawing_from_stock() {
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
        let last = plain.run().board().field().len();
        assert_eq!(&run.board().field()[..last], plain.run().board().field());
        assert_eq!(run.board().field().len(), last + 1);
        assert_eq!(run.population_limit(), plain.run().population_limit() + 1);
        let npc = run.board().npcs()[0];
        assert_eq!(
            run.board().field_occupant(last),
            Some(run_core::board::FieldOccupant::Npc(npc.id))
        );
        assert_eq!(npc.equipment, [Some(A), Some(B), Some(A)]);
        assert_eq!(run.board().bench(), plain.run().board().bench());
        assert_eq!(run.shop().offers(), plain.run().shop().offers());
        assert_eq!(run.units().count(), 4);
        for (_, unit) in run.units() {
            let remaining = |r: &RunState| r.card_pool().unwrap().remaining(unit.character);
            assert_eq!(remaining(run), remaining(plain.run()));
        }
        let role = run.board().field()[2];
        let front = Position::Field(2);
        let back = Position::Field(run_core::board::FRONT_SLOTS);
        let end = Position::Field(last);
        assert!(game.reposition(end, front).is_err());
        assert!(game.reposition(end, Position::Bench(1)).is_err());
        game.reposition(front, back).unwrap();
        game.reposition(back, end).unwrap();
        assert_eq!(
            game.run().board().npcs()[0].field,
            run_core::board::FRONT_SLOTS
        );
        assert_eq!(game.run().board().field()[last], role);
        assert_eq!(game.run().board().npcs()[0].equipment, npc.equipment);
        while game.route().entered_nodes() < 20 {
            advance(&mut game);
        }
        assert!(game.run().items().equipment().is_empty());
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
            assert_eq!(game.run().items().equipment().len(), 1);
            assert_eq!(game.run().items().equipment()[0].definition_id, A);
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
    let original = run.board().field()[0].unwrap();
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
        Err(run_core::board::PositionError::MovementLocked)
    );
    assert_eq!(game.run().board().field()[0], Some(copy));
    assert_eq!(
        game.run().items().equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: copy,
            slot: 0
        }
    );
    assert!(game.run().traits().extra_traits(character).is_empty());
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
    assert_eq!(game.run().items().equipment().len(), 1);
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
        run.items().equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: copy,
            slot: 0
        }
    );
    run.sell_unit(copy);
    assert_eq!(run.items().equipment().len(), 2);
    for instance_id in [1, 2] {
        assert!(
            run.items()
                .equipment()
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
    assert_eq!(game.run().items().equipment().len(), 2);
    assert_eq!(game.run().peppy(), Some(state));
}

/// 先换位再选择。副本只接收选择时还穿戴的星徽，原件的转移日程由环境持有。
#[test]
fn twin_copies_the_first_peppy_on_the_board_without_future_transfers() {
    use run_core::{environment::InvestmentQuality, route::InvestmentId};
    let options = |ids: [u32; 3]| ids.map(|id| InvestmentId::from_id(id).unwrap());
    let offers_twin = |game: &MatchSession| {
        game.run()
            .investment_candidates(2, InvestmentQuality::Prismatic)
            .any(|id| id.id() == 302501)
    };
    let mut start_config = opening();
    let catalog = std::sync::Arc::get_mut(&mut start_config.catalog).unwrap();
    let guard = catalog
        .define_s2_trait(201102, run_core::traits::TraitKind::Style, [1, 2])
        .unwrap();
    let hotel = catalog
        .define_s2_trait(101202, run_core::traits::TraitKind::Faction, [1])
        .unwrap();
    let mut selection = EnvironmentSelection::new(91, 2, [116, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(
            action(0, 0),
            &start_config,
            &records([Some(10), Some(3), Some(12)]),
            |_| 0,
        )
        .unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    assert_eq!(game.run().traits().status(guard).members, 1);
    assert_eq!(game.run().traits().status(hotel).members, 1);
    assert!(!offers_twin(&start(120, &Default::default())));
    assert!(offers_twin(&game));
    while game.route().stage() != RouteStage::InvestmentChoice {
        advance(&mut game);
    }
    game.take_investment(options([103501, 100101, 100201]), 0, |_| 0)
        .unwrap();
    assert_eq!(game.run().board().peppy_count(), 2);
    while game.route().current().id != "2-1" {
        advance(&mut game);
    }
    assert_eq!(game.run().traits().status(hotel).members, 0);
    let mut moved = game.clone();
    let [first, second] =
        std::array::from_fn(|i| Position::Field(game.run().board().npcs()[i].field));
    moved.reposition(first, second).unwrap();
    for (session, equipment) in [(&mut game, [None, None, Some(A)]), (&mut moved, [None; 3])] {
        advance(session);
        session
            .take_investment(options([302501, 100102, 100301]), 0, |_| 0)
            .unwrap();
        assert_eq!(session.run().board().peppy_count(), 3);
        assert_eq!(
            session.run().board().npcs()[0].equipment,
            [None, None, Some(A)]
        );
        assert_eq!(session.run().board().npcs()[2].equipment, equipment);
        assert!(!offers_twin(session));
        let copied = usize::from(equipment.contains(&Some(A)));
        assert_eq!(
            session.run().traits().status(guard).active_threshold,
            1 + copied
        );
        while session.route().entered_nodes() < 12 {
            advance(session);
        }
        assert_eq!(session.run().traits().status(guard).members, copied);
        assert_eq!(session.run().board().npcs()[2].equipment, equipment);
    }
}
