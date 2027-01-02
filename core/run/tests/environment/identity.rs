use super::*;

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
