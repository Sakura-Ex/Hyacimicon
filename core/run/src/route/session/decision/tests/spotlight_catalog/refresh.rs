use super::*;

// 保留 fb71bd99 的抽样下标，目录调整不能改变旧种子的选择。
#[test]
fn replay_order_and_weights_are_stable() {
    let expected = [
        100000, 100100, 100101, 100102, 100103, 100104, 100105, 100106, 100107, 100108, 100200,
        100201, 100202, 100203, 100204, 100205, 100206, 100207, 100301, 100302, 100303, 100304,
        100305, 100306, 100400, 100401, 100402, 100403, 100404, 100405, 100406, 100407, 100410,
        100600, 100900, 110101, 110201, 110301, 110302, 110303, 110901, 110902, 120101, 120201,
        120401, 120901, 120902, 130101, 130501, 100408, 120202, 100001, 100002, 110001, 100003,
        100004, 100409, 110002, 100411, 100208, 100209, 110202, 120102, 100414, 100415, 100307,
        100800, 100300, 110801, 100005, 100413, 100801, 100412, 110102, 100110, 100006, 100007,
        100008, 100109, 100111, 100112, 100705,
    ];
    let options = crate::spotlight::lights().collect::<Vec<_>>();
    assert_eq!(options.len(), expected.len());
    for ((option, weight), id) in options.into_iter().zip(expected) {
        assert_eq!((option.id, weight), (id, 1));
        assert_eq!(SpotlightOption::s2(id), Some(option));
    }
}

#[test]
fn catalog_numbers_and_difficulty() {
    let mut ids: Vec<_> = crate::spotlight::lights().map(|(o, _)| o).collect();
    assert_eq!(ids.len(), 82);
    ids.sort_by_key(|o| o.id);
    assert!(ids.windows(2).all(|w| w[0].id != w[1].id));
    for o in ids {
        assert!(o.implemented(), "{o:?}");
        assert_eq!(
            o.difficulty,
            match o.id {
                100003 | 100200 | 100406 | 100407 | 100411 | 110001 | 110002 | 110101 | 110201
                | 110202 | 110301 | 110302 | 110303 | 110901 | 110902 => 3,
                100105 | 120101 | 120102 | 120201 | 120202 | 120401 | 120901 | 120902 | 130501 => 5,
                130101 => 8,
                _ => 0,
            }
        );
    }
    assert_eq!(SpotlightOption::s2(99999), None);
}

#[test]
fn one_manual_refresh_advances_environment_investment_and_spotlight_once() {
    use crate::{
        effect::{Effect, EffectSource, RefreshGoal, Trigger},
        environment::{CountedRefreshes, EnvironmentId},
        route::InvestmentId,
    };
    let (mut game, [one, ..]) = setup();
    choose(&mut game, SpotlightMode::Boss, 100100, one);
    let run = &mut game.session.run;
    // 二手市场缩短到两次，用实际淘金客和刷新视界区分免费手刷和支付金币。
    run.bind_effects(
        EffectSource::Environment(EnvironmentId {
            season: 2,
            portal_id: 106,
        }),
        &[Effect::On(Trigger::ManualRefresh(RefreshGoal {
            scope: CountedRefreshes::AllManual,
            count: 2,
            gold: 0,
            projector: true,
            price_after: None,
        }))],
    );
    let mut route = RouteProgress {
        index: 2,
        stage: crate::route::RouteStage::InvestmentChoice,
        ..Default::default()
    };
    route.sync_version(run);
    route
        .grant_investment(run, InvestmentId::from_id(301601).unwrap(), |_| 0)
        .unwrap();
    assert!(run.set_shop_progress(8, 0));
    run.set_coins(0);
    let state = |run: &crate::RunState| {
        (
            run.effects.refreshes_until_reward(),
            run.economy.experience(),
            run.spotlights.history()[0].refresh_stacks,
            run.items
                .projector_uses(crate::items::ProjectorKind::Employee),
        )
    };
    run.auto_refresh_shop(|_| 0);
    assert_eq!(
        run.buy_shop_refresh(|_| panic!()),
        Err(crate::shop::PurchaseError::InsufficientCoins)
    );
    assert_eq!(state(run), (Some(2), 0, 0, 0));
    run.economy.grant_free_refreshes(1);
    run.preview_shop_refresh(2).unwrap();
    assert_eq!(state(run), (Some(2), 0, 0, 0));
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(state(run), (Some(1), 0, 1, 0));
    run.set_coins(2);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(state(run), (Some(0), 2, 2, 1));
    run.auto_refresh_shop(|_| 0);
    assert_eq!(state(run), (Some(0), 2, 2, 1));
}

#[test]
fn refresh_stacks_and_next_entry_credit_are_independent_of_retries() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100100, one);
    submit(&mut g, Action::Shop(ShopAction::Refresh));
    assert_eq!(bonus(&g, two).power, 1);
    let _ = start(&mut g);
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    submit(&mut g, win(retry.id, &mut vec![]));
    assert_eq!(g.session().run().free_shop_refreshes(), 1);
    assert_eq!(bonus(&g, two).power, 1);
    let coins = g.session().run().economy.coins();
    submit(&mut g, Action::Shop(ShopAction::Refresh));
    assert_eq!(g.session().run().economy.coins(), coins);
    assert_eq!(bonus(&g, two).power, 2);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert_eq!(bonus(&g, two).power, 0);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert_eq!(bonus(&g, two).power, 2);
}

#[test]
fn social_counts_only_manual_rolls_and_keeps_natural_matches() {
    let (mut g, [one, two, ..]) = setup_with_first(1);
    choose(&mut g, SpotlightMode::Boss, 100101, one);
    let r = &mut g.session.run;
    let first = r.unit(one).character;
    let second = r.unit(two).character;
    r.economy.grant_free_refreshes(1);
    r.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(r.spotlights.history()[0].progress, 1);
    r.auto_refresh_shop(|_| 0);
    assert_eq!(r.spotlights.history()[0].progress, 1);
    r.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(r.shop.offers(), &[Some(second)]);
    assert_eq!(r.spotlights.history()[0].progress, 0);
    r.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(r.shop.offers(), &[Some(first)]);
    let mut baseline = r.clone();
    baseline.refresh_shop(|n| n - 1);
    r.buy_shop_refresh(|n| n - 1).unwrap();
    assert_eq!(r.shop.offers(), baseline.shop.offers());
}

#[test]
fn advanced_refresh_preserves_half_points_and_one_credit() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100106, one);
    submit(&mut g, Action::Shop(ShopAction::Refresh));
    let b = bonus(&g, two);
    assert_eq!((b.power, b.power_basis_points), (1, 50));
    assert_eq!(b.saturating_add(b).power, 3);
    let battle = start(&mut g);
    submit(&mut g, win(battle.id, &mut vec![]));
    assert_eq!(g.session().run().free_shop_refreshes(), 1);
    submit(&mut g, Action::Shop(ShopAction::Refresh));
    assert_eq!(
        (bonus(&g, two).power, bonus(&g, two).power_basis_points),
        (3, 0)
    );
}
