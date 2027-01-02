use super::*;
use run_core::{
    Unit,
    environment::{TwoStarTrial, TwoStarTrials},
};

fn trials(schedule: &[(u64, usize)]) -> EnvironmentInputs {
    EnvironmentInputs {
        two_star_trials: Some(TwoStarTrials::new(
            schedule
                .iter()
                .map(|&(deal, slot)| TwoStarTrial { deal, slot }),
        )),
        blue_ocean_result: Some(121),
        ..Default::default()
    }
}

fn open(lineup: &StandardOpening, schedule: &[(u64, usize)]) -> MatchSession {
    let mut choice = EnvironmentSelection::new(91, 2, [121, 113, 150]).unwrap();
    let (run, route) = choice
        .choose(action(0, 0), lineup, &trials(schedule), |_| 0)
        .unwrap();
    MatchSession::new(run, route).unwrap()
}

fn all_tiers() -> StandardOpening {
    let mut start = opening();
    start.catalog =
        CharacterCatalog::new([3, 2, 1, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]))
            .into();
    start
}

#[test]
fn opportunities_follow_real_deals_and_reservations_survive_lock_and_retry() {
    let input = trials(&[(1, 0), (1, 3), (2, 4), (3, 1)]);
    let mut choice = EnvironmentSelection::new(91, 2, [121, 113, 150]).unwrap();
    let mut calls = vec![];
    let (run, route) = choice
        .choose(action(0, 1), &opening(), &input, |n| {
            calls.push(n);
            0
        })
        .unwrap();
    assert_eq!(calls, [100, 88, 100, 85, 100, 84, 100, 83, 100, 80]);
    assert_eq!(run.environment().map(|env| env.selected), Some(id(113)));
    assert_eq!(run.environment().map(|env| env.id), Some(id(121)));
    let mut game = MatchSession::new(run, route).unwrap();
    let a = game.run().shop().offers()[0].unwrap();
    let run = game.preparation().unwrap();
    assert_eq!(run.card_pool().unwrap().remaining(a), 20);
    assert_eq!(
        run.environment().and_then(|env| env.two_star_deals()),
        Some(1)
    );
    assert_eq!(
        run.shop().unit(0),
        Some(Unit {
            character: a,
            stars: 2
        })
    );
    assert_eq!(run.shop_unit_price(0), Some(3));
    assert_eq!(run.shop_unit_price(1), Some(1));
    assert_eq!(run.shop_unit_price(5), None);
    run.set_shop_locked(true);
    run.set_coins(1);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(
        run.buy_shop_refresh(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert!(run.shop().locked());
    let old = game.start_battle(|| 1).unwrap();
    let retry = game.restart_battle().unwrap();
    assert_eq!(
        game.finish_battle(
            old.id,
            NodeResult::Win,
            100.,
            &mut vec![],
            |_| unreachable!()
        ),
        Err(FinishNodeError::StaleAttempt)
    );
    game.finish_battle(
        retry.id,
        NodeResult::Win,
        100.,
        &mut vec![],
        |_| unreachable!(),
    )
    .unwrap();
    assert_eq!(game.run().shop().unit(3).unwrap().stars, 2);
    assert_eq!(game.run().card_pool().unwrap().remaining(a), 20);
    assert_eq!(
        game.run()
            .environment()
            .and_then(|env| env.two_star_deals()),
        Some(1)
    );
    let mut fork = game.clone();
    let run = game.preparation().unwrap();
    run.set_coins(20);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(
        run.environment().and_then(|env| env.two_star_deals()),
        Some(2)
    );
    assert_eq!(run.shop().unit(4).unwrap().stars, 2);
    assert_eq!(run.shop().unit(0).unwrap().stars, 1);
    assert_eq!(run.card_pool().unwrap().remaining(a), 22);
    assert_eq!(run.economy().coins(), 18);
    let mut resumed = MatchSession::new(run.clone(), game.route().clone()).unwrap();
    advance(&mut resumed);
    assert_eq!(
        resumed
            .run()
            .environment()
            .and_then(|env| env.two_star_deals()),
        Some(2)
    );
    advance(&mut resumed);
    assert_eq!(
        resumed
            .run()
            .environment()
            .and_then(|env| env.two_star_deals()),
        Some(3)
    );
    assert_eq!(resumed.run().shop().unit(1).unwrap().stars, 2);
    let untouched = fork.preparation().unwrap();
    assert_eq!(
        untouched.environment().and_then(|env| env.two_star_deals()),
        Some(1)
    );
    untouched.set_offer(0, Some(a));
    assert_eq!(untouched.shop().unit(0).unwrap().stars, 1);
    assert_eq!(untouched.card_pool().unwrap().remaining(a), 22);
    untouched.set_offer(0, None);
    assert_eq!(untouched.card_pool().unwrap().remaining(a), 23);
    untouched.set_offer(0, Some(a));
    assert_eq!(untouched.shop().unit(0).unwrap().stars, 1);
    assert_eq!(untouched.card_pool().unwrap().remaining(a), 22);
}

#[test]
fn full_bench_buys_only_same_star_copies_and_requires_the_whole_price() {
    let mut lineup = opening();
    lineup.layout.bench = 2;
    lineup.layout.offers = 4;
    let mut game = open(&lineup, &[(1, 0), (1, 2), (1, 3)]);
    let run = game.preparation().unwrap();
    let a = run.shop().offers()[0].unwrap();
    let held = run.buy_shop_offer(0).unwrap();
    assert!(run.board().bench().iter().all(Option::is_some));
    assert_eq!(run.unit(held).stars, 2);
    run.set_coins(5);
    assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::BenchFull));
    assert_eq!(run.buy_shop_offer(3), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.shop_unit_price(1), Some(1));
    assert_eq!(run.shop_unit_price(2), Some(3));
    assert_eq!(run.shop_unit_price(3), Some(3));
    assert_eq!(run.economy().coins(), 5);
    assert_eq!(run.card_pool().unwrap().remaining(a), 19);
    run.set_coins(6);
    assert_eq!(run.buy_shop_offer(3), Ok(held));
    assert_eq!(run.unit(held).stars, 3);
    assert_eq!(run.economy().coins(), 0);
    assert_eq!(run.shop_unit_price(1), Some(1));
    assert_eq!(run.shop().unit(2), None);
    assert_eq!(run.shop().unit(3), None);
    assert_eq!(run.card_pool().unwrap().drawable(a), 0);
    assert_eq!(run.sell_unit(held), 9);
    assert_eq!(run.card_pool().unwrap().remaining(a), 28);
    assert_eq!(run.card_pool().unwrap().drawable(a), 28);
}

#[test]
fn two_star_full_bench_promotion_retains_the_field_holder_and_activates_imbibitor() {
    let mut lineup = opening();
    lineup.layout.bench = 2;
    lineup.layout.offers = 3;
    let mut catalog =
        CharacterCatalog::new([3, 2, 1, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let traits =
        std::array::from_fn(|_| catalog.define_trait(run_core::traits::TraitKind::Style, [1]));
    lineup.catalog = catalog.into();
    let mut game = open(&lineup, &[(1, 0), (1, 1), (1, 2)]);
    let run = game.preparation().unwrap();
    let a = run.shop().offers()[0].unwrap();
    let other = run.board().field()[0].unwrap();
    run.sell_unit(other);
    run.set_coins(9);
    let front = run.buy_shop_offer(0).unwrap();
    assert!(run.enable_imbibitor(a, traits));
    game.reposition(Position::Bench(1), Position::Field(0))
        .unwrap();
    let run = game.preparation().unwrap();
    assert!(run.choose_imbibitor_trait(traits[0]));
    let bench = run.buy_shop_offer(1).unwrap();
    assert_eq!(run.imbibitor_traits(), &traits[..1]);
    assert_eq!(run.buy_shop_offer(2), Ok(front));
    assert_eq!(run.imbibitor_traits(), traits);
    assert_eq!(run.unit(front).stars, 3);
    assert!(run.units().all(|(id, _)| id != bench));
    assert_eq!(run.sell_unit(front), 9);
    assert_eq!(run.card_pool().unwrap().remaining(a), 30);
}

#[test]
fn two_copies_left_cannot_become_a_two_star_offer_or_borrow_stock() {
    let mut lineup = all_tiers();
    lineup.layout.offers = 4;
    let mut game = open(&lineup, &[(2, 0), (2, 1), (2, 2), (2, 3)]);
    let run = game.preparation().unwrap();
    assert!(run.set_shop_progress(7, 0));
    let five = run.catalog().character_id(5, 0);
    let extra = run.insert_unit(Unit {
        character: five,
        stars: 1,
    });
    let mut bounds = Vec::new();
    run.buy_shop_refresh_at(0, |n| {
        bounds.push(n);
        if n == 100 { 99 } else { 0 }
    })
    .unwrap();
    assert_eq!(bounds, [100, 8, 100, 5, 100, 2, 100, 1]);
    assert_eq!(
        [0, 1, 2, 3].map(|i| run.shop().unit(i).unwrap().stars),
        [2, 2, 1, 1]
    );
    assert_eq!(run.card_pool().unwrap().remaining(five), 0);
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.card_pool().unwrap().remaining(five), 8);
    run.remove_unit(extra);
    assert_eq!(run.card_pool().unwrap().remaining(five), 9);
}

#[test]
fn invalid_trials_preserve_the_choice_and_an_explicit_empty_list_keeps_one_star_offers() {
    use EnvironmentError::*;
    let mut choice = EnvironmentSelection::new(91, 2, [121, 113, 120]).unwrap();
    let before = *choice.options().unwrap();
    let mut reject = |input: &EnvironmentInputs, expected| {
        assert_eq!(
            choice
                .choose(action(0, 0), &opening(), input, |_| unreachable!())
                .unwrap_err(),
            expected
        );
        assert_eq!(choice.options(), Some(&before));
        assert_eq!(choice.revision(), 0);
    };
    reject(&Default::default(), Missing(RequiredInput::TwoStarTrials));
    for &(deal, slot) in &[(0, 0), (1, 5), (2, 2), (2, 0), (1, 1)] {
        reject(
            &trials(&[(2, 2), (deal, slot)]),
            Replay(ReplayError::TwoStarTrial(TwoStarTrial { deal, slot })),
        );
    }
    let (run, _) = choice
        .choose(action(0, 0), &opening(), &trials(&[]), |_| 0)
        .unwrap();
    let control = start(120, &trials(&[(1, 0)]));
    assert_eq!(
        control
            .run()
            .environment()
            .and_then(|env| env.two_star_deals()),
        None
    );
    assert_eq!(control.run().shop().offers(), run.shop().offers());
    for i in 0..run.shop().offers().len() {
        assert_eq!(run.shop().unit(i), control.run().shop().unit(i));
        assert_eq!(run.shop_unit_price(i), Some(1));
    }
}

#[test]
fn future_trial_positions_are_absent_from_diagnostics_until_the_deal() {
    let a = trials(&[(1, 0)]);
    let b = trials(&[(1, 0), (2, 4), (123456, 1)]);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    let mut first = start(121, &a);
    let mut second = start(121, &b);
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
    for game in [&mut first, &mut second] {
        game.preparation()
            .unwrap()
            .buy_shop_refresh_at(0, |_| 0)
            .unwrap();
    }
    assert_eq!(first.run().shop_unit_price(4), Some(1));
    assert_eq!(second.run().shop_unit_price(4), Some(3));
}

#[test]
fn buying_the_third_one_star_can_merge_with_two_previously_bought_two_stars() {
    let mut game = open(&opening(), &[(1, 0), (1, 2)]);
    let run = game.preparation().unwrap();
    let character = run.shop().offers()[0].unwrap();
    let front = run.board().field()[0].unwrap();
    run.set_coins(8);
    for slot in [0, 2, 1] {
        run.buy_shop_offer(slot).unwrap();
    }
    assert_eq!(run.unit(front).stars, 1);
    assert_eq!(run.buy_shop_offer(3), Ok(front));
    assert_eq!(run.unit(front).stars, 3);
    assert_eq!(run.card_pool().unwrap().drawable(character), 0);
    run.set_offer(4, None);
    assert_eq!(run.sell_unit(front), 9);
    assert_eq!(run.card_pool().unwrap().remaining(character), 30);
}
