use super::*;
use crate::{Layout, route::ROUTE, shop::CardPool};

#[test]
fn shop_xp_levels_exactly_and_carries_excess() {
    for (xp, remaining) in [(2, 0), (3, 1)] {
        let mut run = crate::tests::state();
        run.set_shop_progress(3, xp);
        let node = CompletedNode::Battle(NodeResult::Loss);
        assert_eq!(run.preview_node(node, 0).shop_xp, 2);
        assert_eq!((run.economy.level(), run.economy.experience()), (3, xp));
        assert_eq!(run.settle_node(node, 0).shop_xp, 2);
        assert_eq!(
            (run.economy.level(), run.economy.experience()),
            (4, remaining)
        );
    }
}

#[test]
fn boss_bonus_stacks_with_wave_xp_and_shares_battle_rewards() {
    for result in [NodeResult::Win, NodeResult::Loss] {
        let mut run = crate::tests::state();
        run.set_shop_progress(3, 0);
        let boss = CompletedNode::Boss(result);
        let preview = run.preview_node(boss, 30);
        assert_eq!(preview.shop_xp, 12);
        assert_eq!(
            preview.gold,
            run.preview_node(CompletedNode::Battle(result), 30).gold
        );
        assert_eq!(run.economy.level(), 3);
        assert_eq!(run.settle_node(boss, 30), preview);
        assert_eq!((run.economy.level(), run.economy.experience()), (5, 2));
        assert_eq!(run.win_streak(), u32::from(result == NodeResult::Win));
        run.set_shop_progress(9, 72);
        run.settle_node(boss, 0);
        assert_eq!((run.economy.level(), run.economy.experience()), (10, 0));
    }
}

#[test]
fn tea_break_preserves_reward_gold_and_skips_experience() {
    let mut run = crate::tests::state();
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    let xp = (run.economy.level(), run.economy.experience());
    let normal = run.preview_node(CompletedNode::Reward(ROUTE[7]), 20);
    let tea = run.settle_node(CompletedNode::TeaBreak, 20);
    assert_eq!(tea.gold, normal.gold);
    assert_eq!((normal.shop_xp, tea.shop_xp, run.win_streak()), (2, 0, 1));
    run.settle_node(CompletedNode::Supply, 20);
    assert_eq!((run.economy.level(), run.economy.experience()), xp);
}

#[test]
fn streak_updates_before_payout_and_survives_reward_and_supply() {
    use CompletedNode::{Battle, Reward, Supply};
    use NodeResult::{Loss, Win};
    let mut run = crate::tests::state();
    for (node, expected_count, expected_gold) in [
        (Battle(Win), 1, 1),
        (Battle(Win), 2, 2),
        (Supply, 2, 0),
        (Battle(Win), 3, 2),
        (Battle(Win), 4, 2),
        (Reward(ROUTE[7]), 4, 2),
        (Battle(Win), 5, 3),
        (Battle(Win), 6, 3),
        (Battle(Loss), 0, 0),
    ] {
        let before = (run.economy.coins(), run.win_streak());
        let preview = run.preview_node(node, 20);
        assert_eq!((run.economy.coins(), run.win_streak()), before);
        let paid = run.settle_node(node, 20);
        assert_eq!(preview, paid);
        assert_eq!(
            (run.win_streak(), paid.gold.streak_gold),
            (expected_count, expected_gold)
        );
        assert_eq!(
            run.economy.coins(),
            before.0 + paid.gold.base + paid.gold.interest + expected_gold
        );
    }
}

#[test]
fn optional_unlocks_change_only_their_reward_brackets() {
    let bonuses = StreakBonuses {
        claims_business: true,
        fantastic_animals: true,
    };
    let mut run = crate::tests::state();
    run.set_streak_bonuses(bonuses);
    for payout in [1, 2, 2, 2, 3, 4, 4] {
        assert_eq!(
            run.settle_node(CompletedNode::Battle(NodeResult::Win), 0)
                .gold
                .streak_gold,
            payout
        );
    }
    assert_eq!(
        run.settle_node(CompletedNode::Battle(NodeResult::Loss), 0)
            .gold
            .streak_gold,
        1
    );
    assert_eq!(run.settle_node(CompletedNode::Supply, 0).gold.total(), 0);
}

#[test]
fn standard_route_pays_opening_rates_and_skips_supplies() {
    let mut run = crate::tests::state();
    for node in ROUTE {
        let (base, interest) = match node.id {
            "1-1" => (3, 5),
            "1-2" => (4, 5),
            "1-5" | "2-3" | "3-3" => (0, 0),
            _ => (5, 5),
        };
        let event = match node.kind {
            NodeKind::Reward => CompletedNode::Reward(node),
            NodeKind::Supply => CompletedNode::Supply,
            NodeKind::Boss => CompletedNode::Boss(NodeResult::Loss),
            _ => CompletedNode::Battle(NodeResult::Loss),
        };
        run.set_coins(55);
        let payout = run.settle_node(event, 50);
        assert_eq!(
            payout.shop_xp,
            match node.kind {
                NodeKind::Supply => 0,
                NodeKind::Boss => 12,
                _ => 2,
            }
        );
        assert_eq!(
            payout.gold,
            NodeGold {
                base,
                interest,
                streak_gold: 0,
                miracle_gold: 0,
                investment_gold: 0,
                ticket_gold: 0,
                claims_gold: 0,
                streak_after: 0
            },
            "{}",
            node.id
        );
        assert_eq!(run.economy.coins(), 55 + base + interest);
    }
}

#[test]
fn interest_uses_whole_tens_and_caps_at_five() {
    let run = crate::tests::state();
    for (balance, interest) in [
        (0, 0),
        (9, 0),
        (10, 1),
        (19, 1),
        (20, 2),
        (49, 4),
        (50, 5),
        (80, 5),
    ] {
        assert_eq!(
            run.preview_node(CompletedNode::Battle(NodeResult::Loss), balance)
                .gold,
            NodeGold {
                base: 5,
                interest,
                streak_gold: 0,
                miracle_gold: 0,
                investment_gold: 0,
                ticket_gold: 0,
                claims_gold: 0,
                streak_after: 0
            }
        );
    }
}

#[test]
fn refresh_before_battle_can_cost_one_interest() {
    let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 0, 0], 3));
    let mut save = RunState::with_card_pool(
        Layout {
            offers: 1,
            field: 1,
            bench: 1,
        },
        pool,
    );
    save.set_coins(20);
    let mut refresh = save.clone();
    refresh.buy_shop_refresh(|_| 0).unwrap();
    let opening = refresh.economy.coins();
    assert_eq!(opening, 18);
    assert_eq!(
        save.settle_node(CompletedNode::Battle(NodeResult::Loss), 20)
            .gold
            .total(),
        7
    );
    // 独立收益使当前余额又达到 20，利息仍按开战时的 18 算。
    refresh.set_coins(opening + 2);
    assert_eq!(
        refresh
            .settle_node(CompletedNode::Battle(NodeResult::Loss), opening)
            .gold
            .total(),
        6
    );
    assert_eq!((save.economy.coins(), refresh.economy.coins()), (27, 26));
}
