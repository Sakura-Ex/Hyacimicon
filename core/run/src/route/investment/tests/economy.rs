use super::*;

#[test]
fn passive_income_tracks_the_same_aha_through_all_three_forms() {
    use crate::{
        Layout, Position,
        board::{CharacterCatalog, CharacterSpec},
        traits::{MoonLordRules, TraitKind},
    };
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 1, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[151112]).unwrap();
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [1]);
    let moon = catalog.define_trait(TraitKind::Faction, [1]);
    catalog.set_innate_traits(aha, [elation]);
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 1,
            offers: 0,
        },
        catalog.into(),
    );
    let mut rules = MoonLordRules::new(aha, elation, moon);
    rules.elation_required = 1;
    assert!(run.enable_moon_lord(rules));
    let id = crate::tests::place_unit(&mut run, Position::Bench(0), aha, 1);
    let mut route = RouteProgress {
        index: 2,
        stage: RouteStage::InvestmentChoice,
        ..Default::default()
    };
    route.sync_version(&run);
    route
        .grant_investment(&mut run, InvestmentId::from_id(300601).unwrap(), |_| 0)
        .unwrap();
    let check = |run: &mut RunState, role, expected| {
        assert!(run.set_shop_progress(5, 0));
        assert_eq!(run.character_form(aha).role.unwrap().number(), role);
        run.enter_investment_node(&mut |_| unreachable!());
        assert_eq!(run.economy.experience(), expected);
    };
    check(&mut run, 151112, 4);
    for _ in 0..4 {
        run.grant_reward_character(aha);
    }
    check(&mut run, 151122, 5);
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    check(&mut run, 151132, 7);
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    route.sync_version(&run);
    let mut game = crate::route::session::MatchSession::new(run, route).unwrap();
    let start = game.start_battle(|| 23).unwrap();
    let input = game.battle_input(start.id).unwrap();
    let member = &input.roster.members[0];
    assert_eq!((member.role.number(), member.cost.number()), (151132, 7));
    assert_eq!(member.unit, id);
}

#[test]
fn purchases_count_rebates_separately_from_owned_copies() {
    use crate::{Layout, Unit, items::ProjectorKind};
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 10,
            offers: 1,
        },
        crate::tests::catalog([0, 0, 0, 0, 1], 3),
    );
    let ch = run.catalog().character_id(5, 0);
    run.set_coins(30);
    pick(&mut run, 2, [101301, 100101, 100201]);
    pick(&mut run, 10, [101201, 101001, 100301]);
    for _ in 0..5 {
        run.grant_reward_unit(Unit {
            character: ch,
            stars: 1,
        });
    }
    for _ in 0..3 {
        run.set_offer(0, Some(ch));
        run.buy_shop_offer(0).unwrap();
    }
    assert_eq!(run.economy.coins(), 18);
    assert_eq!(run.items.projector_uses(ProjectorKind::Perfect), 1);
    run.grant_reward_character(ch);
    assert_eq!(run.items.projector_uses(ProjectorKind::Perfect), 1);
}

#[test]
fn temporary_limits_preserve_reserves_and_expire_after_three_nodes() {
    use crate::{
        Layout, Unit,
        items::{EquipmentCatalog, ReforgePool},
        shop::PurchaseError,
    };
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 5,
            offers: 1,
        },
        crate::tests::fixtures(),
    )
    .with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![1, 2, 3], vec![], vec![], vec![], [10, 11]),
            Default::default(),
        )
        .into(),
    );
    for n in 0..4 {
        run.grant_reward_unit(Unit {
            character: run.catalog().character_id(1, n),
            stars: 1,
        });
    }
    pick(&mut run, 2, [101901, 102001, 101601]);
    assert_eq!(run.board.bench().len(), 3);
    assert!(run.has_overflow_occupants());
    let mut route = pick(&mut run, 2, [102001, 101601, 101401]);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::ShopBlocked));
    assert_eq!(
        run.buy_shop_refresh(|_| panic!()),
        Err(PurchaseError::ShopBlocked)
    );
    for _ in 0..3 {
        route.advance(&mut run, |_| 0);
    }
    assert!(run.effects.shop_actions_blocked());
    route.advance(&mut run, |_| 0);
    assert!(!run.effects.shop_actions_blocked());
    assert_eq!(
        (
            run.board.bench().len(),
            run.units().count(),
            run.items.equipment().len(),
            run.economy.coins()
        ),
        (5, 4, 3, 20)
    );
}

#[test]
fn market_counts_deals_and_fund_pays_once_on_level_crossing() {
    use crate::{Layout, shop::CardPool};
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 4,
            offers: 3,
        },
        CardPool::new(crate::tests::catalog([4, 0, 4, 0, 0], 3)),
    );
    pick(&mut run, 2, [101701, 101601, 101401]);
    pick(&mut run, 10, [102201, 101501, 101602]);
    for cost in [3, 1, 1, 3] {
        assert!(
            run.shop
                .offers()
                .iter()
                .all(|ch| run.character_cost(ch.unwrap()) == cost)
        );
        run.buy_shop_refresh(|_| 0).unwrap();
    }
    assert_eq!(run.free_shop_refreshes(), 1);
    run.add_shop_xp(u32::MAX);
    run.add_shop_xp(5);
    assert_eq!(run.economy.coins(), 36);
}

#[test]
fn spending_and_entry_rewards_follow_node_transitions() {
    let mut run = state();
    run.set_coins(10);
    run.buy_shop_xp_at(1).unwrap();
    run.set_coins(10);
    let mut route = RouteProgress {
        index: 1,
        ..RouteProgress::default()
    };
    route.advance(&mut run, |_| 0);
    let options = [100501, 100101, 100201].map(|id| InvestmentId::from_id(id).unwrap());
    route.take_investment(&mut run, options, 0, |_| 0).unwrap();
    assert_eq!(run.free_shop_refreshes(), 0);
    run.buy_shop_xp_at(0).unwrap();
    route.advance(&mut run, |_| 0);
    assert_eq!(run.free_shop_refreshes(), 2);
    let mut route = pick(&mut run, 10, [100102, 100301, 100601]);
    route.index = 14;
    route.advance(&mut run, |_| 0);
    assert_eq!(run.economy.coins(), 21);
    assert_eq!(route.current().kind, NodeKind::Boss);
}

#[test]
fn purchase_requires_payment_before_rebate_and_consumes_rewards_once() {
    use crate::{effect::Trigger, shop::PurchaseError};
    let mut run = state();
    let ch = run.catalog().character_id(1, 0);
    run.bind_effects(
        InvestmentId::from_id(101201).unwrap().into(),
        &[crate::effect::Effect::On(Trigger::PurchaseRebate {
            cost: 1,
            every: 2,
            gold: 3,
        })],
    );
    run.set_coins(1);
    run.set_offer(0, Some(ch));
    run.buy_shop_offer(0).unwrap();
    run.bind_effects(
        InvestmentId::from_id(200201).unwrap().into(),
        &[crate::effect::Effect::On(Trigger::FirstPurchaseXp([1; 5]))],
    );
    run.set_offer(0, Some(ch));
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.shop.offers()[0], Some(ch));
    assert_eq!(run.effects.purchase_rewards(1, 1), (3, 1));
    run.set_coins(u32::MAX);
    run.buy_shop_offer(0).unwrap();
    assert_eq!(run.economy.coins(), u32::MAX);
    assert_eq!(run.effects.purchase_rewards(1, 1), (0, 0));
}

#[test]
fn branches_keep_purchase_counters_and_new_subscriptions_independent() {
    let mut first = state();
    pick(&mut first, 10, [101201, 100301, 101501]);
    first.pay_for_units(5, 2, 0).unwrap();
    let mut second = first.clone();
    pick(&mut second, 17, [101202, 101001, 100403]);
    second.pay_for_units(5, 1, 0).unwrap();
    assert_eq!((first.economy.coins(), second.economy.coins()), (0, 9));
    first.pay_for_units(5, 4, 0).unwrap();
    second.pay_for_units(5, 2, 0).unwrap();
    assert_eq!((first.economy.coins(), second.economy.coins()), (6, 12));
    assert_eq!(
        (first.investments().len(), second.investments().len()),
        (1, 2)
    );
}

#[test]
fn shop_star_rolls_reserve_and_return_extra_copies_once() {
    use crate::{Layout, shop::CardPool};
    let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 0, 0], 3));
    let ch = pool.character_id(1, 0);
    let stock = pool.remaining(ch);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 2,
            offers: 1,
        },
        pool,
    );
    pick(&mut run, 2, [200801, 100101, 100201]);
    assert_eq!(run.shop.unit(0).unwrap().stars, 2);
    assert_eq!(run.card_pool().unwrap().remaining(ch), stock - 3);
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| panic!());
    run.refresh_shop(|n| n - 1);
    run.set_offer(0, None);
    assert_eq!(run.card_pool().unwrap().remaining(ch), stock);
}

#[test]
fn timed_refresh_stops_after_seven_and_failed_purchases_keep_promotion() {
    use crate::{Layout, route::session::MatchSession, shop::CardPool};
    let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 1, 0], 3));
    let four = pool.character_id(4, 0);
    let stock = pool.remaining(four);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 2,
            offers: 1,
        },
        pool,
    );
    pick(&mut run, 17, [202201, 100301, 100403]);
    run.set_offer(0, Some(four));
    run.set_coins(0);
    assert!(run.buy_shop_offer(0).is_err());
    run.set_coins(4);
    let unit = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(unit).stars, 2);
    assert_eq!(run.card_pool().unwrap().remaining(four), stock - 3);
    run.sell_unit(unit);
    assert_eq!(run.card_pool().unwrap().remaining(four), stock);
    let mut route = pick(&mut run, 2, [201901, 100101, 100201]);
    route.index = 7;
    let mut session = MatchSession::new(run, route).unwrap();
    assert_eq!(session.advance_preparation_time(3999, |_| panic!()), Ok(0));
    assert_eq!(session.advance_preparation_time(1, |_| 0), Ok(1));
    assert_eq!(session.advance_preparation_time(u32::MAX, |_| 0), Ok(6));
    assert_eq!(session.advance_preparation_time(4000, |_| panic!()), Ok(0));
}

#[test]
fn interest_caps_and_health_payments_follow_the_active_contracts() {
    use crate::{
        Health,
        route::{CompletedNode, NodeResult},
        shop::BuyXpError,
        transaction::ShopXpPrice,
    };
    let mut run = state();
    let win = CompletedNode::Battle(NodeResult::Win);
    run.set_coins(80);
    let mut route = pick(&mut run, 2, [300101, 100101, 100201]);
    assert_eq!(
        (
            run.economy.coins(),
            run.preview_node(win, 120).gold.interest
        ),
        (90, 9)
    );
    run.buy_shop_xp_at(1).unwrap();
    route.advance(&mut run, |_| 0);
    assert_eq!(run.economy.coins(), 89);
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.economy.coins(), 98);
    pick(&mut run, 2, [300801, 100101, 100201]);
    assert_eq!(run.effects.interest_for(120), 10);
    pick(&mut run, 2, [300901, 100101, 100201]);
    assert_eq!(run.preview_node(win, 120).gold.interest, 0);
    pick(&mut run, 2, [301801, 100101, 100201]);
    run.set_health_bonuses(false, true);
    assert!(run.set_shop_progress(5, 0));
    let coins = run.economy.coins();
    assert_eq!(run.shop_xp_price(), ShopXpPrice::Health(6));
    for current in [1, 5, 6] {
        run.set_health(Health {
            current,
            maximum: 100,
        });
        assert_eq!(
            run.buy_shop_xp_with(|_| panic!()),
            Err(BuyXpError::InsufficientHealth)
        );
        assert_eq!(run.buy_shop_xp_at(0), Err(BuyXpError::InsufficientHealth));
        assert_eq!(
            (run.economy.coins(), run.health().current),
            (coins, current)
        );
        assert_eq!((run.economy.level(), run.economy.experience()), (5, 0));
        assert!(run.insurance_available());
        assert!(!run.effects.has_pending_shop_rewards());
    }
    run.set_health(Health {
        current: 7,
        maximum: 100,
    });
    assert_eq!(run.buy_shop_xp_with(|_| panic!()), Ok((5, 4)));
    assert_eq!((run.economy.coins(), run.health().current), (coins, 1));
    assert!(run.insurance_available());
    assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientHealth));
    run.settle_node(CompletedNode::Boss(NodeResult::Win), coins);
    assert_eq!(run.health().current, 51);
}

#[test]
fn paid_refresh_levels_once_and_redeals_before_stealing_and_promoting() {
    use crate::{
        Layout,
        shop::{CardPool, SHOP_REFRESH_PRICE},
        transaction::ShopXpPrice,
    };
    let pool = CardPool::new(crate::tests::catalog([3, 2, 1, 5, 1], 3));
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 9,
            offers: 5,
        },
        pool,
    );
    pick(&mut run, 2, [301401, 100101, 100201]);
    assert_eq!(run.economy.coins(), 3);
    for (i, ch) in run.shop.offers().iter().enumerate() {
        assert_eq!(run.character_cost(ch.unwrap()), 4);
        assert!(!run.shop.offers()[..i].contains(ch));
    }
    for id in [301101, 300201, 301601] {
        pick(&mut run, 2, [id, 100101, 100201]);
    }
    let mut levels = run.clone();
    levels.set_shop_progress(3, 0);
    assert_eq!(levels.add_shop_xp(10), (5, 0));
    levels.resolve_shop_rewards(|n| n - 1);
    for cost in [3, 4] {
        assert!(
            levels
                .units()
                .any(|(_, u)| levels.character_cost(u.character) == cost)
        );
    }
    run.set_shop_progress(3, 2);
    run.set_coins(12);
    run.economy.grant_free_refreshes(1);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(
        (
            run.economy.level(),
            run.economy.experience(),
            run.economy.coins()
        ),
        (3, 2, 12)
    );
    let preview = run.preview_shop_refresh(SHOP_REFRESH_PRICE).unwrap();
    assert_eq!(
        (preview.balance, preview.interest, preview.shop_xp),
        (11, 1, 2)
    );
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(
        (run.economy.coins(), run.economy.level()),
        (preview.balance, 4)
    );
    assert!(!run.effects.has_pending_shop_rewards());
    assert_eq!(run.units().map(|(_, unit)| unit.copies()).sum::<u32>(), 6);
    assert_eq!(
        run.shop.offers().iter().filter(|ch| ch.is_none()).count(),
        3
    );
    let mut route = pick(&mut run, 10, [301301, 100301, 100102]);
    assert_eq!(run.shop_xp_price(), ShopXpPrice::Coins(3));
    let one = run.shop.unit(0).unwrap().character;
    let two = run.catalog().character_id(2, 0);
    let old = run.card_pool().unwrap().remaining(one);
    let next = run.card_pool().unwrap().remaining(two);
    run.buy_shop_xp_with(|_| 0).unwrap();
    assert_eq!(run.shop.offers()[0], Some(two));
    let pool = run.card_pool().unwrap();
    assert_eq!(
        (pool.remaining(one), pool.remaining(two)),
        (old + 1, next - 1)
    );
    crate::tests::place_front(&mut run);
    let before = run.economy.coins();
    run.add_shop_xp(u32::MAX);
    assert_eq!(run.economy.coins(), before + 6);
    assert!(run.effects.has_pending_shop_rewards());
    assert_eq!(
        route.start_battle(&run),
        Err(crate::route::StartBattleError::PendingShopRewards)
    );
    let coins = run.economy.coins();
    let pending = Err(crate::shop::PurchaseError::PendingShopRewards);
    assert_eq!(run.buy_shop_offer_with(0, |_| unreachable!()), pending);
    assert_eq!(run.buy_shop_refresh(|_| unreachable!()), pending);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(crate::shop::PurchaseError::PendingShopRewards)
    );
    assert_eq!(
        run.buy_shop_xp(),
        Err(crate::shop::BuyXpError::PendingShopRewards)
    );
    assert_eq!(run.economy.coins(), coins);
    run.resolve_shop_rewards(|_| 0);
    assert!(!run.effects.has_pending_shop_rewards());
}

#[test]
fn refresh_and_projector_expiry_use_separate_clocks() {
    use crate::{Layout, route::session::MatchSession, shop::CardPool};
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 2,
            offers: 1,
        },
        CardPool::new(crate::tests::fixtures()),
    );
    pick(&mut run, 2, [300401, 100101, 100201]);
    assert_eq!(run.free_shop_refreshes(), 1);
    pick(&mut run, 10, [301701, 100301, 100102]);
    let mut route = pick(&mut run, 17, [301901, 100301, 100403]);
    assert_eq!(
        run.items
            .projector_uses(crate::items::ProjectorKind::Employee),
        8
    );
    assert_eq!(run.free_shop_refreshes(), 10002);
    route.advance(&mut run, |_| 0);
    assert_eq!(route.stage(), RouteStage::SupplyChoice);
    assert_eq!(
        run.items
            .projector_uses(crate::items::ProjectorKind::Employee),
        8
    );
    route.complete_supply(&mut run, |_| 0).unwrap();
    assert_eq!(
        run.items
            .projector_uses(crate::items::ProjectorKind::Employee),
        0
    );
    let mut session = MatchSession::new(run, route).unwrap();
    session
        .advance_preparation_time(49999, |_| panic!())
        .unwrap();
    assert_eq!(session.run().effects.refresh_time_left(), Some(1));
    session.advance_preparation_time(1, |_| panic!()).unwrap();
    assert_eq!(session.run().free_shop_refreshes(), 0);
    session
        .preparation()
        .unwrap()
        .economy
        .grant_free_refreshes(1);
    session
        .advance_preparation_time(50000, |_| panic!())
        .unwrap();
    assert_eq!(session.run().free_shop_refreshes(), 1);
}

#[test]
fn each_cost_promotes_and_excludes_only_the_first_successful_purchase() {
    let mut run = investment_run();
    pick(&mut run, 10, [303901, 100102, 100301]);
    assert_eq!(run.economy.coins(), 105);
    for cost in 1..=5 {
        let first = run.catalog().character_id(cost, 1);
        let second = run.catalog().character_id(cost, 2);
        run.set_offer(0, Some(first));
        run.set_coins(0);
        assert!(run.buy_shop_offer(0).is_err());
        run.set_coins(100);
        let unit = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(unit).stars, 2);
        run.sell_unit(unit);
        let pool = run.card_pool().unwrap();
        assert!(pool.remaining(first) > 0);
        assert_eq!(pool.drawable(first), 0);
        run.set_offer(0, Some(second));
        let unit = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(unit).stars, 1);
        run.sell_unit(unit);
        assert!(run.card_pool().unwrap().drawable(second) > 0);
        assert!(run.recruitable(cost, 1).any(|ch| ch == first));
    }
}
