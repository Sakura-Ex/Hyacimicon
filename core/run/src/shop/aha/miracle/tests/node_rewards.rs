use super::{aha_transform::ascended, *};
use crate::{
    CompletedNode, NodeResult, Position,
    route::{NodeOutcome, ROUTE, RouteProgress},
};

#[test]
fn champagne_uses_the_actual_battle_result_and_pays_once() {
    for (id, result, progress, reward) in [
        (326, NodeResult::Win, 100.0, 5),
        (426, NodeResult::Win, 100.0, 6),
        (326, NodeResult::Win, 99.99, 0),
        (426, NodeResult::Loss, 100.0, 0),
    ] {
        let mut run = ascended();
        let mut route = RouteProgress::default();
        buy(&mut run, id);
        let pending = if id == 326 { 5 } else { 6 };
        assert_eq!(run.coins(), 29);
        assert_eq!(
            run.preview_node(CompletedNode::Reward(ROUTE[0]), 29)
                .gold
                .miracle_gold,
            pending
        );
        assert!(
            route
                .finish_reward_battle(&mut run, 29, 101.0, &mut vec![], |_| unreachable!())
                .is_err()
        );
        assert_eq!(run.pending_champagne_gold(), pending);
        let (paid, _) = route
            .finish_node(
                &mut run,
                NodeOutcome::RewardBattle {
                    result,
                    opening_coins: 29,
                    progress_percent: progress,
                },
                |_| 0,
            )
            .unwrap();
        assert_eq!(paid.gold.miracle_gold, reward);
        assert_eq!(paid.gold.interest, 2);
        assert_eq!(paid.gold.total(), 5 + reward);
        assert_eq!(run.coins(), 34 + reward);
        assert_eq!(run.pending_champagne_gold(), 0);
        let (next, _) = route
            .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(next.gold.miracle_gold, 0);
    }
}

#[test]
fn champagne_waits_through_noncombat_and_uses_current_combat() {
    let mut run = ascended();
    let mut route = RouteProgress::default();
    run.set_health(Health {
        current: 50,
        maximum: 50,
    });
    for _ in 0..2 {
        route
            .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    buy(&mut run, 426);
    for node in [CompletedNode::Supply, CompletedNode::TeaBreak] {
        assert_eq!(run.settle_node(node, 0).gold.miracle_gold, 0);
        assert_eq!(run.pending_champagne_gold(), 6);
    }
    route.start_battle(&run).unwrap();
    let (payout, _) = route
        .finish_combat_node(&mut run, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(payout.gold.miracle_gold, 6);
    assert_eq!(run.pending_champagne_gold(), 0);
}

#[test]
fn recurring_recruit_follows_actual_entries_through_investment_and_supply() {
    for id in [338, 438] {
        let mut run = ascended();
        run.set_health(Health {
            current: 50,
            maximum: 50,
        });
        let mut route = RouteProgress::default();
        let five = run.catalog().character_id(5, 2);
        let product = offer(&mut run, id);
        run.set_coins(29);
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCoins)
        );
        assert!(run.recurring_recruits().is_empty());
        run.set_coins(30);
        assert_eq!(
            run.buy_aha_offer(|n| {
                assert_eq!(n, 3);
                2
            }),
            Ok(product)
        );
        assert_eq!(run.recurring_recruits(), &[five]);
        assert_eq!(run.coins(), 0);
        assert_eq!(run.card_pool().unwrap().remaining(five), 8);
        run.set_shop_locked(true);
        route
            .finish_reward_node(&mut run, 0, &mut vec![], |_| unreachable!())
            .unwrap();
        assert_eq!(run.card_pool().unwrap().remaining(five), 7);
        route
            .finish_reward_node(&mut run, 0, &mut vec![], |_| unreachable!())
            .unwrap();
        assert_eq!(run.card_pool().unwrap().remaining(five), 7);
        route.complete_investment(&mut run, |_| 0).unwrap();
        assert_eq!(run.card_pool().unwrap().remaining(five), 6);
        let promoted = run.board.unit_at(Position::Bench(0)).unwrap();
        assert_eq!(run.unit(promoted).stars, 2);
        run.sell_unit(promoted);
        for _ in 0..2 {
            route.start_battle(&run).unwrap();
            route
                .finish_combat_node(&mut run, NodeResult::Win, 100.0, &mut vec![], |_| 0)
                .unwrap();
            assert_eq!(run.card_pool().unwrap().remaining(five), 8);
        }
        route.complete_supply(&mut run, |_| 0).unwrap();
        assert_eq!(run.card_pool().unwrap().remaining(five), 7);
        assert_eq!(route.current().id, "1-6");
    }
}

#[test]
fn recurring_recruits_stack_and_overflow_even_with_empty_stock() {
    let mut run = ascended();
    let mut route = RouteProgress::default();
    let five = run.catalog().character_id(5, 0);
    run.set_coins(60);
    run.pool.as_mut().unwrap().reserve(five, 9);
    offer(&mut run, 438);
    run.buy_aha_offer(|_| 0).unwrap();
    route
        .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
        .unwrap();
    offer(&mut run, 438);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(run.recurring_recruits(), &[five, five]);
    run.grant_reward_box(EquipmentBoxKind::Basic);
    route
        .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
        .unwrap();
    route.complete_investment(&mut run, |_| 0).unwrap();
    assert_eq!(run.overflow().iter().flatten().count(), 2);
    let ids = run
        .units()
        .filter(|(_, unit)| unit.character == five)
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    for id in ids {
        run.sell_unit(id);
    }
    assert_eq!(run.card_pool().unwrap().remaining(five), 0);
}

#[test]
fn recurring_aha_keeps_its_identity_after_ascending() {
    let (mut run, rules) = reward_run();
    let mut route = RouteProgress::default();
    for _ in 0..4 {
        run.grant_reward_character(rules.aha);
    }
    run.set_coins(30);
    offer(&mut run, 338);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 3);
        0
    })
    .unwrap();
    assert_eq!(run.recurring_recruits(), &[rules.aha]);
    assert_eq!(run.coins(), 5);
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        let unit = run.insert_unit(crate::Unit {
            character: ch,
            stars: 3,
        });
        run.set_position(Position::Field(i + 1), Some(unit))
            .unwrap();
    }
    assert_eq!(run.character_cost(rules.aha), 7);
    run.set_shop_locked(true);
    route
        .finish_reward_node(&mut run, 5, &mut vec![], |_| unreachable!())
        .unwrap();
    let copy = run.board.unit_at(Position::Bench(0)).unwrap();
    assert_eq!(run.unit(copy).character, rules.aha);
    assert_eq!(run.unit(copy).stars, 1);
    assert_eq!(run.card_pool().unwrap().remaining(rules.aha), 8);
}
