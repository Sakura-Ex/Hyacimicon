use super::*;
use crate::route::session::ShopAction;
use crate::{
    Position, Unit,
    route::{
        RouteProgress,
        session::{Action, MatchSession},
    },
    simulation::s2_fixture,
};

fn place(run: &mut RunState, stars: u8) {
    let character = run.catalog().s2_character(131402).unwrap();
    let id = run.insert_unit(Unit { character, stars });
    run.set_position(Position::Field(0), Some(id)).unwrap();
}
fn market(stars: u8) -> RunState {
    let mut run = s2_fixture();
    run.traits.enable_character_offers();
    run.set_coins(100);
    place(&mut run, stars);
    run.sync_jade(&mut |_| 0);
    run
}

#[test]
fn catalog_has_40_buyable_rows_and_preserves_bundle_sizes() {
    let mut ids = std::collections::HashSet::new();
    let mut hp = 0;
    for offer in SIGNATURE.into_iter().chain(ROTATING) {
        let mut run = market(1);
        assert!(ids.insert(offer.sku.id()));
        assert!(offer.quantity > 0);
        let m = &mut run.traits.jade.as_mut().unwrap().shop;
        if offer.sku.id() < 20000 {
            m.signature = offer;
        } else {
            m.rotating[0] = Some(offer);
        }
        assert!(run.buy_jade(offer.sku, &mut |_| 0));
        let n = u32::from(offer.quantity);
        match offer.price {
            JadePrice::Coins(cost) => assert_eq!(run.economy.coins(), 100 - cost),
            JadePrice::Health(cost) => {
                hp += 1;
                assert_eq!(run.health().current, 100 - cost);
                assert_eq!(run.economy.coins(), 100 + n);
            }
        }
        match offer.product {
            JadeProduct::Item(Furnace) => assert_eq!(run.items.furnace_uses(), n),
            JadeProduct::Item(LuckyToken) => assert_eq!(run.items.lucky_tokens(), n),
            JadeProduct::Item(EmployeeProjector) => assert_eq!(
                run.items
                    .projector_uses(crate::items::ProjectorKind::Employee),
                n
            ),
            JadeProduct::Item(PerfectProjector) => {
                assert_eq!(
                    run.items
                        .projector_uses(crate::items::ProjectorKind::Perfect),
                    n
                )
            }
            JadeProduct::Item(kind) => assert_eq!(
                run.items
                    .consumables()
                    .iter()
                    .filter(|c| c.kind == kind)
                    .count(),
                n as usize
            ),
            JadeProduct::Equipment(id) => assert_eq!(
                run.items
                    .equipment()
                    .iter()
                    .filter(|e| e.definition_id == id)
                    .count(),
                n as usize
            ),
            JadeProduct::RandomAdvanced => assert_eq!(run.items.equipment().len(), 1),
            JadeProduct::ShopRefreshes => assert_eq!(run.free_shop_refreshes(), n),
            JadeProduct::Box(kind) => {
                assert!(
                    matches!(run.board.bench()[0],Some(crate::board::BenchOccupant::Box(b)) if b.kind==kind)
                )
            }
            _ => {}
        }
        if offer.sku.id() >= 20000 {
            assert!(!run.buy_jade(offer.sku, &mut |_| panic!()));
        }
    }
    assert_eq!((ids.len(), hp), (40, 2));
    for (id, n) in [(20105, 3), (20106, 3), (20201, 20), (30001, 2), (30003, 3)] {
        assert_eq!(
            ROTATING.iter().find(|x| x.sku.id() == id).unwrap().quantity,
            n
        );
    }
}

#[test]
fn signature_repeats_but_only_entry_and_promotions_restock_sold_slots() {
    let mut run = market(1);
    let sku = run.jade_market().unwrap().signature.sku;
    assert!(!run.refresh_jade(&mut |_| panic!()));
    for _ in 0..2 {
        assert!(run.buy_jade(sku, &mut |_| panic!()));
    }
    assert_eq!((run.economy.coins(), run.free_shop_refreshes()), (94, 4));
    assert!(run.buy_jade(JadeSku(20001), &mut |_| panic!()));
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert!(run.jade_market().is_none());
    assert!(!run.buy_jade(sku, &mut |_| panic!()));
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    run.sync_jade(&mut |_| panic!());
    assert_eq!(run.jade_market().unwrap().offers().count(), 1);
    run.traits.enter_jade_node();
    assert!(run.jade_market().is_none());
    run.sync_jade(&mut |n| n - 1);
    assert_eq!(run.jade_market().unwrap().offers().count(), 2);
    for (stars, count) in [(2, 3), (3, 4), (1, 4)] {
        run.withdraw_sale(run.board.field()[0].unwrap());
        place(&mut run, stars);
        run.sync_jade(&mut |_| 0);
        let m = run.jade_market().unwrap();
        assert_eq!(m.signature.sku, sku);
        assert_eq!(m.offers().count(), count);
    }
    for _ in 0..12 {
        assert!(run.refresh_jade(&mut |n| n - 1));
        let m = run.jade_market().unwrap();
        assert_eq!(
            m.offers()
                .map(|o| o.sku)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            4
        );
        assert_eq!(m.signature.sku, sku);
    }
    assert_eq!(
        (
            run.economy.coins(),
            run.free_shop_refreshes(),
            run.chamber().manual_refreshes
        ),
        (104, 4, 0)
    );
}

#[test]
fn failed_purchase_is_atomic_and_health_counts_for_claims_once() {
    let mut run = market(2);
    run.account.claims_business = true;
    run.set_coins(2);
    run.health.current = 10;
    let before = *run.jade_market().unwrap();
    for sku in [
        JadeSku(10001),
        JadeSku(20001),
        JadeSku(20002),
        JadeSku(30003),
    ] {
        assert!(!run.buy_jade(sku, &mut |_| panic!()));
        assert_eq!(run.jade_market(), Some(&before));
        assert_eq!(
            (
                run.economy.coins(),
                run.cumulative_health_loss,
                run.health.current
            ),
            (2, 0, 10)
        );
    }
    run.health.current = 11;
    assert!(run.buy_jade(JadeSku(20001), &mut |_| panic!()));
    assert_eq!(
        (
            run.economy.coins(),
            run.health.current,
            run.cumulative_health_loss
        ),
        (17, 1, 10)
    );
    assert!(run.buy_jade(JadeSku(20002), &mut |_| panic!()));
    assert_eq!(
        (
            run.economy.coins(),
            run.health.current,
            run.cumulative_health_loss
        ),
        (12, 11, 10)
    );
}

#[test]
fn session_restock_is_optional_and_replayable() {
    let mut game = MatchSession::new(market(3), RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    let before = *game.session().run().jade_market().unwrap();
    let mut fork = game.clone();
    for state in [&mut game, &mut fork] {
        state
            .step(
                state.decision().0,
                Action::Shop(ShopAction::RefreshJade),
                |n| n - 1,
            )
            .unwrap();
        let id = state.decision().0;
        assert!(
            state
                .step(
                    id,
                    Action::Shop(ShopAction::BuyJade(JadeSku(20001))),
                    |_| panic!()
                )
                .is_err()
        );
        state
            .step(id, Action::Shop(ShopAction::BuyJade(JadeSku(30003))), |_| 0)
            .unwrap();
        assert_eq!(state.session().run().economy.coins(), 95);
    }
    assert_ne!(game.session().run().jade_market(), Some(&before));
    assert_eq!(
        game.session().run().jade_market(),
        fork.session().run().jade_market()
    );
}
