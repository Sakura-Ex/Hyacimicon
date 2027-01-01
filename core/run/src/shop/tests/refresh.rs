use super::*;

#[test]
fn lock_preserves_a_partly_bought_shelf_for_one_auto_refresh() {
    let pool = crate::shop::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
    let first = pool.character_id(1, 0);
    let last = pool.character_id(1, 1);
    let mut run = RunState::with_card_pool(
        crate::Layout {
            offers: 2,
            field: 0,
            bench: 1,
        },
        pool,
    );
    assert!(!run.shop.locked());
    run.set_offer(0, Some(first));
    run.set_offer(1, Some(last));
    run.set_coins(1);
    run.set_shop_locked(true);
    run.buy_shop_offer(0).unwrap();
    assert!(run.shop.locked());
    assert_eq!(
        run.buy_shop_refresh(|_| panic!("insufficient coins")),
        Err(PurchaseError::InsufficientCoins)
    );
    assert!(run.shop.locked());
    run.auto_refresh_shop(|_| panic!("locked shelf should not draw"));
    assert!(!run.shop.locked());
    assert_eq!(run.shop.offers(), &[None, Some(last)]);
    assert_eq!(run.card_pool().unwrap().remaining(first), 29);
    assert_eq!(run.card_pool().unwrap().remaining(last), 29);
    run.auto_refresh_shop(|_| 0);
    assert_eq!(run.shop.offers(), &[Some(first); 2]);
    assert_eq!(run.economy.coins(), 0);

    run.set_shop_locked(true);
    run.buy_shop_refresh_at(0, |n| n - 1).unwrap();
    assert!(!run.shop.locked());
    assert_eq!(run.shop.offers(), &[Some(last); 2]);
}

#[test]
fn refresh_preview_preserves_lock_and_rejects_missing_stock() {
    let layout = crate::Layout {
        offers: 1,
        field: 1,
        bench: 1,
    };
    let catalog = crate::tests::catalog([1, 0, 0, 0, 0], 3);
    let mut run = RunState::empty(layout, catalog.clone());
    run.set_coins(20);
    assert_eq!(
        run.buy_shop_refresh(|_| unreachable!()),
        Err(PurchaseError::MissingCardPool)
    );
    assert_eq!(run.economy.coins(), 20);
    let mut run = RunState::with_card_pool(layout, crate::shop::CardPool::new(catalog));
    run.set_coins(20);
    run.set_shop_locked(true);
    let preview = run.preview_shop_refresh(2).unwrap();
    assert_eq!(preview.payment, crate::shop::RefreshPayment::Coins(2));
    assert_eq!((preview.balance, preview.interest), (18, 1));
    assert!(run.shop.locked());
    assert_eq!(run.economy.coins(), 20);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.economy.coins(), preview.balance);
    assert!(!run.shop.locked());
}

#[test]
fn manual_refresh_charges_once_and_preserves_stock_on_rejection() {
    let pool = crate::shop::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
    let first = pool.character_id(1, 0);
    let last = pool.character_id(1, 1);
    let mut run = RunState::with_card_pool(
        crate::Layout {
            offers: 1,
            field: 0,
            bench: 0,
        },
        pool,
    );
    run.set_offer(0, Some(first));
    run.set_coins(1);
    assert_eq!(
        run.buy_shop_refresh(|_| panic!("rejected refresh drew a random number")),
        Err(PurchaseError::InsufficientCoins)
    );
    assert_eq!(run.economy.coins(), 1);
    assert_eq!(run.shop.offers(), &[Some(first)]);
    assert_eq!(run.card_pool().unwrap().remaining(first), 29);
    assert_eq!(run.card_pool().unwrap().remaining(last), 30);

    run.buy_shop_refresh_at(1, |n| n - 1).unwrap();
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop.offers(), &[Some(last)]);
    assert_eq!(run.card_pool().unwrap().remaining(first), 30);
    assert_eq!(run.card_pool().unwrap().remaining(last), 29);

    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop.offers(), &[Some(first)]);

    run.set_coins(2);
    run.buy_shop_refresh(|n| n - 1).unwrap();
    assert_eq!(run.economy.coins(), 0);
    assert_eq!(run.shop.offers(), &[Some(last)]);
    assert_eq!(run.card_pool().unwrap().remaining(first), 30);
    assert_eq!(run.card_pool().unwrap().remaining(last), 29);
}

#[test]
fn every_level_allocates_exactly_its_percentages() {
    let mut run = crate::tests::state();
    assert_eq!(run.economy.level(), 1);
    for level in 1..=11 {
        run.set_shop_progress(level, 0);
        let mut counts = [0; 5];
        for roll in 0..100 {
            counts[usize::from(run.roll_shop_cost(roll) - 1)] += 1;
        }
        assert_eq!(&counts, run.shop_cost_odds());
    }
    run.set_shop_progress(7, 0);
    assert_eq!(
        [0, 18, 19, 48, 49, 88, 89, 98, 99].map(|r| run.roll_shop_cost(r)),
        [1, 1, 2, 2, 3, 3, 4, 4, 5]
    );
}

#[test]
fn partial_pool_preserves_relative_odds() {
    let mut three_cost = 0;
    let pool = crate::shop::CardPool::new(crate::tests::catalog([0, 0, 1, 1, 0], 3));
    let three = pool.character_id(3, 0);
    let four = pool.character_id(4, 0);
    let mut run = RunState::with_card_pool(
        crate::Layout {
            offers: 1,
            field: 0,
            bench: 0,
        },
        pool,
    );
    run.set_shop_progress(7, 0);
    for roll in 0..50 {
        run.refresh_shop(|bound| match bound {
            50 => roll,
            18 | 10 => 0,
            _ => panic!("unexpected draw range"),
        });
        if run.shop.offers()[0] == Some(three) {
            three_cost += 1;
        } else {
            assert_eq!(run.shop.offers()[0], Some(four));
        }
    }
    assert_eq!(three_cost, 40);
}

#[test]
fn refresh_draws_cost_then_one_remaining_copy() {
    let mut pool = crate::shop::CardPool::new(crate::tests::catalog([2, 1, 1, 1, 1], 3));
    let ids = [(1, 0), (1, 1), (2, 0), (3, 0), (4, 0), (5, 0)]
        .map(|(cost, i)| pool.character_id(cost, i));
    // 将库存缩到可在一次刷新内依次抽尽各档。
    for (index, held) in [28, 29, 24, 17, 9, 8].into_iter().enumerate() {
        pool.reserve(ids[index], held);
    }
    let mut run = RunState::with_card_pool(
        crate::Layout {
            offers: 7,
            field: 0,
            bench: 0,
        },
        pool,
    );
    run.set_shop_progress(10, 0);
    let mut draws = [
        (100, 0),
        (3, 2),
        (100, 5),
        (1, 0),
        (90, 5),
        (1, 0),
        (70, 5),
        (1, 0),
        (30, 5),
        (1, 0),
        (5, 4),
        (2, 1),
        (5, 0),
        (1, 0),
    ]
    .into_iter();
    run.set_offer(5, Some(ids[1]));
    run.refresh_shop(|bound| {
        let (expected, value) = draws.next().unwrap();
        assert_eq!(bound, expected);
        value
    });
    assert!(draws.next().is_none());
    assert_eq!(
        run.shop.offers(),
        &[
            Some(ids[1]),
            Some(ids[2]),
            Some(ids[3]),
            Some(ids[4]),
            Some(ids[5]),
            Some(ids[0]),
            Some(ids[0])
        ]
    );
    assert_eq!(run.card_pool().unwrap().remaining(ids[0]), 0);
}
