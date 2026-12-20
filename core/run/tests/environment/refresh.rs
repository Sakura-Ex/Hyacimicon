use super::*;

#[test]
fn only_the_thirtieth_paid_refresh_pays_out_and_the_next_one_costs_one() {
    let mut game = start(120, &Default::default());
    let run = game.preparation().unwrap();
    run.set_coins(59);
    for _ in 0..29 {
        run.buy_shop_refresh(|_| 0).unwrap();
    }
    assert_eq!(run.coins(), 1);
    run.auto_refresh_shop(|_| 0);
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.shop_refresh_price(), 2);
    assert_eq!(run.refreshes_until_reward(), Some(1));
    assert_eq!(
        run.buy_shop_refresh(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.refreshes_until_reward(), Some(1));
    run.set_coins(u32::MAX);
    run.set_shop_locked(true);
    let before = run.offers().to_vec();
    assert_eq!(
        run.buy_shop_refresh(|_| unreachable!()),
        Err(PurchaseError::RewardOverflow)
    );
    assert_eq!(run.coins(), u32::MAX);
    assert!(run.shop_locked());
    assert_eq!(run.offers(), before);
    assert_eq!(run.refreshes_until_reward(), Some(1));
    run.set_coins(2);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.coins(), 20);
    assert_eq!(run.refreshes_until_reward(), Some(0));
    assert_eq!(run.shop_refresh_price(), 1);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.coins(), 19);
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.coins(), 19);
    run.buy_shop_refresh_at(2, |_| 0).unwrap();
    assert_eq!(run.coins(), 18);
}

#[test]
fn twentieth_manual_refresh_obeys_explicit_scope_and_grants_a_usable_projector_once() {
    use run_core::environment::CountedRefreshes::*;
    let mut selection = EnvironmentSelection::new(91, 2, [106, 120, 150]).unwrap();
    assert_eq!(
        selection
            .choose(
                action(0, 0),
                &opening(),
                &Default::default(),
                |_| unreachable!()
            )
            .unwrap_err(),
        EnvironmentError::MissingRefreshScope
    );
    for scope in [PaidOnly, AllManual] {
        let input = EnvironmentInputs {
            counted_refreshes: Some(scope),
            ..Default::default()
        };
        let mut game = start(106, &input);
        let run = game.preparation().unwrap();
        run.set_coins(40);
        run.auto_refresh_shop(|_| 0);
        for _ in 0..19 {
            run.buy_shop_refresh(|_| 0).unwrap();
        }
        assert_eq!(run.coins(), 2);
        assert_eq!(run.employee_projector_uses(), 0);
        run.buy_shop_refresh_at(0, |_| 0).unwrap();
        if scope == PaidOnly {
            assert_eq!(run.refreshes_until_reward(), Some(1));
            assert_eq!(run.employee_projector_uses(), 0);
            run.buy_shop_refresh(|_| 0).unwrap();
            assert_eq!(run.coins(), 30);
        } else {
            assert_eq!(run.coins(), 32);
        }
        assert_eq!(run.refreshes_until_reward(), Some(0));
        assert_eq!(run.employee_projector_uses(), 1);
        let unit = run.field()[0].unwrap();
        assert!(run.use_employee_projector(unit));
        assert_eq!(run.units().count(), 5);
        let coins = run.coins();
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.coins(), coins - 2);
        assert_eq!(run.employee_projector_uses(), 0);
    }
}

#[test]
fn a_discounted_refresh_can_reach_the_threshold_after_a_session_takeover() {
    use run_core::environment::CountedRefreshes::PaidOnly;
    for (portal, threshold, bonus) in [(106, 20, 30), (120, 30, 20)] {
        let input = EnvironmentInputs {
            counted_refreshes: Some(PaidOnly),
            ..Default::default()
        };
        let mut game = start(portal, &input);
        let run = game.preparation().unwrap();
        run.set_coins(40);
        for _ in 1..threshold {
            run.buy_shop_refresh_at(1, |_| 0).unwrap();
        }
        advance(&mut game);
        let mut resumed = MatchSession::new(game.run().clone(), game.route().clone()).unwrap();
        let run = resumed.preparation().unwrap();
        assert_eq!(run.refreshes_until_reward(), Some(1));
        run.set_shop_locked(true);
        let before = run.coins();
        run.buy_shop_refresh_at(1, |_| 0).unwrap();
        assert!(!run.shop_locked());
        assert_eq!(run.coins(), before - 1 + bonus);
        assert_eq!(run.refreshes_until_reward(), Some(0));
        assert_eq!(run.employee_projector_uses(), u32::from(portal == 106));
        assert_eq!(run.shop_refresh_price(), if portal == 120 { 1 } else { 2 });
    }
}

#[test]
fn rejected_free_refresh_keeps_the_last_step_and_projector_for_retry() {
    use run_core::environment::CountedRefreshes::AllManual;
    let input = EnvironmentInputs {
        counted_refreshes: Some(AllManual),
        ..Default::default()
    };
    let mut game = start(106, &input);
    let run = game.preparation().unwrap();
    for _ in 0..19 {
        run.buy_shop_refresh_at(0, |_| 0).unwrap();
    }
    run.set_coins(u32::MAX - 29);
    assert_eq!(
        run.buy_shop_refresh_at(0, |_| unreachable!()),
        Err(PurchaseError::RewardOverflow)
    );
    assert_eq!(run.refreshes_until_reward(), Some(1));
    assert_eq!(run.employee_projector_uses(), 0);
    assert_eq!(run.coins(), u32::MAX - 29);
    run.buy_shop_refresh_at(1, |_| 0).unwrap();
    assert_eq!(run.coins(), u32::MAX);
    assert_eq!(run.refreshes_until_reward(), Some(0));
    assert_eq!(run.employee_projector_uses(), 1);
}
