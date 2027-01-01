use super::*;
use crate::{Position, Unit, shop::AhaShopWeights};

fn green(run: &mut RunState, id: u16, below: impl FnMut(usize) -> usize) {
    let product = offer(run, id);
    run.shop.miracle_ready = true;
    assert_eq!(run.buy_aha_offer(below), Ok(product));
    assert!(!run.shop.miracle_ready());
}

#[test]
fn green_locks_purchases_and_returns_unsold_copies() {
    let mut run = setup(0, 5);
    let ch = run.catalog().character_id(1, 0);
    let stock = |run: &RunState| run.card_pool().unwrap().remaining(ch);
    run.set_offer(0, Some(ch));
    run.set_shop_locked(true);
    run.economy.grant_free_refreshes(1);
    run.set_coins(0);
    let product = offer(&mut run, 307);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.shop.offer(4), Some(ShopOffer::Aha(product)));
    assert_eq!(stock(&run), 29);
    assert!(run.shop.locked());
    run.set_coins(4);
    green(&mut run, 307, |_| 0);
    assert_eq!(run.economy.coins(), 3);
    assert_eq!(stock(&run), 15);
    assert!(!run.shop.locked());
    assert_eq!(run.free_shop_refreshes(), 1);
    let two = Unit {
        character: ch,
        stars: 2,
    };
    for i in 0..5 {
        assert_eq!(run.shop.unit(i), Some(two));
        assert_eq!(run.shop_unit_price(i), Some(3));
    }
    let id = run.buy_shop_offer(3).unwrap();
    assert_eq!(*run.unit(id), two);
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop_unit_price(3), None);
    assert_eq!(stock(&run), 15);
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| unreachable!());
    assert_eq!(run.shop.unit(0), Some(two));
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(stock(&run), 22);
    assert_eq!(run.shop.unit(0).unwrap().stars, 1);
    assert_eq!(run.sell_unit(id), 3);
    assert_eq!(stock(&run), 25);

    let mut blocked = setup(0, 5);
    blocked.bind_effects(
        crate::effect::EffectSource::Advantage(1),
        &[crate::effect::Effect::Replace(
            crate::effect::Replacement::ShopLock { nodes: 3, gold: 20 },
        )],
    );
    green(&mut blocked, 407, |_| 0);
    assert_eq!(blocked.shop.unit(4).map(|u| u.stars), Some(2));
    assert_eq!(
        blocked.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::EmptyOffer)
    );
}

#[test]
fn full_bench_buys_the_minimum_matching_two_star_offers() {
    for existing in [1, 2] {
        let mut run = setup(0, 5);
        let ch = run.catalog().character_id(1, 0);
        let two = Unit {
            character: ch,
            stars: 2,
        };
        let kept = run.insert_unit(two);
        run.set_position(Position::Field(0), Some(kept)).unwrap();
        if existing == 2 {
            run.grant_reward_unit(two);
        } else {
            run.grant_reward_character(ch);
        }
        green(&mut run, 407, |_| 0);
        assert_eq!(run.economy.coins(), 10);
        let price = (3 - existing) * 3;
        run.set_coins(price - 1);
        assert_eq!(run.buy_shop_offer(4), Err(PurchaseError::InsufficientCoins));
        assert_eq!(run.economy.coins(), price - 1);
        assert_eq!(run.shop.offers(), &[Some(ch); 5]);
        assert_eq!(run.unit(kept).stars, 2);
        run.set_coins(price);
        assert_eq!(run.buy_shop_offer(4), Ok(kept));
        assert_eq!(run.unit(kept).stars, 3);
        assert_eq!(run.economy.coins(), 0);
        assert_eq!(
            run.shop.offers().iter().flatten().count(),
            (2 + existing) as usize
        );
        assert_eq!(run.shop.unit(4), None);
        assert_eq!(run.card_pool().unwrap().drawable(ch), 0);
        run.refresh_shop(|_| 0);
        assert!(!run.shop.offers().contains(&Some(ch)));
        assert_eq!(run.sell_unit(kept), 9);
        assert_eq!(
            run.card_pool().unwrap().remaining(ch),
            if existing == 1 { 29 } else { 30 }
        );
    }
}

#[test]
fn green_preserves_aha_prop_and_cannot_merge_one_star_materials() {
    let mut run = setup(5, 5);
    let weights = AhaShopWeights {
        basic_box: 1,
        ..Default::default()
    };
    run.set_aha_shop_weights(weights, weights);
    let ch = run.catalog().character_id(1, 0);
    run.grant_reward_character(ch);
    green(&mut run, 407, |_| 0);
    assert_eq!(
        run.shop.offer(4),
        Some(ShopOffer::Aha(AhaProduct::BasicBox))
    );
    assert_eq!(run.shop.unit(4), None);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::BenchFull));
    assert_eq!(run.economy.coins(), 10);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 16);
}

#[test]
fn negative_stock_is_repaid_by_refresh_and_sale() {
    let (mut run, _) = reward_run();
    let ch = run.catalog().character_id(5, 1);
    green(&mut run, 407, |n| n - 1);
    assert_eq!(run.shop.offers(), &[Some(ch); 5]);
    assert_eq!(run.shop_unit_price(0), Some(15));
    let id = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.economy.coins(), 85);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 0);
    run.refresh_shop(|_| 0);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 6);
    assert_eq!(run.sell_unit(id), 14);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 9);
}

#[test]
fn rewriting_a_slot_as_one_star_returns_two_and_prevents_a_mixed_purchase() {
    let mut run = setup(0, 5);
    let ch = run.catalog().character_id(1, 0);
    run.grant_reward_unit(Unit {
        character: ch,
        stars: 2,
    });
    green(&mut run, 407, |_| 0);
    for i in 1..5 {
        run.set_offer(i, Some(ch));
    }
    assert_eq!(run.card_pool().unwrap().remaining(ch), 20);
    assert_eq!(run.shop_unit_price(1), Some(1));
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::BenchFull));
    run.set_offer(0, None);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 23);
    run.refresh_shop(|n| n - 1);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 27);
}

#[test]
fn moon_lord_uses_power_until_seven_cost_then_can_buy_two_stars() {
    let (mut run, rules) = reward_run();
    let aha = rules.aha;
    green(&mut run, 307, |n| if n == 70 { 5 } else { 0 });
    assert_eq!(
        run.shop.unit(0),
        Some(Unit {
            character: aha,
            stars: 1
        })
    );
    let body = run.board.field()[0].unwrap();
    assert_eq!(run.buy_shop_offer(0), Ok(body));
    assert_eq!(run.traits.moon_lord_progress().unwrap().power, 2);

    let mut run = aha_transform::ascended();
    assert!(run.set_shop_progress(10, 0));
    let aha = run.traits.moon_lord_rules().aha;
    green(&mut run, 407, |n| n - 1);
    assert_eq!(
        run.shop.unit(4),
        Some(Unit {
            character: aha,
            stars: 2
        })
    );
    assert_eq!(run.shop_unit_price(4), Some(21));
    let bought = run.buy_shop_offer(4).unwrap();
    assert_eq!(run.unit(bought).stars, 2);
}
