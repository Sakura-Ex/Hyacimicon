use super::*;

fn rotation(costs: [u8; 20]) -> EnvironmentInputs {
    EnvironmentInputs {
        rotation_trial_costs: Some(costs),
        ..Default::default()
    }
}

#[test]
fn validates_the_whole_selected_replay_before_dealing_and_preserves_the_choice() {
    use EnvironmentError::*;
    let mut choice = EnvironmentSelection::new(91, 2, [114, 113, 120]).unwrap();
    let before = *choice.options().unwrap();
    let mut input = EnvironmentInputs {
        blue_ocean_result: Some(114),
        ..Default::default()
    };
    for (slot, expected) in [
        (0, Missing(RequiredInput::RotationCosts)),
        (1, Replay(ReplayError::RotationCost { entry: 1, cost: 0 })),
        (0, Replay(ReplayError::RotationCost { entry: 20, cost: 6 })),
    ] {
        if let Replay(ReplayError::RotationCost { entry, cost }) = expected {
            let mut costs = [2; 20];
            costs[entry - 1] = cost;
            input.rotation_trial_costs = Some(costs);
        }
        assert_eq!(
            choice
                .choose(action(0, slot), &opening(), &input, |_| unreachable!())
                .unwrap_err(),
            expected
        );
        assert_eq!(choice.options(), Some(&before));
        assert_eq!(choice.revision(), 0);
    }
    let control = start(120, &input);
    assert_eq!(
        control
            .run()
            .environment()
            .and_then(|env| env.rotation_cost()),
        None
    );
    input.rotation_trial_costs = Some([2; 20]);
    let (run, _) = choice
        .choose(action(0, 0), &opening(), &input, |_| 0)
        .unwrap();
    assert_eq!(
        run.environment().and_then(|env| env.rotation_cost()),
        Some(2)
    );
    assert_eq!(run.shop().offers(), control.run().shop().offers());
}

#[test]
fn every_level_and_target_matches_the_exact_cumulative_boundaries() {
    let mut control = start(120, &Default::default());
    let base = control.preparation().unwrap();
    assert!(base.set_extra_population(2));
    for cost in 1..=5 {
        let mut game = start(114, &rotation([cost; 20]));
        let run = game.preparation().unwrap();
        assert!(run.set_extra_population(2));
        let target = usize::from(cost - 1);
        for level in 1..=11 {
            assert!(base.set_shop_progress(level, 0));
            assert!(run.set_shop_progress(level, 0));
            let original = base.shop_cost_odds().map(u16::from);
            let mut counts = [0u8; 5];
            for roll in 0..100 {
                counts[usize::from(run.roll_shop_cost(roll) - 1)] += 1;
            }
            assert_eq!(run.shop_cost_odds(), &counts);
            let boosted = (original[target] * 2).min(100);
            assert_eq!(u16::from(counts[target]), boosted);
            // 用含目标档的完整累积分布核对每个边界，两侧均以整数表示。
            let denominator = 100 - original[target];
            let mut numerator = 0;
            let mut actual = 0;
            for tier in 0..5 {
                numerator += if tier == target {
                    boosted * denominator
                } else {
                    original[tier] * (100 - boosted)
                };
                actual += u16::from(counts[tier]);
                if let Some(boundary) = numerator.checked_div(denominator) {
                    assert_eq!(actual, boundary, "level {level}, cost {cost}, tier {tier}");
                }
            }
        }
    }
}

// 夹具只有一至三费。五级轮岗二费时三档合计 98，轮岗一费时合计 99。
// 费用抽样取 25，落在上述两表的二费、一费。档内最多 90 份，固定抽第一张。
fn roll_25(bound: usize) -> usize {
    if matches!(bound, 98 | 99) { 25 } else { 0 }
}

#[test]
fn manual_rolls_and_level_changes_keep_the_target_and_a_lock_keeps_the_shelf_only() {
    let mut costs = [1; 20];
    costs[0] = 2;
    let mut game = start(114, &rotation(costs));
    let other = start(114, &rotation([2; 20]));
    assert_eq!(format!("{game:?}"), format!("{other:?}"));
    let run = game.preparation().unwrap();
    run.set_coins(20);
    assert!(run.set_shop_progress(4, 2));
    assert_eq!(run.buy_shop_xp(), Ok((5, 0)));
    assert_eq!(run.shop_cost_odds(), &[22, 66, 10, 2, 0]);
    let two = run.catalog().character_id(2, 0);
    for _ in 0..2 {
        run.buy_shop_refresh(roll_25).unwrap();
        assert_eq!(run.shop().offers(), &[Some(two); 5]);
        assert_eq!(
            run.environment().and_then(|env| env.rotation_cost()),
            Some(2)
        );
    }
    let bought = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(bought).character, two);
    assert_eq!(run.economy().coins(), 10);
    let locked = run.shop().offers().to_vec();
    run.set_shop_locked(true);
    run.set_coins(0);
    assert_eq!(
        run.buy_shop_refresh(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert!(run.shop().locked());
    let first = game.start_battle(|| 1).unwrap();
    game.restart_battle().unwrap();
    assert_eq!(
        game.finish_battle(
            first.id,
            NodeResult::Win,
            100.,
            &mut vec![],
            |_| unreachable!()
        ),
        Err(FinishNodeError::StaleAttempt)
    );
    game.leave_battle().unwrap();
    let last = game.reenter_battle(|| 2).unwrap();
    assert_eq!(
        game.run().environment().and_then(|env| env.rotation_cost()),
        Some(2)
    );
    game.finish_battle(
        last.id,
        NodeResult::Win,
        100.,
        &mut vec![],
        |_| unreachable!(),
    )
    .unwrap();
    let run = game.preparation().unwrap();
    assert_eq!(
        run.environment().and_then(|env| env.rotation_cost()),
        Some(1)
    );
    assert_eq!(run.shop_cost_odds(), &[90, 6, 3, 1, 0]);
    assert!(!run.shop().locked());
    assert_eq!(run.shop().offers(), locked);
    run.buy_shop_refresh_at(0, roll_25).unwrap();
    assert_eq!(
        run.shop().offers(),
        &[Some(run.catalog().character_id(1, 0)); 5]
    );
}

#[test]
fn blue_ocean_changes_target_before_dealing_only_on_the_twenty_formal_entries() {
    let costs = std::array::from_fn(|i| (i % 5 + 1) as u8);
    let mut input = rotation(costs);
    input.blue_ocean_result = Some(114);
    let mut game = start(113, &input);
    assert_eq!(
        game.run().environment().map(|env| env.selected),
        Some(id(113))
    );
    assert_eq!(game.run().environment().map(|env| env.id), Some(id(114)));
    assert_eq!(game.run().economy().coins(), 9);
    assert!(game.preparation().unwrap().set_shop_progress(5, 0));
    let first = game.start_battle(|| 42).unwrap();
    game.finish_battle(first.id, NodeResult::Win, 100., &mut vec![], roll_25)
        .unwrap();
    let two = game.run().catalog().character_id(2, 0);
    assert_eq!(game.run().shop().offers(), &[Some(two); 5]);
    let mut game = MatchSession::new(game.run().clone(), game.route().clone()).unwrap();
    let mut prompts = 0;
    while game.route().stage() != RouteStage::Finished {
        let entry = game.route().entered_nodes();
        assert_eq!(
            game.run().environment().and_then(|env| env.rotation_cost()),
            Some(costs[entry - 1])
        );
        if matches!(
            game.route().stage(),
            RouteStage::InvestmentChoice | RouteStage::SupplyChoice
        ) {
            prompts += 1;
        }
        advance(&mut game);
    }
    assert_eq!((prompts, game.route().entered_nodes()), (6, 20));
}

#[test]
fn capped_tier_without_drawable_stock_never_deals_zero_weight_cards() {
    let mut game = start(114, &rotation([1; 20]));
    let run = game.preparation().unwrap();
    assert!(run.set_shop_progress(4, 0));
    assert_eq!(run.shop_cost_odds(), &[100, 0, 0, 0, 0]);
    let held = [0, 1, 2].map(|i| {
        run.insert_unit(run_core::Unit {
            character: run.catalog().character_id(1, i),
            stars: 3,
        })
    });
    let other = run.catalog().character_id(2, 0);
    let remaining = run.card_pool().unwrap().remaining(other);
    assert!(remaining > 0);
    run.buy_shop_refresh_at(0, |_| unreachable!()).unwrap();
    assert_eq!(run.shop().offers(), &[None; 5]);
    assert_eq!(run.card_pool().unwrap().remaining(other), remaining);
    let released = run.remove_unit(held[2]).character;
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.shop().offers(), &[Some(released); 5]);
}
