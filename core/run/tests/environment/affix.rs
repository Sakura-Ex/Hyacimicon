use super::*;
use run_core::environment::DisabledAffix;

fn affixes(ids: &[u32], disabled: u32) -> EnvironmentInputs {
    EnvironmentInputs {
        enemy_affixes: Some(ids.into()),
        disabled_affix: Some(disabled),
        blue_ocean_result: Some(146),
        ..Default::default()
    }
}

#[test]
fn sabotage_rejects_ambiguous_or_missing_results_before_any_draw_and_can_retry() {
    use EnvironmentError::*;
    let mut choice = EnvironmentSelection::new(91, 2, [146, 113, 120]).unwrap();
    let before = *choice.options().unwrap();
    let mut missing_list = affixes(&[], 1001);
    missing_list.enemy_affixes = None;
    let mut missing_result = affixes(&[1001], 1001);
    missing_result.disabled_affix = None;
    for (input, expected) in [
        (missing_list, Missing(RequiredInput::EnemyAffixes)),
        (missing_result, Missing(RequiredInput::DisabledAffix)),
        (
            affixes(&[], 1001),
            Affix(AffixError::AffixNotGenerated(1001)),
        ),
        (
            affixes(&[1006, 2002], 1001),
            Affix(AffixError::AffixNotGenerated(1001)),
        ),
        (
            affixes(&[1001], 35301001),
            Affix(AffixError::UnknownEnemyAffix(35301001)),
        ),
        (
            affixes(&[1001, 4004], 1001),
            Affix(AffixError::UnknownEnemyAffix(4004)),
        ),
        (
            affixes(&[1001, 2002, 1001], 1001),
            Affix(AffixError::DuplicateEnemyAffix(1001)),
        ),
        (
            affixes(&[1001, 2002, 2002], 1001),
            Affix(AffixError::DuplicateEnemyAffix(2002)),
        ),
    ] {
        for slot in [0, 1] {
            assert_eq!(
                choice
                    .choose(action(0, slot), &opening(), &input, |_| unreachable!())
                    .unwrap_err(),
                expected
            );
            assert_eq!(choice.revision(), 0);
            assert_eq!(choice.options(), Some(&before));
        }
    }
    let (run, route) = choice
        .choose(action(0, 1), &opening(), &affixes(&[4013], 4013), |_| 0)
        .unwrap();
    assert_eq!(run.environment().map(|env| env.selected), Some(id(113)));
    assert_eq!(run.environment().map(|env| env.id), Some(id(146)));
    assert_eq!(run.economy().coins(), 9);
    assert_eq!(
        run.environment().and_then(|env| env.disabled_enemy_affix()),
        Some(DisabledAffix { id: 4013, slot: 0 })
    );
    assert_eq!(run.enemy_affixes(), Some([].as_slice()));
    let mut game = MatchSession::new(run, route).unwrap();
    let attempt = game.start_battle(|| 1).unwrap();
    assert_eq!(game.battle_affixes(attempt.id), Ok(Some([].as_slice())));
}

#[test]
fn shared_rule_and_empty_rule_ids_stay_distinct_and_keep_their_order() {
    // 人工并列同参数词缀，检查按 ID 失效，不推断实机生成资格。
    let ids = [4015, 1006, 4013, 1001];
    let play = |portal, disabled| {
        let input = affixes(&ids, disabled);
        let mut draws = Vec::new();
        let mut choice = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
        let (run, _) = choice
            .choose(action(0, 0), &opening(), &input, |n| {
                draws.push(n);
                0
            })
            .unwrap();
        assert_eq!(input.enemy_affixes.as_deref(), Some(ids.as_slice()));
        (run, draws)
    };
    let (ordinary, baseline) = play(120, u32::MAX);
    assert_eq!(
        ordinary
            .environment()
            .and_then(|env| env.disabled_enemy_affix()),
        None
    );
    assert_eq!(ordinary.enemy_affixes(), Some(ids.as_slice()));
    for (slot, &id) in ids.iter().enumerate() {
        let (run, draws) = play(146, id);
        assert_eq!(draws, baseline);
        assert_eq!(run.shop().offers(), ordinary.shop().offers());
        assert_eq!(
            run.environment().and_then(|env| env.disabled_enemy_affix()),
            Some(DisabledAffix { id, slot })
        );
        let mut expected = ids.to_vec();
        expected.remove(slot);
        assert_eq!(run.enemy_affixes(), Some(expected.as_slice()));
    }
    let mut missing = start(120, &Default::default());
    let attempt = missing.start_battle(|| 1).unwrap();
    assert_eq!(missing.battle_affixes(attempt.id), Ok(None));
    let empty = start(120, &affixes(&[], 1001));
    assert_eq!(empty.run().enemy_affixes(), Some([].as_slice()));
    assert_eq!(
        empty
            .run()
            .environment()
            .and_then(|env| env.disabled_enemy_affix()),
        None
    );
}

#[test]
fn only_the_current_attempt_can_read_the_remaining_ids_across_all_three_planes() {
    let input = affixes(&[3007, 2002, 1006, 4013], 2002);
    let mut game = start(146, &input);
    let mut other = EnvironmentSelection::new(92, 2, [146, 101, 102]).unwrap();
    let (run, route) = other
        .choose(
            EnvironmentAction {
                selection_id: 92,
                ..action(0, 0)
            },
            &opening(),
            &input,
            |_| 0,
        )
        .unwrap();
    let mut other = MatchSession::new(run, route).unwrap();
    let foreign = other.start_battle(|| 10).unwrap();
    let expected = [3007, 1006, 4013];
    let stale = Err(FinishNodeError::StaleAttempt);
    let mut count = 0;
    while game.route().stage() != RouteStage::Finished {
        if game.route().stage() != RouteStage::NodeEntered {
            advance(&mut game);
            continue;
        }
        let first = game.start_battle(|| 10).unwrap();
        assert_eq!(game.battle_affixes(foreign.id), stale);
        assert_eq!(game.battle_affixes(first.id), Ok(Some(expected.as_slice())));
        let retry = game.restart_battle().unwrap();
        assert_eq!(game.battle_affixes(first.id), stale);
        assert_eq!(game.battle_affixes(retry.id), Ok(Some(expected.as_slice())));
        game.leave_battle().unwrap();
        assert_eq!(game.battle_affixes(retry.id), stale);
        let last = game.reenter_battle(|| 11).unwrap();
        assert_eq!(game.battle_affixes(last.id), Ok(Some(expected.as_slice())));
        game.finish_battle(last.id, NodeResult::Win, 100., &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.battle_affixes(last.id), stale);
        count += 1;
    }
    assert_eq!(count, 20);
}

#[test]
fn absorber_removes_only_its_left_neighbors_before_sabotage() {
    for pos in 1..=3 {
        let mut ids = [1003, 2002, 3005, 4013];
        ids[pos] = 4041;
        let mut choice = EnvironmentSelection::new(91, 2, [146, 113, 120]).unwrap();
        assert_eq!(
            choice
                .choose(
                    action(0, 0),
                    &opening(),
                    &affixes(&ids, 1003),
                    |_| unreachable!()
                )
                .unwrap_err(),
            EnvironmentError::Affix(AffixError::AffixNotGenerated(1003))
        );
        let (run, _) = choice
            .choose(action(0, 0), &opening(), &affixes(&ids, 4041), |_| 0)
            .unwrap();
        assert_eq!(
            run.environment()
                .and_then(|env| env.original_enemy_affixes()),
            Some(ids.as_slice())
        );
        assert_eq!(
            run.environment().and_then(|env| env.disabled_enemy_affix()),
            Some(DisabledAffix {
                id: 4041,
                slot: pos
            })
        );
        assert_eq!(
            run.environment()
                .map(|env| env.absorbed_enemy_affixes())
                .unwrap_or_default(),
            &ids[..pos]
        );
        assert_eq!(run.enemy_affixes(), Some(&ids[pos + 1..]));
        let mut choice = EnvironmentSelection::new(91, 2, [120, 113, 146]).unwrap();
        let (run, _) = choice
            .choose(action(0, 0), &opening(), &affixes(&ids, 4041), |_| 0)
            .unwrap();
        assert_eq!(run.enemy_affixes(), Some(&ids[pos..]));
    }
}

#[test]
fn sabotage_keeps_opening_damage_but_absorption_prevents_it() {
    for (ids, disabled, remaining) in [
        ([1001, 4020, 4039], 4020, 60),
        ([1001, 4020, 4041], 4041, 80),
        ([1001, 4041, 4020], 4041, 60),
    ] {
        let game = start(146, &affixes(&ids, disabled));
        assert_eq!(game.run().health().current, remaining);
        assert_eq!(game.run().health().maximum, 80);
    }
}

#[test]
fn financing_counts_free_manual_refreshes_but_not_automatic_or_rejected_deals() {
    let mut input = affixes(&[4039], 4039);
    input.unused_refreshes = Some(UnusedRefreshes::Carry);
    let mut game = start(150, &input);
    let run = game.preparation().unwrap();
    assert_eq!(run.free_shop_refreshes(), 2);
    run.auto_refresh_shop(|_| 0);
    for left in [30, 29] {
        assert_eq!(run.financing_refreshes_left(), Some(left));
        assert_eq!(run.shop_refresh_price(), 0);
        run.buy_shop_refresh(|_| 0).unwrap();
    }
    assert_eq!(run.shop_refresh_price(), 3);
    run.set_coins(2);
    assert_eq!(
        run.buy_shop_refresh(|_| panic!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.financing_refreshes_left(), Some(28));
    assert!(run.set_shop_progress(8, 0));
    run.add_shop_xp(run.shop_xp_to_next().unwrap());
    assert_eq!(run.financing_refreshes_left(), Some(0));
    assert_eq!(run.shop_refresh_price(), 2);
    let disabled = start(146, &input);
    assert_eq!(disabled.run().financing_refreshes_left(), None);
    assert_eq!(disabled.run().shop_refresh_price(), 2);
}

#[test]
fn growing_pains_can_take_only_coins_left_after_payment() {
    for (balance, loss) in [(3, 0), (4, 0), (5, 1), (6, 1)] {
        let mut game = start(135, &affixes(&[4018], 4018));
        let run = game.preparation().unwrap();
        assert!(run.set_shop_progress(8, 0));
        run.set_coins(balance);
        assert_eq!(
            run.shop_xp_price(),
            run_core::transaction::ShopXpPrice::Coins(4)
        );
        assert_eq!(run.shop_xp_coin_loss(), loss);
        if balance == 3 {
            assert_eq!(
                run.buy_shop_xp(),
                Err(run_core::shop::BuyXpError::InsufficientCoins)
            );
            assert_eq!((run.economy().coins(), run.economy().experience()), (3, 0));
        } else {
            assert_eq!(run.buy_shop_xp(), Ok((8, 4)));
            assert_eq!(run.economy().coins(), balance - 4 - loss);
        }
    }
}

#[test]
fn growing_pains_keeps_xp_discounts_and_accepts_health_at_zero_coins() {
    use run_core::{route::InvestmentId, transaction::ShopXpPrice};
    for (ids, price) in [
        ([103701, 100101, 100201], ShopXpPrice::Coins(3)),
        ([301801, 300101, 300401], ShopXpPrice::Health(6)),
    ] {
        let mut game = start(120, &affixes(&[4018], 4018));
        advance(&mut game);
        advance(&mut game);
        game.take_investment(ids.map(|id| InvestmentId::from_id(id).unwrap()), 0, |_| 0)
            .unwrap();
        let run = game.preparation().unwrap();
        assert!(run.set_shop_progress(8, 0));
        let (cost, hp) = match price {
            ShopXpPrice::Coins(n) => (n, 0),
            ShopXpPrice::Health(n) => (0, n),
        };
        for extra in [2, 0] {
            run.set_coins(cost + extra);
            let before = run.health().current;
            assert_eq!(run.shop_xp_price(), price);
            assert_eq!(run.shop_xp_coin_loss(), extra.min(1));
            run.buy_shop_xp().unwrap();
            assert_eq!(
                (run.health().current, run.economy().coins()),
                (before - hp, extra.saturating_sub(1))
            );
        }
    }
}

#[test]
fn sold_out_positions_never_reserve_a_card_and_survive_a_lock() {
    use run_core::shop::ShopOffer;
    let mut game = start(135, &affixes(&[4040], 4040));
    let run = game.preparation().unwrap();
    let ch = run.catalog().character_id(1, 0);
    let stock = |run: &RunState| run.card_pool().unwrap().remaining(ch);
    let original = stock(run);
    assert!((0..5).all(|i| run.shop().offer(i) == Some(ShopOffer::SoldOut)));
    let mut mask = [0, 1, 0, 9, 0].into_iter();
    run.refresh_shop(|n| {
        if let Some(draw) = mask.next() {
            assert_eq!(n, 10);
            return draw;
        }
        0
    });
    assert_eq!(run.shop().offers(), &[None, Some(ch), None, Some(ch), None]);
    assert_eq!(stock(run), original - 2);
    assert_eq!(run.buy_shop_offer(2), Err(PurchaseError::EmptyOffer));
    run.buy_shop_offer(1).unwrap();
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| panic!());
    assert_eq!(run.shop().offer(1), None);
    assert_eq!(run.shop().offer(2), Some(ShopOffer::SoldOut));
    assert_eq!(run.shop().offer(3), Some(ShopOffer::Character(ch)));
    run.auto_refresh_shop(|n| {
        assert_eq!(n, 10);
        0
    });
    assert_eq!(stock(run), original - 1);
    assert!((0..5).all(|i| run.shop().offer(i) == Some(ShopOffer::SoldOut)));
    run.refresh_shop(|n| n - 1);
    assert!(run.shop().offers().iter().all(Option::is_some));
}

#[test]
fn removing_shortage_restores_all_positions_on_the_next_deal() {
    let mut game = start(120, &affixes(&[1001, 4040], 4040));
    assert!(game.run().shop().offers().iter().all(Option::is_none));
    advance(&mut game);
    advance(&mut game);
    let choices =
        [260601, 200101, 100101].map(|id| run_core::route::InvestmentId::from_id(id).unwrap());
    game.take_investment(choices, 0, |_| 0).unwrap();
    assert_eq!(game.run().enemy_affixes(), Some([1001].as_slice()));
    assert!(game.run().shop().offers().iter().all(Option::is_some));
}

#[test]
fn shortage_in_the_fifth_slot_skips_even_a_guaranteed_miracle() {
    use run_core::{
        Unit,
        route::CompletedNode,
        shop::{AhaProduct, ShopOffer},
        traits::{MoonLordRules, TraitKind},
    };
    let mut opening = opening();
    let mut catalog =
        CharacterCatalog::new([3, 2, 1, 1, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [3, 5, 6, 8]);
    let moon = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 10]);
    for (index, (ch, _)) in opening.lineup.iter_mut().enumerate() {
        *ch = catalog.character_id(1 + (index / 2) as u8, index % 2);
    }
    opening.catalog = catalog.into();
    let mut selection = EnvironmentSelection::new(91, 2, [120, 101, 102]).unwrap();
    let (mut run, _) = selection
        .choose(action(0, 0), &opening, &affixes(&[4040], 4040), |_| 0)
        .unwrap();
    let mut rules = MoonLordRules::new(aha, elation, moon);
    rules.miracle_chance = 100;
    assert!(run.enable_moon_lord(rules));
    assert!(run.set_shop_progress(8, 0));
    let id = run.insert_unit(Unit {
        character: aha,
        stars: 1,
    });
    run.set_position(Position::Field(3), Some(id)).unwrap();
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert!(run.shop().miracle_ready());
    run.refresh_shop(|n| {
        assert_eq!(n, 10);
        0
    });
    assert_eq!(run.shop().offer(4), Some(ShopOffer::SoldOut));
    assert_eq!(
        run.buy_aha_offer(|_| panic!()),
        Err(PurchaseError::EmptyOffer)
    );
    assert!(run.shop().miracle_ready());
    let mut mask = [0, 0, 0, 0, 1].into_iter();
    run.refresh_shop(|_| mask.next().unwrap_or(0));
    assert!(matches!(
        run.shop().offer(4),
        Some(ShopOffer::Aha(AhaProduct::Miracle(_)))
    ));
}
