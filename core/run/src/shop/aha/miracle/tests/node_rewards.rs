use super::{aha_transform::ascended, *};
use crate::{
    CompletedNode, NodeResult, Position,
    route::{NodeKind, NodeOutcome, ROUTE, RouteProgress, session::MatchSession},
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
fn crown_income_and_champagne_share_the_final_checked_payout() {
    for (progress, miracle) in [(99.0, 0), (100.0, 5)] {
        let mut run = ascended();
        run.enable_crown_income();
        let crown = run.add_equipment(350701);
        assert!(run.equip_from_bag(crown, run.field()[0].unwrap()));
        for _ in 0..2 {
            run.settle_node(CompletedNode::TeaBreak, 0);
        }
        buy(&mut run, 326);
        let mut route = RouteProgress::default();
        run.set_coins(u32::MAX - (3 + miracle));
        assert_eq!(
            route.finish_reward_battle(&mut run, 0, progress, &mut vec![], |_| unreachable!()),
            Err(crate::route::FinishNodeError::BalanceOverflow)
        );
        assert_eq!(run.pending_champagne_gold(), 5);
        run.set_coins(0);
        let (paid, _) = route
            .finish_reward_battle(&mut run, 0, progress, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(
            (paid.gold.crown_gold, paid.gold.miracle_gold, run.coins()),
            (1, miracle, 4 + miracle)
        );
        assert_eq!(run.pending_champagne_gold(), 0);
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

#[test]
fn difficulty_follows_the_battle_until_a_valid_result() {
    let mut run = ascended();
    run.set_health(Health {
        current: 50,
        maximum: 50,
    });
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    for (id, delta) in [(327, 0), (334, -3)] {
        let run = game.preparation().unwrap();
        let before = run.coins();
        buy(run, id);
        assert_eq!(run.coins(), before - if id == 327 { 4 } else { 0 });
        let attempt = game.start_battle(|| 7).unwrap();
        assert_eq!(attempt.enemy_difficulty_delta, delta);
        game.finish_battle(attempt.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.run().free_shop_refreshes(), 0);
        assert_eq!(game.run().enemy_difficulty_delta(NodeKind::Battle), 10);
    }
    game.complete_investment(|_| 0).unwrap();
    buy(game.preparation().unwrap(), 434);
    let first = game.start_battle(|| 8).unwrap();
    assert_eq!(first.enemy_difficulty_delta, 4);
    assert_eq!(game.restart_battle().unwrap().enemy_difficulty_delta, 4);
    game.leave_battle().unwrap();
    let last = game.reenter_battle(|| 9).unwrap();
    assert_eq!(last.enemy_difficulty_delta, 4);
    for (id, progress) in [(first.id, 100.0), (last.id, 101.0)] {
        assert!(
            game.finish_battle(
                id,
                NodeResult::Win,
                progress,
                &mut vec![],
                |_| unreachable!()
            )
            .is_err()
        );
        assert_eq!(game.run().free_shop_refreshes(), 0);
        assert_eq!(game.run().enemy_difficulty_delta(NodeKind::Battle), 4);
    }
    game.finish_battle(last.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().free_shop_refreshes(), 3);
    assert_eq!(
        game.run().bench()[0],
        Some(BenchOccupant::Box(EquipmentBox::new(
            EquipmentBoxKind::Basic
        )))
    );
    assert_eq!(game.start_battle(|| 10).unwrap().enemy_difficulty_delta, 0);
}

#[test]
fn zero_net_difficulty_still_pays_only_for_a_perfect_win() {
    for (result, progress, earned) in [
        (NodeResult::Win, 100.0, 3),
        (NodeResult::Win, 99.99, 0),
        (NodeResult::Loss, 100.0, 0),
    ] {
        let mut run = ascended();
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        let mut route = RouteProgress::default();
        buy(&mut run, 427);
        assert_eq!(run.coins(), 26);
        for _ in 0..2 {
            route
                .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
                .unwrap();
        }
        route.complete_investment(&mut run, |_| 0).unwrap();
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), 6);
        buy(&mut run, 434);
        route.start_battle(&run).unwrap();
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Battle), 0);
        route
            .finish_combat_node(&mut run, result, progress, &mut vec![], |_| 0)
            .unwrap();
        run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
        assert_eq!(run.free_shop_refreshes(), earned);
        assert_eq!(
            run.bench().iter().flatten().count(),
            usize::from(earned > 0)
        );
    }
}

#[test]
fn risk_stacks_across_rewards_and_full_bench_boxes_overflow() {
    let (mut run, _) = reward_run();
    buy(&mut run, 327);
    run.settle_node(CompletedNode::Reward(ROUTE[0]), 0);
    buy(&mut run, 427);
    run.settle_node(CompletedNode::Reward(ROUTE[1]), 0);
    buy(&mut run, 334);
    for node in [CompletedNode::TeaBreak, CompletedNode::Supply] {
        run.settle_node(node, 0);
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Supply), 0);
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Reward), -3);
        for kind in [NodeKind::Encounter, NodeKind::Battle, NodeKind::Boss] {
            assert_eq!(run.enemy_difficulty_delta(kind), 13);
        }
    }
    run.grant_reward_box(EquipmentBoxKind::Advanced);
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert_eq!(run.free_shop_refreshes(), 6);
    assert_eq!(
        run.overflow(),
        &[Some(BenchOccupant::Box(EquipmentBox::new(
            EquipmentBoxKind::Basic
        ))); 2]
    );
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), 0);
}
