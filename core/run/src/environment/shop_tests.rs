use super::*;
fn run_with(portal_id: u32, effect: Effect) -> RunState {
    let mut run = RunState::with_card_pool(
        crate::Layout {
            offers: 2,
            field: 0,
            bench: 1,
        },
        crate::shop::CardPool::new(crate::tests::catalog([1, 0, 0, 0, 0], 3)),
    );
    let id = EnvironmentId {
        season: 2,
        portal_id,
    };
    run.environment = Some(ActiveEnvironment {
        selected: id,
        id,
        effect,
        original_affixes: None,
        affixes: None,
    });
    run
}
#[test]
fn environment_credits_are_used_before_permanent_credits() {
    let mut run = run_with(
        150,
        Effect::FreeRefreshes {
            policy: UnusedRefreshes::Expire,
        },
    );
    run.bind_effects(
        crate::effect::EffectSource::Environment(run.environment().unwrap().id),
        &[crate::effect::Effect::On(
            crate::effect::Trigger::PlaneRefreshes {
                grants: [1, 0, 0],
                policy: UnusedRefreshes::Expire,
            },
        )],
    );
    run.effects.grant_plane_credits(0);
    run.economy.grant_free_refreshes(1);
    assert_eq!(
        run.preview_shop_refresh(0).unwrap().payment,
        crate::shop::RefreshPayment::ZeroPrice
    );
    assert_eq!(
        run.preview_shop_refresh(2).unwrap().payment,
        crate::shop::RefreshPayment::EnvironmentCredit
    );
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.free_shop_refreshes(), 2);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.effects.plane_credits(), 0);
    assert_eq!(
        run.preview_shop_refresh(2).unwrap().payment,
        crate::shop::RefreshPayment::ShopCredit
    );
    assert_eq!(run.shop_refresh_price(), 0);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.free_shop_refreshes(), 0);
    assert_eq!(run.shop_refresh_price(), crate::shop::SHOP_REFRESH_PRICE);
}

#[test]
fn sold_out_blocks_fixed_shops_and_discards_reserved_stars() {
    use crate::{board::CharacterCost, shop::ShopOffer};
    let mut run = run_with(120, Effect::LongTerm);
    let env = run.environment.as_mut().unwrap();
    env.affixes = Some(Arc::from([4040]));
    env.original_affixes = env.affixes.clone();
    let ch = run.catalog().character_id(1, 0);
    let stock = |run: &RunState| run.card_pool().unwrap().remaining(ch);
    run.refresh_two_star_shop(|n| n - 1);
    assert_eq!(stock(&run), 24);
    run.refresh_shop_at_cost(CharacterCost::ONE, |n| {
        assert_eq!(n, 10);
        0
    });
    assert_eq!(stock(&run), 30);
    assert_eq!(run.shop.offer(1), Some(ShopOffer::SoldOut));
    let mut mask = [0, 1].into_iter();
    run.open_curated_shop(
        crate::effect::CuratedShop {
            count: 2,
            cost: 1,
            gold: 0,
        },
        |_| mask.next().unwrap_or(0),
    );
    assert_eq!(run.shop.offer(0), Some(ShopOffer::SoldOut));
    assert_eq!(run.shop.offer(1), Some(ShopOffer::Character(ch)));
    assert_eq!(stock(&run), 29);
}

#[test]
fn green_shop_reserves_each_two_star_once() {
    let trials = TwoStarTrials::new([
        TwoStarTrial { deal: 1, slot: 0 },
        TwoStarTrial { deal: 3, slot: 1 },
        TwoStarTrial { deal: 4, slot: 0 },
    ]);
    let mut run = run_with(
        121,
        Effect::TwoStar(Box::new(two_star::TwoStarShelf::new(&trials, 2).unwrap())),
    );
    run.refresh_two_star_shop(|_| 0);
    let ch = run.shop.offers()[0].unwrap();
    assert_eq!(run.card_pool().unwrap().remaining(ch), 24);
    run.refresh_shop(|_| 0);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 28);
    run.refresh_shop_at_cost(crate::board::CharacterCost::ONE, |_| 0);
    assert_eq!(
        run.environment().and_then(|env| env.two_star_deals()),
        Some(3)
    );
    assert_eq!(run.shop.unit(1).unwrap().stars, 2);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 26);
    run.set_shop_locked(true);
    run.open_curated_shop(
        crate::effect::CuratedShop {
            count: 2,
            cost: 1,
            gold: 3,
        },
        |_| 0,
    );
    assert_eq!(
        run.environment().and_then(|env| env.two_star_deals()),
        Some(4)
    );
    assert_eq!(run.shop.unit(0).unwrap().stars, 2);
    assert_eq!(run.shop.unit(1), None);
    assert_eq!(run.card_pool().unwrap().remaining(ch), 27);
    assert!(!run.shop.locked());
}
