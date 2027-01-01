use run_core::{
    Layout, Position, RunState,
    board::{BenchOccupant, CharacterCatalog, CharacterSpec},
    environment::{
        AffixError, EnvironmentAction, EnvironmentError, EnvironmentId, EnvironmentInputs,
        EnvironmentSelection, ReplayError, RequiredInput, SelectionError, UnusedRefreshes,
    },
    items::{CrystalQuality, EquipmentBoxKind, EquipmentCatalog, ReforgePool},
    route::{
        FinishNodeError, NodeResult, OpeningBonuses, OpeningError, RouteStage, StandardOpening,
        SupplyOption, session::MatchSession,
    },
    shop::PurchaseError,
};

fn opening() -> StandardOpening {
    let catalog =
        CharacterCatalog::new([3, 2, 1, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    StandardOpening {
        layout: Layout {
            offers: 5,
            field: 13,
            bench: 9,
        },
        starting_hp: 80,
        lineup: [
            (catalog.character_id(1, 0), Position::Field(0)),
            (catalog.character_id(1, 1), Position::Field(1)),
            (catalog.character_id(2, 0), Position::Field(2)),
            (catalog.character_id(2, 1), Position::Bench(0)),
        ],
        catalog: catalog.into(),
        bonuses: OpeningBonuses::default(),
    }
}

fn action(revision: u8, option_id: u8) -> EnvironmentAction {
    EnvironmentAction {
        selection_id: 91,
        revision,
        option_id,
    }
}

fn id(portal_id: u32) -> EnvironmentId {
    EnvironmentId {
        season: 2,
        portal_id,
    }
}

fn inputs(policy: UnusedRefreshes) -> EnvironmentInputs {
    EnvironmentInputs {
        unused_refreshes: Some(policy),
        ..Default::default()
    }
}

fn start(portal: u32, input: &EnvironmentInputs) -> MatchSession {
    let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(action(0, 0), &opening(), input, |_| 0)
        .unwrap();
    MatchSession::new(run, route).unwrap()
}

#[test]
fn full_refresh_replaces_all_options_once_when_unlocked() {
    use EnvironmentError::*;
    let mut locked = EnvironmentSelection::new(91, 2, [101, 102, 150]).unwrap();
    assert!(
        locked
            .options()
            .unwrap()
            .iter()
            .all(|o| !o.refresh_available)
    );
    assert_eq!(
        locked.refresh(action(0, 1), [102, 101, 150]),
        Err(Selection(SelectionError::RefreshSpent))
    );
    let mut selection =
        EnvironmentSelection::with_full_refresh(91, 2, [103, 104, 105], true).unwrap();
    let first = *selection.options().unwrap();
    let foreign = EnvironmentAction {
        selection_id: 92,
        ..action(0, 0)
    };
    assert_eq!(
        selection.refresh(foreign, [150; 3]),
        Err(Selection(SelectionError::WrongSelection))
    );
    assert_eq!(
        selection.refresh(action(0, 0), [102, 101, 9999]),
        Err(Selection(SelectionError::OutsideSeason(id(9999))))
    );
    assert_eq!(selection.options(), Some(&first));
    assert_eq!(selection.revision(), 0);
    for duplicate in [103, 104, 105, 101] {
        assert_eq!(
            selection.refresh(action(0, 1), [101, 102, duplicate]),
            Err(Selection(SelectionError::DuplicateEnvironment(id(
                duplicate
            ))))
        );
        assert_eq!(selection.options(), Some(&first));
        assert_eq!(selection.revision(), 0);
    }
    selection.refresh(action(0, 1), [102, 101, 150]).unwrap();
    let after = *selection.options().unwrap();
    assert_eq!(after.map(|o| o.environment), [102, 101, 150].map(id));
    for (i, o) in after.iter().enumerate() {
        assert!(first[i].refresh_available);
        assert_eq!(o.option_id, i as u8 + 3);
        assert!(!o.refresh_available);
        assert_eq!(
            selection.refresh(action(1, o.option_id), [101; 3]),
            Err(Selection(SelectionError::RefreshSpent))
        );
    }
    assert_eq!(selection.options(), Some(&after));
    let input = inputs(UnusedRefreshes::Expire);
    let mut try_choose = |act| {
        selection
            .choose(act, &opening(), &input, |_| unreachable!())
            .unwrap_err()
    };
    assert_eq!(
        try_choose(action(0, 2)),
        Selection(SelectionError::StaleRevision)
    );
    assert_eq!(
        try_choose(action(1, 2)),
        Selection(SelectionError::UnknownOption)
    );
    assert_eq!(
        try_choose(foreign),
        Selection(SelectionError::WrongSelection)
    );
    let (run, route) = selection
        .choose(action(1, 5), &opening(), &input, |_| 0)
        .unwrap();
    assert_eq!(run.environment().map(|env| env.id), Some(id(150)));
    assert_eq!((route.current().id, route.entered_nodes()), ("1-1", 1));
    assert!(selection.options().is_none());
    assert_eq!(selection.revision(), 2);
    assert_eq!(
        selection
            .choose(action(1, 5), &opening(), &input, |_| unreachable!())
            .unwrap_err(),
        Selection(SelectionError::AlreadyConfirmed)
    );
    assert_eq!(
        selection.refresh(action(2, 0), [101; 3]),
        Err(Selection(SelectionError::AlreadyConfirmed))
    );
}

#[test]
fn unsupported_or_invalid_inputs_keep_the_same_choice_and_do_not_draw() {
    use EnvironmentError::*;
    let wrong = EnvironmentId {
        season: 1,
        portal_id: 150,
    };
    assert_eq!(
        EnvironmentSelection::new(91, 1, [150, 101, 102]).unwrap_err(),
        Selection(SelectionError::OutsideSeason(wrong))
    );
    let mut selection = EnvironmentSelection::new(91, 2, [150, 1015, 2208]).unwrap();
    let before = *selection.options().unwrap();
    let input = inputs(UnusedRefreshes::Carry);
    for (slot, expected) in [
        (1, Unsupported(id(1015))),
        (2, Missing(RequiredInput::ConceptBalance)),
    ] {
        assert_eq!(
            selection
                .choose(action(0, slot), &opening(), &input, |_| unreachable!())
                .unwrap_err(),
            expected
        );
    }
    assert_eq!(
        selection
            .choose(
                action(0, 0),
                &opening(),
                &Default::default(),
                |_| unreachable!()
            )
            .unwrap_err(),
        Missing(RequiredInput::RefreshPolicy)
    );
    let mut bad = opening();
    bad.lineup[3].1 = Position::Field(0);
    assert_eq!(
        selection
            .choose(action(0, 0), &bad, &input, |_| unreachable!())
            .unwrap_err(),
        Opening(OpeningError::DuplicatePosition(Position::Field(0)))
    );
    assert_eq!(selection.options(), Some(&before));
    assert_eq!(selection.revision(), 0);
    assert!(
        selection
            .choose(action(0, 0), &opening(), &input, |_| 0)
            .is_ok()
    );
}

#[test]
fn opening_and_paid_refresh_keep_the_standard_shop_stream_and_stock() {
    let start = opening();
    fn deal(draws: &mut Vec<usize>) -> impl FnMut(usize) -> usize + '_ {
        let mut seed = 42_u32;
        move |n| {
            draws.push(n);
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as usize % n
        }
    }
    let mut plain_draws = vec![];
    let (plain, plain_route) = RunState::start_standard(
        start.layout,
        start.catalog.clone(),
        80,
        start.lineup,
        deal(&mut plain_draws),
    );
    let mut draws = vec![];
    let mut selection = EnvironmentSelection::new(91, 2, [101, 102, 150]).unwrap();
    let (mut run, route) = selection
        .choose(
            action(0, 2),
            &start,
            &inputs(UnusedRefreshes::Carry),
            deal(&mut draws),
        )
        .unwrap();
    assert_eq!(plain.environment().map(|env| env.id), None);
    assert_eq!(plain.free_shop_refreshes(), 0);
    assert_eq!(plain_route.current(), route.current());
    assert_eq!(plain_route.entered_nodes(), route.entered_nodes());
    assert_eq!(plain_route.stage(), route.stage());
    assert_eq!(draws, [100, 88, 100, 87, 100, 86, 100, 85, 100, 84]);
    assert_eq!(draws, plain_draws);
    assert_eq!(plain.shop().offers(), run.shop().offers());
    assert_eq!(plain.board().field(), run.board().field());
    assert_eq!(plain.board().bench(), run.board().bench());
    let stock = |run: &RunState| {
        (0..3)
            .map(|n| {
                run.card_pool()
                    .unwrap()
                    .remaining(start.catalog.character_id(1, n))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(stock(&plain), stock(&run));
    let other = run.clone();
    for (coins, free) in [(3, 1), (3, 0), (1, 0)] {
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(
            (run.economy().coins(), run.free_shop_refreshes()),
            (coins, free)
        );
    }
    assert_eq!(
        (other.economy().coins(), other.free_shop_refreshes()),
        (3, 2)
    );
    let before = (stock(&run), run.shop().offers().to_vec());
    run.set_shop_locked(true);
    assert_eq!(
        run.buy_shop_refresh(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!((stock(&run), run.shop().offers().to_vec()), before);
    assert!(run.shop().locked());
    let game = MatchSession::new(run, route).unwrap();
    assert_eq!(
        (
            game.run().economy().coins(),
            game.run().free_shop_refreshes()
        ),
        (1, 0)
    );
}

fn advance(game: &mut MatchSession) {
    match game.route().stage() {
        RouteStage::InvestmentChoice => {
            game.complete_investment(|_| 0).unwrap();
        }
        RouteStage::SupplyChoice => {
            let character = game.run().catalog().character_id(1, 2);
            game.take_supply(
                &[SupplyOption {
                    character,
                    equipment: &[],
                }],
                0,
                |_| 0,
            )
            .unwrap();
        }
        RouteStage::NodeEntered => {
            let battle = game.start_battle(|| 42).unwrap();
            game.finish_battle(battle.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
                .unwrap();
        }
        stage => panic!("unexpected stage {stage:?}"),
    }
}

#[test]
fn plane_grants_follow_formal_entry_and_never_spend_on_automatic_deals() {
    let mut game = start(150, &inputs(UnusedRefreshes::Expire));
    let mut counts = vec![];
    while game.route().stage() != RouteStage::Finished {
        if game.route().stage() == RouteStage::NodeEntered {
            let node = game.route().current().id;
            let run = game.preparation().unwrap();
            let n = run.free_shop_refreshes();
            if n > 0 {
                counts.push((node, n));
            }
            let before = run.economy().coins();
            for _ in 0..n {
                run.buy_shop_refresh(|_| 0).unwrap();
            }
            assert_eq!(run.economy().coins(), before);
        }
        advance(&mut game);
    }
    assert_eq!(counts, [("1-1", 2), ("2-1", 3), ("3-1", 4)]);
    assert_eq!(game.route().entered_nodes(), 20);
}

#[test]
fn lock_retry_pause_and_stale_results_preserve_remaining_credits() {
    for (policy, second, third) in [
        (UnusedRefreshes::Carry, 4, 8),
        (UnusedRefreshes::Expire, 3, 4),
    ] {
        let mut game = start(150, &inputs(policy));
        let run = game.preparation().unwrap();
        run.set_coins(0);
        run.buy_shop_refresh_at(0, |_| 0).unwrap();
        assert_eq!(run.free_shop_refreshes(), 2);
        run.buy_shop_refresh(|_| 0).unwrap();
        run.set_shop_locked(true);
        let old = game.start_battle(|| 42).unwrap();
        game.restart_battle().unwrap();
        game.leave_battle().unwrap();
        let last = game.reenter_battle(|| 45).unwrap();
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
        assert!(game.run().shop().locked());
        assert_eq!(game.run().free_shop_refreshes(), 1);
        game.finish_battle(
            last.id,
            NodeResult::Win,
            100.0,
            &mut vec![],
            |_| unreachable!(),
        )
        .unwrap();
        assert!(!game.run().shop().locked());
        assert_eq!(game.run().free_shop_refreshes(), 1);
        for (node, n) in [("2-1", second), ("3-1", third)] {
            while game.route().current().id != node {
                advance(&mut game);
            }
            assert_eq!(game.run().free_shop_refreshes(), n);
        }
    }
}

fn box_inputs() -> EnvironmentInputs {
    EnvironmentInputs {
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![11, 12, 13, 14],
                vec![],
                vec![21, 22, 23, 24],
                vec![],
                [51, 52],
            ),
            Default::default(),
        )
        .into(),
        ..inputs(UnusedRefreshes::Carry)
    }
}

fn boxes(run: &RunState) -> Vec<EquipmentBoxKind> {
    run.board()
        .bench()
        .iter()
        .chain(run.board().overflow())
        .filter_map(|slot| match slot {
            Some(BenchOccupant::Box(b)) => Some(b.kind),
            _ => None,
        })
        .collect()
}

#[test]
fn different_environments_share_the_same_deal_but_grant_only_their_own_rewards() {
    use EquipmentBoxKind::*;
    let mut start = opening();
    start.bonuses = OpeningBonuses {
        coin_blessing_unlocked: true,
        cleared_first_plane_last_run: true,
    };
    let play = |slot| {
        let mut seed = 42_u32;
        let mut draws = Vec::new();
        let mut selection = EnvironmentSelection::new(91, 2, [150, 101, 102]).unwrap();
        let (run, route) = selection
            .choose(action(0, slot), &start, &box_inputs(), |n| {
                draws.push(n);
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as usize % n
            })
            .unwrap();
        (MatchSession::new(run, route).unwrap(), draws)
    };
    let (free, reference) = play(0);
    let (mut basic, draws) = play(1);
    let (mut privilege, later_draws) = play(2);
    assert_eq!(reference, draws);
    assert_eq!(reference, later_draws);
    assert_eq!(free.run().free_shop_refreshes(), 2);
    assert!(boxes(free.run()).is_empty());
    for game in [&basic, &privilege] {
        assert_eq!(game.run().free_shop_refreshes(), 0);
        assert_eq!(game.run().shop().offers(), free.run().shop().offers());
        assert_eq!(game.run().crystals().pending().len(), 1);
        assert!(game.run().items().equipment().is_empty());
    }
    assert_eq!(boxes(basic.run()), [Basic, Basic]);
    assert!(boxes(privilege.run()).is_empty());
    let run = basic.preparation().unwrap();
    let pos = Position::Bench(1);
    assert_eq!(run.open_equipment_box(pos, 0), None);
    assert_eq!(run.view_equipment_box(pos, |_| 0), Some([11, 12, 13, 14]));
    assert_eq!(
        run.view_equipment_box(pos, |_| unreachable!()),
        Some([11, 12, 13, 14])
    );
    assert!(run.open_equipment_box(pos, 2).is_some());
    assert!(run.open_equipment_box(pos, 2).is_none());
    assert_eq!(run.items().equipment()[0].definition_id, 13);
    assert_eq!(boxes(run), [Basic]);

    for (node, crystals) in [("2-1", 2), ("3-1", 3)] {
        while privilege.route().current().id != node {
            assert!(boxes(privilege.run()).is_empty());
            advance(&mut privilege);
            advance(&mut basic);
        }
        assert_eq!(boxes(basic.run()), [Basic]);
        let run = privilege.preparation().unwrap();
        assert_eq!(
            run.crystals()
                .pending()
                .map(|(_, quality)| quality)
                .collect::<Vec<_>>(),
            vec![CrystalQuality::White; crystals]
        );
        if node == "2-1" {
            assert_eq!(boxes(run), [Privilege]);
            let pos = Position::Bench(2);
            assert_eq!(run.view_equipment_box(pos, |_| 0), Some([21, 22, 23, 24]));
            assert!(run.open_equipment_box(pos, 1).is_some());
            assert_eq!(run.items().equipment()[0].definition_id, 22);
        }
        assert!(boxes(run).is_empty());
    }
}

#[test]
fn box_pool_is_checked_before_dealing_and_full_bench_uses_overflow() {
    let mut selection = EnvironmentSelection::new(91, 2, [101, 102, 150]).unwrap();
    for (slot, kind) in [
        (0, EquipmentBoxKind::Basic),
        (1, EquipmentBoxKind::Privilege),
    ] {
        assert_eq!(
            selection
                .choose(
                    action(0, slot),
                    &opening(),
                    &Default::default(),
                    |_| unreachable!()
                )
                .unwrap_err(),
            EnvironmentError::Missing(RequiredInput::BoxOffers(kind))
        );
    }
    let mut start = opening();
    start.layout.bench = 1;
    let (run, route) = selection
        .choose(action(0, 0), &start, &box_inputs(), |_| 0)
        .unwrap();
    assert_eq!(run.board().overflow().len(), 2);
    let mut game = MatchSession::new(run, route).unwrap();
    assert_eq!(
        game.start_battle(|| unreachable!()),
        Err(run_core::route::StartBattleError::OverflowOccupied)
    );
    for i in 0..2 {
        let run = game.preparation().unwrap();
        let pos = Position::Overflow(i);
        assert!(run.view_equipment_box(pos, |_| 0).is_some());
        assert!(run.open_equipment_box(pos, 0).is_some());
    }
    assert!(!game.run().has_overflow_occupants());
    assert!(game.start_battle(|| 1).is_ok());
}

#[test]
fn regression_standard_costs_are_checked_before_confirming_and_can_be_retried() {
    let mut selection = EnvironmentSelection::new(91, 2, [150, 101, 102]).unwrap();
    let mut start = opening();
    start.lineup[3].0 = start.catalog.character_id(3, 0);
    let mut calls = 0;
    let result = selection.choose(action(0, 0), &start, &box_inputs(), |_| {
        calls += 1;
        0
    });
    assert_eq!(calls, 0);
    assert_eq!(
        result.unwrap_err(),
        EnvironmentError::Opening(OpeningError::InvalidCosts([1, 1, 2, 3]))
    );
    assert_eq!(selection.revision(), 0);
    start.lineup[2].0 = start.catalog.character_id(1, 2);
    start.lineup.swap(0, 3);
    assert!(
        selection
            .choose(action(0, 0), &start, &box_inputs(), |_| 0)
            .is_ok()
    );
}

#[test]
fn regression_replaying_an_old_route_cannot_repeat_a_plane_entry() {
    for portal in [150, 102] {
        let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 103]).unwrap();
        let mut start = opening();
        start.bonuses = OpeningBonuses {
            coin_blessing_unlocked: true,
            cleared_first_plane_last_run: true,
        };
        let (mut run, mut route) = selection
            .choose(action(0, 0), &start, &box_inputs(), |_| 0)
            .unwrap();
        while route.current().id != "1-9" {
            match route.stage() {
                RouteStage::InvestmentChoice => {
                    route.complete_investment(&mut run, |_| 0).unwrap();
                }
                RouteStage::SupplyChoice => {
                    route.complete_supply(&mut run, |_| 0).unwrap();
                }
                RouteStage::NodeEntered => {
                    if route.current().kind != run_core::route::NodeKind::Reward {
                        route.start_battle(&run).unwrap();
                    }
                    route.complete_node(&mut run, |_| 0).unwrap();
                }
                other => panic!("unexpected stage {other:?}"),
            }
        }
        route.start_battle(&run).unwrap();
        let mut stale = route.clone();
        route.complete_node(&mut run, |_| 0).unwrap();
        assert_eq!(route.current().id, "2-1");
        let before = (
            run.free_shop_refreshes(),
            boxes(&run),
            run.crystals().pending().len(),
        );
        let mut calls = 0;
        let error = stale
            .complete_node(&mut run, |_| {
                calls += 1;
                0
            })
            .unwrap_err();
        assert_eq!(error.actual, RouteStage::Stale);
        assert_eq!(
            (
                run.free_shop_refreshes(),
                boxes(&run),
                run.crystals().pending().len()
            ),
            before
        );
        assert_eq!(calls, 0);
    }
}

#[test]
fn resumed_session_rejects_an_old_receipt_before_the_second_plane() {
    let mut game = start(102, &box_inputs());
    let first = game.start_battle(|| 11).unwrap();
    game.finish_battle(first.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    while game.route().current().id != "1-9" {
        advance(&mut game);
    }
    let mut resumed = MatchSession::new(game.run().clone(), game.route().clone()).unwrap();
    let boss = resumed.start_battle(|| 11).unwrap();
    let stale = resumed.finish_battle(first.id, NodeResult::Win, 100.0, &mut vec![], |_| 0);
    assert_eq!(stale, Err(FinishNodeError::StaleAttempt));
    assert!(boxes(resumed.run()).is_empty());
    resumed
        .finish_battle(boss.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(boxes(resumed.run()), [EquipmentBoxKind::Privilege]);
}

#[test]
fn two_openings_do_not_share_receipts_even_with_identical_combat_seeds() {
    let mut other = start(150, &box_inputs());
    let mut selection = EnvironmentSelection::new(92, 2, [150, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(
            EnvironmentAction {
                selection_id: 92,
                ..action(0, 0)
            },
            &opening(),
            &box_inputs(),
            |_| 0,
        )
        .unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    let first = other.start_battle(|| 11).unwrap();
    let current = game.start_battle(|| 11).unwrap();
    assert_eq!(
        game.finish_battle(first.id, NodeResult::Win, 100.0, &mut vec![], |_| 0),
        Err(FinishNodeError::StaleAttempt)
    );
    game.finish_battle(current.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.route().current().id, "1-2");
    assert_eq!(other.route().current().id, "1-1");
}

#[test]
fn route_and_run_must_match_before_starting_or_resuming() {
    let mut game = start(150, &box_inputs());
    let mut other = start(102, &box_inputs());
    for session in [&mut game, &mut other] {
        advance(session);
        advance(session);
        advance(session);
        assert_eq!(session.route().current().id, "1-3");
    }
    let mut route = game.route().clone();
    assert_eq!(
        MatchSession::new(other.run().clone(), route.clone())
            .unwrap_err()
            .actual,
        RouteStage::Stale
    );
    assert!(matches!(route.start_battle(other.run()),
        Err(run_core::route::StartBattleError::WrongStage(error)) if error.actual == RouteStage::Stale));
    assert_eq!(route.stage(), RouteStage::NodeEntered);
    let mut resumed = MatchSession::new(game.run().clone(), route.clone()).unwrap();
    resumed.start_battle(|| 42).unwrap();
    assert_eq!(
        MatchSession::new(resumed.run().clone(), route)
            .unwrap_err()
            .actual,
        RouteStage::Stale
    );
}

#[path = "environment/decisions.rs"]
mod decisions;

#[path = "environment/replay.rs"]
mod replay;
#[path = "environment/season.rs"]
mod season;

#[path = "environment/gifts.rs"]
mod gifts;

#[path = "environment/entry.rs"]
mod entry;

#[path = "environment/refresh.rs"]
mod refresh;

#[path = "environment/rotation.rs"]
mod rotation;

#[path = "environment/two_star.rs"]
mod two_star;

#[path = "environment/promotions.rs"]
mod promotions;

#[path = "environment/routes.rs"]
mod routes;

#[path = "environment/trotter.rs"]
mod trotter;

#[path = "environment/concept.rs"]
mod concept;

#[path = "environment/contract.rs"]
mod contract;

#[path = "environment/peppy.rs"]
mod peppy;

#[path = "environment/blue.rs"]
mod blue;

#[path = "environment/affix.rs"]
mod affix;

#[path = "environment/quality.rs"]
mod quality;

#[path = "environment/reserve.rs"]
mod reserve;

#[path = "environment/countdown.rs"]
mod countdown;

#[path = "environment/evolution.rs"]
mod evolution;

#[path = "environment/growth.rs"]
mod growth;

#[path = "environment/waste.rs"]
mod waste;
