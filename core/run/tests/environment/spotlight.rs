use super::*;
use run_core::{
    CrystalQuality, CrystalReward, PositionError,
    route::{SpotlightError::*, SpotlightSelection, StartBattleError, WrongRouteStage},
};

const INITIAL: [u32; 2] = [100000, 100003];

fn reach(game: &mut MatchSession, node: &str) {
    while game.route().current().id != node || game.route().stage() != RouteStage::NodeEntered {
        advance(game);
    }
}

fn shown(game: &MatchSession) -> SpotlightSelection {
    game.route().spotlight_selection().unwrap()
}

#[test]
fn early_windows_replace_boss_windows_and_never_reopen_on_retry() {
    let mut game = start(149, &EnvironmentInputs::default());
    let mut windows = Vec::new();
    while game.route().stage() != RouteStage::Finished {
        if !game.route().spotlight_available() {
            assert_eq!(game.open_spotlight(INITIAL), Err(Unavailable));
            advance(&mut game);
            continue;
        }
        assert_eq!(game.route().stage(), RouteStage::NodeEntered);
        windows.push(game.route().current().id);
        // 沿用可跳过的回放口径。第一轮不开，第二轮照常可选。
        if windows.len() == 2 {
            game.open_spotlight(INITIAL).unwrap();
            let unit = game.run().field()[0].unwrap();
            game.choose_spotlight(&shown(&game), 1, unit).unwrap();
            assert_eq!(game.open_spotlight(INITIAL), Err(Unavailable));
        }
        let first = game.start_battle(|| 17).unwrap();
        let retry = game.restart_battle().unwrap();
        assert_ne!(first.id, retry.id);
        assert_eq!(first.seed, retry.seed);
        game.leave_battle().unwrap();
        assert_eq!(game.open_spotlight(INITIAL), Err(Unavailable));
        assert_eq!(
            game.reposition(Position::Field(0), Position::Bench(0)),
            Err(PositionError::MovementLocked)
        );
        game.reposition(Position::Field(0), Position::Field(1))
            .unwrap();
        let battle = game.reenter_battle(|| 21).unwrap();
        for stale in [first.id, retry.id] {
            assert_eq!(
                game.battle_spotlights(stale),
                Err(FinishNodeError::StaleAttempt)
            );
        }
        let records = game.battle_spotlights(battle.id).unwrap();
        assert_eq!(records.len(), windows.len() - 1);
        if windows.len() == 2 {
            assert_eq!(
                (records[0].definition, records[0].difficulty_increase),
                (100003, 3)
            );
        }
        assert_eq!(battle.seed, 21);
        assert_eq!(battle.enemy_difficulty_delta, 0);
        game.finish_battle(battle.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
    }
    assert_eq!(windows, ["1-6", "2-4"]);
    assert_eq!(game.route().spotlight_history().len(), 1);
    assert_eq!(game.route().spotlight_history()[0].node, "2-4");
}

#[test]
fn blue_ocean_shares_the_price_across_both_slots_and_resets_it_each_window() {
    for (extended, limit) in [(false, 6), (true, 8)] {
        let input = EnvironmentInputs {
            blue_ocean_result: Some(149),
            extended_spotlight_discount: extended,
            ..Default::default()
        };
        let mut game = start(113, &input);
        assert_eq!(game.run().selected_environment(), Some(id(113)));
        assert_eq!(game.run().environment(), Some(id(149)));
        reach(&mut game, "1-6");
        let unit = game.run().field()[0].unwrap();
        game.preparation().unwrap().set_coins(limit + 2);
        game.open_spotlight(INITIAL).unwrap();
        for i in 0..=limit {
            let before = shown(&game);
            assert_eq!(before.refresh_price, if i < limit { 1 } else { 2 });
            let slot = (i % 2) as usize;
            game.refresh_spotlight(&before, slot, 100105).unwrap();
            let after = shown(&game);
            assert_eq!(after.options[1 - slot], before.options[1 - slot]);
            assert_ne!(
                after.options[slot].option_id,
                before.options[slot].option_id
            );
            assert_eq!(after.refresh_count, i + 1);
        }
        assert_eq!(game.run().coins(), 0);
        let last = shown(&game);
        assert_eq!(
            game.refresh_spotlight(&last, 0, 130101),
            Err(InsufficientCoins)
        );
        assert_eq!(shown(&game), last);
        let first = game.choose_spotlight(&last, 1, unit).unwrap();
        assert_eq!((first.definition, first.difficulty_increase), (100105, 5));
        reach(&mut game, "2-4");
        let old_route = game.route().clone();
        game.open_spotlight(INITIAL).unwrap();
        let new = shown(&game);
        assert_eq!((new.refresh_count, new.refresh_price), (0, 1));
        let second = game.choose_spotlight(&new, 1, unit).unwrap();
        assert_eq!(second.difficulty_increase, 3);
        assert_eq!(
            MatchSession::new(game.run().clone(), old_route)
                .unwrap_err()
                .actual,
            RouteStage::Stale
        );
        let mut restored = MatchSession::new(game.run().clone(), game.route().clone()).unwrap();
        assert_eq!(restored.route().spotlight_history(), &[first, second]);
        assert_eq!(restored.active_spotlight(unit), Some(second));
        restored.preparation().unwrap().sell_unit(unit);
        assert_eq!(restored.active_spotlight(unit), None);
    }
}

#[test]
fn returning_allows_moves_and_crystals_without_redealing_or_resetting_the_draft() {
    let mut game = start(149, &EnvironmentInputs::default());
    reach(&mut game, "1-6");
    let entered = game.route().entered_nodes();
    let previous = game.run().field()[0].unwrap();
    let incoming = game.run().bench()[0].unwrap().unit().unwrap();
    let coin = game
        .preparation()
        .unwrap()
        .add_crystal(CrystalQuality::Gold, [CrystalReward::Coins(2)]);
    let balance = game.run().coins();
    game.open_spotlight(INITIAL).unwrap();
    assert!(game.open_crystal(coin).is_none());
    assert_eq!(
        game.reposition(Position::Field(0), Position::Bench(0)),
        Err(PositionError::MovementLocked)
    );
    game.refresh_spotlight(&shown(&game), 0, 130101).unwrap();
    let draft = shown(&game);
    game.return_to_spotlight_preparation(&draft).unwrap();
    let before_move = shown(&game);
    assert_eq!(
        game.preparation().unwrap_err().actual,
        RouteStage::SpotlightPreparation
    );
    assert_eq!(
        game.start_battle(|| unreachable!()),
        Err(StartBattleError::WrongStage(WrongRouteStage {
            expected: RouteStage::NodeEntered,
            actual: RouteStage::SpotlightPreparation
        }))
    );
    assert!(matches!(
        game.choose_spotlight(&before_move, 1, previous),
        Err(WrongStage(_))
    ));
    assert_eq!(
        game.reposition(Position::Field(0), Position::Bench(99)),
        Err(PositionError::InvalidSlot)
    );
    assert_eq!(shown(&game), before_move);
    game.reposition(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(
        game.return_to_spotlight_selection(&before_move),
        Err(StaleSelection)
    );
    let before_open = shown(&game);
    game.open_crystal(coin).unwrap();
    assert_eq!(
        game.return_to_spotlight_selection(&before_open),
        Err(StaleSelection)
    );
    let after_open = shown(&game);
    assert!(game.open_crystal(coin).is_none());
    game.return_to_spotlight_selection(&after_open).unwrap();
    let after = shown(&game);
    assert_eq!(after.options, draft.options);
    assert_eq!((after.refresh_count, after.refresh_price), (1, 1));
    assert_eq!(game.run().coins(), balance + 1);
    assert_eq!(
        game.choose_spotlight(&draft, 0, incoming),
        Err(StaleSelection)
    );
    assert_eq!(game.choose_spotlight(&after, 0, previous), Err(NotFielded));
    let grant = game.choose_spotlight(&after, 0, incoming).unwrap();
    assert_eq!((grant.unit, grant.difficulty_increase), (incoming, 8));
    assert_eq!(game.route().stage(), RouteStage::NodeEntered);
    assert_eq!(game.route().entered_nodes(), entered);
    assert!(game.route().spotlight_selection().is_none());
}

#[test]
fn rejected_options_and_stale_views_do_not_spend_or_replace_either_slot() {
    let mut game = start(149, &EnvironmentInputs::default());
    reach(&mut game, "1-6");
    assert_eq!(game.open_spotlight([100000, 0]), Err(UnknownDefinition(0)));
    assert!(game.route().spotlight_available());
    game.open_spotlight(INITIAL).unwrap();
    let before = shown(&game);
    assert_eq!(before.options[0].difficulty_increase, 0);
    let mut other = game.clone();
    other.refresh_spotlight(&before, 0, 100105).unwrap();
    game.refresh_spotlight(&before, 0, 130101).unwrap();
    let current = shown(&game);
    let balance = game.run().coins();
    assert_eq!(
        game.refresh_spotlight(&before, 1, 100002),
        Err(StaleSelection)
    );
    assert_eq!(
        game.refresh_spotlight(&shown(&other), 1, 100002),
        Err(StaleSelection)
    );
    assert_eq!(
        game.refresh_spotlight(&current, 2, 100002),
        Err(InvalidSlot)
    );
    assert_eq!(
        game.refresh_spotlight(&current, 1, 0),
        Err(UnknownDefinition(0))
    );
    assert_eq!(shown(&game), current);
    // 来回切换超过 255 步后，旧视图也不能重新生效。
    for _ in 0..128 {
        game.return_to_spotlight_preparation(&shown(&game)).unwrap();
        game.return_to_spotlight_selection(&shown(&game)).unwrap();
    }
    assert_eq!(
        game.refresh_spotlight(&current, 1, 100002),
        Err(StaleSelection)
    );
    assert_eq!(game.run().coins(), balance);
}

#[test]
fn purchase_uses_six_free_refreshes_per_run_then_one_coin_even_after_eight_rolls() {
    let mut game = start(151, &EnvironmentInputs::default());
    assert_eq!(game.run().free_shop_refreshes(), 0);
    let initial = game.run().coins();
    game.preparation().unwrap().buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(game.run().coins(), initial - 2);
    assert_eq!(game.route().free_spotlight_refreshes(), 6);
    reach(&mut game, "1-9");
    game.preparation().unwrap().set_coins(0);
    game.open_spotlight(INITIAL).unwrap();
    let first = shown(&game);
    assert_eq!(
        game.refresh_spotlight(&first, 0, 0),
        Err(UnknownDefinition(0))
    );
    assert_eq!(shown(&game), first);
    game.refresh_spotlight(&first, 0, 100105).unwrap();
    assert_eq!(
        game.refresh_spotlight(&first, 0, 100105),
        Err(StaleSelection)
    );
    game.refresh_spotlight(&shown(&game), 1, 130101).unwrap();
    let unit = game.run().field()[0].unwrap();
    game.choose_spotlight(&shown(&game), 0, unit).unwrap();
    assert_eq!(game.route().free_spotlight_refreshes(), 4);
    assert_eq!(game.run().coins(), 0);

    reach(&mut game, "2-7");
    let run = game.preparation().unwrap();
    run.set_coins(0);
    let coin = run.add_crystal(CrystalQuality::Gold, [CrystalReward::Coins(5)]);
    game.open_spotlight(INITIAL).unwrap();
    assert_eq!(shown(&game).refresh_count, 0);
    for left in (1..=4).rev() {
        let view = shown(&game);
        assert_eq!((view.free_refreshes, view.refresh_price), (left, 0));
        game.refresh_spotlight(&view, 0, 100105).unwrap();
    }
    let paid = shown(&game);
    assert_eq!((paid.free_refreshes, paid.refresh_price), (0, 1));
    assert_eq!(
        game.refresh_spotlight(&paid, 1, 130101),
        Err(InsufficientCoins)
    );
    assert_eq!(shown(&game), paid);
    game.return_to_spotlight_preparation(&paid).unwrap();
    game.open_crystal(coin).unwrap();
    game.return_to_spotlight_selection(&shown(&game)).unwrap();
    for left in (0..5).rev() {
        game.refresh_spotlight(&shown(&game), 1, 130101).unwrap();
        assert_eq!(game.run().coins(), left);
    }
    let last = shown(&game);
    assert_eq!((last.refresh_count, last.refresh_price), (9, 1));
    game.choose_spotlight(&last, 1, unit).unwrap();
    assert_eq!(game.route().free_spotlight_refreshes(), 0);
}

#[test]
fn purchase_through_blue_ocean_keeps_unused_refreshes_until_the_second_boss() {
    let input = EnvironmentInputs {
        blue_ocean_result: Some(151),
        extended_spotlight_discount: true,
        ..Default::default()
    };
    let mut game = start(113, &input);
    assert_eq!(game.run().selected_environment(), Some(id(113)));
    assert_eq!(game.run().environment(), Some(id(151)));
    let mut windows = Vec::new();
    while game.route().stage() != RouteStage::Finished {
        if game.route().spotlight_available() {
            windows.push(game.route().current().id);
            if windows.len() == 2 {
                game.open_spotlight(INITIAL).unwrap();
                assert_eq!(shown(&game).free_refreshes, 6);
                let unit = game.run().field()[0].unwrap();
                game.choose_spotlight(&shown(&game), 1, unit).unwrap();
            }
        }
        advance(&mut game);
    }
    assert_eq!(windows, ["1-9", "2-7"]);
    assert_eq!(game.route().free_spotlight_refreshes(), 6);
}

#[test]
fn opening_a_spotlight_cannot_reactivate_a_node_settled_by_another_route() {
    for (portal, node, next) in [(149, "1-6", "1-7"), (151, "1-9", "2-1")] {
        let mut game = start(portal, &EnvironmentInputs::default());
        reach(&mut game, node);
        let prior = game.route().clone();
        let mut advanced = prior.clone();
        let run = game.preparation().unwrap();
        advanced.start_battle(run).unwrap();
        advanced
            .finish_combat_node(run, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        let coins = run.coins();
        let stale = WrongRouteStage {
            expected: RouteStage::NodeEntered,
            actual: RouteStage::Stale,
        };
        assert_eq!(game.open_spotlight(INITIAL), Err(WrongStage(stale)));
        assert_eq!(game.route(), &prior);
        assert_eq!(game.run().coins(), coins);
        assert_eq!(
            game.start_battle(|| unreachable!()),
            Err(StartBattleError::WrongStage(stale))
        );
        let current = MatchSession::new(game.run().clone(), advanced).unwrap();
        assert_eq!(current.route().current().id, next);
    }
}

#[test]
fn equally_long_branches_cannot_mix_spotlight_views_or_confirmations() {
    let mut game = start(151, &EnvironmentInputs::default());
    reach(&mut game, "1-9");
    game.open_spotlight(INITIAL).unwrap();
    let shared = shown(&game);
    let unit = game.run().field()[0].unwrap();
    let mut other = game.clone();
    let mut confirmed = game.clone();
    confirmed.choose_spotlight(&shared, 1, unit).unwrap();

    // 相同候选与次数不代表两个分支的操作可以互换。
    for branch in [&mut game, &mut other] {
        branch.refresh_spotlight(&shared, 0, 100105).unwrap();
    }
    let current = shown(&game);
    let foreign = shown(&other);
    assert_eq!(current.options, foreign.options);
    assert_eq!(format!("{current:?}"), format!("{foreign:?}"));
    assert_eq!(
        game.choose_spotlight(&foreign, 1, unit),
        Err(StaleSelection)
    );
    assert_eq!(shown(&game), current);

    // 同一步可用于刷新或确认。禁止用确认后的路线接管仍在待选的局面。
    assert_eq!(
        MatchSession::new(game.run().clone(), confirmed.route().clone())
            .unwrap_err()
            .actual,
        RouteStage::Stale
    );
    let grant = game.choose_spotlight(&current, 0, unit).unwrap();
    assert_eq!(game.route().spotlight_history(), &[grant]);
    let mut fork = game.clone();
    let first = game.start_battle(|| 42).unwrap();
    let second = fork.start_battle(|| 42).unwrap();
    assert_ne!(first.id, second.id);
    assert_eq!(
        game.require_attempt(second.id),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(first.enemy_difficulty_delta, 0);
}
