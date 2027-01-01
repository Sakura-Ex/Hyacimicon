use super::*;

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
