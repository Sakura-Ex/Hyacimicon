use super::{
    aha_transform::{ascended, place},
    *,
};
use crate::{CompletedNode, NodeResult, Position::*, ShopEffects};

#[test]
fn successful_five_cost_purchases_trigger_both_effects_and_return_the_survivor() {
    let mut run = ascended();
    let five = run.catalog().character_id(5, 0);
    let first = place(&mut run, 5, 0, 1);
    buy(&mut run, 459);
    buy(&mut run, 462);
    run.set_offer(0, Some(five));
    run.set_coins(4);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.shop_effects().cashback_purchases, 2);
    assert_eq!(run.shop_effects().bonus_purchases, 1);
    run.set_coins(10);
    let kept = run.buy_shop_offer(0).unwrap();
    assert_eq!(kept, first);
    assert_eq!(run.unit(kept).stars, 2);
    assert_eq!(run.coins(), 7);
    assert_eq!(run.shop_effects().cashback_purchases, 1);
    assert_eq!(run.shop_effects().bonus_purchases, 0);
    assert_eq!(run.card_pool().unwrap().remaining(five), 6);
    assert!(!run.has_overflow_occupants());
    run.set_offer(1, Some(five));
    run.buy_shop_offer(1).unwrap();
    assert_eq!(run.coins(), 4);
    assert_eq!(run.shop_effects(), ShopEffects::default());
}

#[test]
fn full_bench_counts_each_paid_copy_and_gifts_can_overflow() {
    let mut run = ascended();
    let first = place(&mut run, 5, 0, 1);
    let five = run.unit(first).character;
    run.grant_reward_box(EquipmentBoxKind::Basic);
    buy(&mut run, 459);
    buy(&mut run, 462);
    run.set_offer(0, Some(five));
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::BenchFull));
    run.set_offer(1, Some(five));
    run.set_coins(9);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.shop_effects().cashback_purchases, 2);
    run.set_coins(10);
    assert_eq!(run.buy_shop_offer(0), Ok(first));
    assert_eq!(run.unit(first).stars, 2);
    assert_eq!(run.coins(), 4);
    let bonus = run.board.unit_at(Overflow(0)).unwrap();
    assert_eq!(run.unit(bonus).character, five);
    assert_eq!(run.unit(bonus).stars, 1);
    assert_eq!(run.card_pool().unwrap().remaining(five), 5);
    assert_eq!(run.shop_effects(), ShopEffects::default());
}

#[test]
fn node_effects_stack_ignore_other_costs_and_expire_at_settlement() {
    let mut run = ascended();
    for _ in 0..2 {
        buy(&mut run, 459);
        buy(&mut run, 462);
    }
    let aha = run.catalog().character_id(4, 0);
    let four = run.catalog().character_id(4, 1);
    for ch in [aha, four] {
        run.set_offer(0, Some(ch));
        run.buy_shop_offer(0).unwrap();
    }
    assert_eq!(run.coins(), 11);
    assert_eq!(run.shop_effects().cashback_purchases, 4);
    assert_eq!(run.shop_effects().bonus_purchases, 2);
    run.settle_node(CompletedNode::Supply, 0);
    assert_eq!(run.shop_effects().bonus_purchases, 2);
    run.settle_node(CompletedNode::Battle(NodeResult::Loss), 0);
    assert_eq!(run.shop_effects(), ShopEffects::default());
}

#[test]
fn lineup_remembers_sold_units_and_protects_both_guarantees_on_entry() {
    let mut run = ascended();
    assert!(run.set_shop_progress(10, 0));
    let three = place(&mut run, 3, 0, 1);
    let four = place(&mut run, 4, 1, 1);
    run.swap_positions(Bench(0), Field(1)).unwrap();
    run.swap_positions(Bench(1), Field(2)).unwrap();
    let trio = [run.field()[0].unwrap(), three, four].map(|id| run.unit(id).character);
    buy(&mut run, 405);
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert_eq!(run.last_battle_lineup(), trio);
    run.sell_unit(three);
    run.sell_unit(four);
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| unreachable!());
    assert_eq!(run.shop_effects().lineup_refreshes, 2);
    let mut picks = [2, 1].into_iter();
    run.auto_refresh_shop(|_| picks.next().unwrap_or(0));
    assert_eq!(run.offers()[..2], [Some(trio[2]), Some(trio[1])]);
    assert_eq!(run.shop_effects().lineup_refreshes, 1);
    run.settle_node(CompletedNode::TeaBreak, 0);
    assert_eq!(run.last_battle_lineup(), trio);
    run.buy_shop_refresh_at(0, |_| 0).unwrap();
    assert_eq!(run.offers()[..2], [Some(trio[0]), Some(trio[1])]);
    assert_eq!(run.shop_effects().lineup_refreshes, 0);
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert_eq!(run.last_battle_lineup(), &trio[..1]);
}

#[test]
fn lineup_refreshes_wait_for_an_available_character_and_coexist_with_matching_pair() {
    let mut run = ascended();
    buy(&mut run, 305);
    assert_eq!(run.coins(), 28);
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop_effects().lineup_refreshes, 2);
    let aha = run.catalog().character_id(4, 0);
    let five = place(&mut run, 5, 0, 1);
    let target = run.unit(five).character;
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    offer(&mut run, 403);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(run.shop_effects().lineup_refreshes, 2);
    offer(&mut run, 404);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(run.offers()[..3], [Some(target), Some(target), Some(aha)]);
    assert_eq!(run.shop_effects().lineup_refreshes, 1);
    assert!(matches!(run.shop_offer(4), Some(ShopOffer::Aha(_))));
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop_effects().lineup_refreshes, 0);
}

#[test]
fn reward_settlement_expires_purchase_effects_before_next_node_refresh() {
    let mut run = ascended();
    let mut route = crate::route::RouteProgress::default();
    assert!(run.set_shop_progress(10, 0));
    let unit = place(&mut run, 3, 0, 1);
    run.swap_positions(Bench(0), Field(1)).unwrap();
    let ch = run.unit(unit).character;
    let aha = run.unit(run.field()[0].unwrap()).character;
    buy(&mut run, 459);
    buy(&mut run, 462);
    buy(&mut run, 405);
    let before = run.shop_effects();
    assert!(
        route
            .finish_combat_node(
                &mut run,
                NodeResult::Win,
                100.0,
                &mut vec![],
                |_| unreachable!()
            )
            .is_err()
    );
    assert_eq!(run.shop_effects(), before);
    assert!(run.last_battle_lineup().is_empty());
    route
        .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(route.current().id, "1-2");
    assert_eq!(run.last_battle_lineup(), &[aha, ch]);
    assert_eq!(run.offers()[..2], [Some(aha), Some(ch)]);
    assert_eq!(
        run.shop_effects(),
        ShopEffects {
            lineup_refreshes: 1,
            ..Default::default()
        }
    );
}

#[test]
fn sold_out_lineup_preserves_rolls_and_unreserved_stock() {
    let mut run = ascended();
    let aha = run.catalog().character_id(4, 0);
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    buy(&mut run, 405);
    run.pool.as_mut().unwrap().reserve(aha, 9);
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop_effects().lineup_refreshes, 2);
    assert!(!run.offers().contains(&Some(aha)));
    run.pool.as_mut().unwrap().return_copies(aha, 1);
    run.refresh_shop(|_| 0);
    assert_eq!(run.offers()[0], Some(aha));
    assert_eq!(run.card_pool().unwrap().remaining(aha), 0);
    assert_eq!(run.shop_effects().lineup_refreshes, 1);
}
