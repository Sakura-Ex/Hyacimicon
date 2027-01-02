use super::*;

#[test]
fn miracle_requires_fielded_aha_but_no_elation_tier() {
    let (mut run, rules) = setup_with_miracles(100);
    run.refresh_shop(|_| 0);
    let one = run.catalog().character_id(1, 0);
    let before = run.card_pool().unwrap().remaining(one);
    let body = crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 11 } else { 0 });
    let m = miracle(&run);
    assert_eq!((m.id(), m.price(), m.ascended()), (312, 0, false));
    assert_eq!(
        run.shop.offers(),
        &[Some(one), Some(one), Some(one), Some(one), None]
    );
    assert_eq!(run.card_pool().unwrap().remaining(one), before + 1);
    run.set_coins(0);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Miracle(m))
    );
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(
        run.board.bench()[0],
        Some(crate::board::BenchOccupant::Unit(body))
    );
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop.offers()[4], Some(one));
    assert_eq!(run.card_pool().unwrap().remaining(one), before);
}

#[test]
fn locked_miracle_keeps_its_price_until_the_next_draw() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    fight(&mut run);
    run.auto_refresh_shop(|n| if n == 57 { 1 } else { 0 });
    let m = miracle(&run);
    assert_eq!((m.id(), m.price()), (302, 2));
    run.set_shop_locked(true);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, 3);
    }
    assert_eq!(run.character_cost(rules.aha), 7);
    run.auto_refresh_shop(|_| panic!("locked"));
    run.set_coins(1);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.economy.coins(), 1);
    assert_eq!(miracle(&run), m);
    run.refresh_shop(|n| if n == 65 { 1 } else { 0 });
    let upgraded = miracle(&run);
    assert_eq!(
        (upgraded.id(), upgraded.price(), upgraded.ascended()),
        (402, 1, true)
    );
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Ok(AhaProduct::Miracle(upgraded))
    );
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop.offer(4), None);
}

#[test]
fn ascended_pool_skips_normal_only_furnace_and_includes_exclusives() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, 3);
    }
    fight(&mut run);
    for (index, id, price) in [(10, 411, 7), (11, 413, 0), (56, 458, 0), (64, 466, 30)] {
        run.refresh_shop(|n| if n == 65 { index } else { 0 });
        let m = miracle(&run);
        assert_eq!((m.id(), m.price()), (id, price));
    }
}

#[test]
fn miracle_chance_falls_back_to_the_fifth_character_on_a_miss() {
    let (mut run, rules) = setup_with_miracles(20);
    crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    fight(&mut run);
    run.refresh_shop(|n| if n == 100 { 19 } else { 0 });
    assert_eq!(miracle(&run).id(), 301);
    run.refresh_shop(|n| if n == 100 { 20 } else { 0 });
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
}

#[test]
fn color_miracles_replace_all_slots_and_charge_only_the_listed_price() {
    for (id, cost, balance) in [
        (303, 3, 100),
        (403, 3, 101),
        (342, 4, 99),
        (442, 4, 100),
        (341, 5, 97),
        (441, 5, 98),
    ] {
        let (mut run, rules) = setup_with_miracles(100);
        let ascended = id >= 400;
        if ascended {
            reach_five(&mut run, rules.aha);
            for i in 0..3 {
                let ch = run.catalog().character_id(1, i);
                crate::tests::place_unit(&mut run, Field(i + 1), ch, 3);
            }
        } else {
            crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
        }
        assert!(run.set_shop_progress(5, 0));
        let old = run.catalog().character_id(1, if ascended { 3 } else { 0 });
        let before = run.card_pool().unwrap().remaining(old);
        fight(&mut run);
        let size = if ascended { 65 } else { 57 };
        let pick = usize::from(id % 100 - 1 - u16::from(id > 412));
        run.refresh_shop(|n| if n == size { pick } else { 0 });
        assert_eq!(miracle(&run).id(), id);
        assert_eq!(run.card_pool().unwrap().remaining(old), before - 4);
        run.set_shop_locked(true);
        run.buy_aha_offer(|n| n - 1).unwrap();
        assert_eq!(run.economy.coins(), balance);
        assert!(!run.shop.locked());
        assert_eq!(run.card_pool().unwrap().remaining(old), before);
        let target = run.catalog().character_id(cost, usize::from(cost == 4));
        assert_eq!(run.shop.offers(), &[Some(target); 5]);
        assert_eq!(run.shop.offer(4), Some(ShopOffer::Character(target)));
        assert_eq!(
            run.card_pool().unwrap().remaining(target),
            run.card_pool().unwrap().capacity(target) - 5
        );
        run.refresh_shop(|_| 0);
        assert_eq!(
            run.card_pool().unwrap().remaining(target),
            run.card_pool().unwrap().capacity(target)
        );
    }
}

#[test]
fn gold_miracle_draws_five_cost_aha_and_keeps_free_rolls() {
    let (mut run, rules) = setup_with_miracles(100);
    reach_five(&mut run, rules.aha);
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 1 } else { 0 });
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 40 } else { 0 });
    run.set_coins(2);
    let old = run.shop.offers().to_vec();
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.shop.offers(), old);
    assert_eq!(miracle(&run).id(), 341);
    run.set_coins(3);
    run.buy_aha_offer(|n| n - 1).unwrap();
    assert_eq!(run.shop.offers(), &[Some(rules.aha); 5]);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 4);
    assert_eq!(run.free_shop_refreshes(), 2);
    assert_eq!(run.economy.coins(), 0);
}

#[test]
fn leaving_the_field_requires_another_battle_even_if_aha_returns_immediately() {
    use crate::route::{CompletedNode, NodeResult};
    let (mut run, rules) = setup_with_miracles(100);
    crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    run.refresh_shop(|_| 0);
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
    run.settle_node(CompletedNode::TeaBreak, 0);
    assert!(!run.shop.miracle_ready());
    run.settle_node(CompletedNode::Battle(NodeResult::Loss), 0);
    run.swap_positions(Field(0), Field(4)).unwrap();
    assert!(run.shop.miracle_ready());
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
    run.swap_positions(Field(4), Bench(0)).unwrap();
    assert!(!run.shop.miracle_ready());
    run.swap_positions(Bench(0), Field(0)).unwrap();
    run.refresh_shop(|_| 0);
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
    run.settle_node(CompletedNode::Supply, 0);
    assert!(!run.shop.miracle_ready());
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
}

#[test]
fn only_a_successful_miracle_purchase_spends_the_node_limit() {
    use crate::route::{CompletedNode, NodeResult};
    let (mut run, rules) = setup_with_miracles(100);
    crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    let mut route = crate::route::RouteProgress::default();
    route
        .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(miracle(&run).id(), 301);
    run.refresh_shop(|n| if n == 57 { 1 } else { 0 });
    run.set_coins(0);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert!(run.shop.miracle_ready());
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    assert!(!run.shop.miracle_ready());
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert!(matches!(run.shop.offer(4), Some(ShopOffer::Character(_))));
    run.settle_node(CompletedNode::Supply, 0);
    assert!(!run.shop.miracle_ready());
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    run.refresh_shop(|_| 0);
    assert_eq!(miracle(&run).id(), 301);
}
