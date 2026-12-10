use crate::{
    RunState,
    route::{NodeKind, RouteNode},
};

/// 已确认解锁的两项连胜金币加成。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreakBonuses {
    pub claims_business: bool,
    pub fantastic_animals: bool,
}

/// 节点已正式判定的胜负，奖励及补给位保持原连胜。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeResult {
    Win,
    Loss,
}

/// 本次金币明细和结算后的火热连胜数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeGold {
    pub base: u32,
    pub interest: u32,
    pub streak_gold: u32,
    pub streak_after: u32,
}

impl NodeGold {
    pub fn for_node(
        node: RouteNode,
        coins_at_battle_start: u32,
        result: NodeResult,
        streak_before: u32,
        bonuses: StreakBonuses,
    ) -> Self {
        let streak_after = match node.kind {
            NodeKind::Supply => {
                return Self {
                    base: 0,
                    interest: 0,
                    streak_gold: 0,
                    streak_after: streak_before,
                };
            }
            NodeKind::Reward => streak_before,
            NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss => match result {
                NodeResult::Win => streak_before + 1,
                NodeResult::Loss => 0,
            },
        };
        let base = match node.id {
            "1-1" => 3,
            "1-2" => 4,
            _ => 5,
        };
        let streak_gold = match streak_after {
            0 => u32::from(bonuses.claims_business),
            1 => 1,
            2..=4 => 2,
            6.. if bonuses.fantastic_animals => 4,
            _ => 3,
        };
        Self {
            base,
            interest: (coins_at_battle_start / 10).min(5),
            streak_gold,
            streak_after,
        }
    }

    pub fn total(self) -> u32 {
        self.base + self.interest + self.streak_gold
    }
}

impl RunState {
    pub fn win_streak(&self) -> u32 {
        self.win_streak
    }

    pub fn set_streak_bonuses(&mut self, bonuses: StreakBonuses) {
        self.streak_bonuses = bonuses;
    }

    pub fn preview_node_gold(
        &self,
        node: RouteNode,
        opening_coins: u32,
        result: NodeResult,
    ) -> NodeGold {
        NodeGold::for_node(
            node,
            opening_coins,
            result,
            self.win_streak,
            self.streak_bonuses,
        )
    }

    /// 战斗正式结算时调用一次。以开战余额算利息，将收益加到当前余额。
    pub fn settle_node_gold(
        &mut self,
        node: RouteNode,
        coins_at_battle_start: u32,
        result: NodeResult,
    ) -> NodeGold {
        let gold = self.preview_node_gold(node, coins_at_battle_start, result);
        self.coins = self
            .coins
            .checked_add(gold.total())
            .expect("coin balance fits u32");
        self.win_streak = gold.streak_after;
        gold
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CardPool, Layout, route::ROUTE};

    #[test]
    fn streak_updates_before_payout_and_survives_reward_and_supply() {
        use NodeResult::{Loss, Win};
        let mut run = crate::tests::state();
        for (node, result, expected_count, expected_gold) in [
            (2, Win, 1, 1),
            (3, Win, 2, 2),
            (4, Win, 2, 0),
            (5, Win, 3, 2),
            (6, Win, 4, 2),
            (7, Loss, 4, 2),
            (8, Win, 5, 3),
            (9, Win, 6, 3),
            (10, Loss, 0, 0),
        ] {
            let before = (run.coins(), run.win_streak());
            let preview = run.preview_node_gold(ROUTE[node], 20, result);
            assert_eq!((run.coins(), run.win_streak()), before);
            let paid = run.settle_node_gold(ROUTE[node], 20, result);
            assert_eq!(preview, paid);
            assert_eq!(
                (run.win_streak(), paid.streak_gold),
                (expected_count, expected_gold)
            );
            assert_eq!(
                run.coins(),
                before.0 + paid.base + paid.interest + expected_gold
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
                run.settle_node_gold(ROUTE[2], 0, NodeResult::Win)
                    .streak_gold,
                payout
            );
        }
        assert_eq!(
            run.settle_node_gold(ROUTE[6], 0, NodeResult::Loss)
                .streak_gold,
            1
        );
        assert_eq!(
            run.settle_node_gold(ROUTE[4], 0, NodeResult::Win).total(),
            0
        );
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
            run.set_coins(55);
            assert_eq!(
                run.settle_node_gold(node, 50, NodeResult::Loss),
                NodeGold {
                    base,
                    interest,
                    streak_gold: 0,
                    streak_after: 0
                },
                "{}",
                node.id
            );
            assert_eq!(run.coins(), 55 + base + interest);
        }
    }

    #[test]
    fn interest_uses_whole_tens_and_caps_at_five() {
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
                NodeGold::for_node(
                    ROUTE[2],
                    balance,
                    NodeResult::Loss,
                    0,
                    StreakBonuses::default()
                ),
                NodeGold {
                    base: 5,
                    interest,
                    streak_gold: 0,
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
                crystal_kinds: 0,
            },
            pool,
        );
        save.set_coins(20);
        let mut refresh = save.clone();
        refresh.buy_shop_refresh(|_| 0).unwrap();
        let opening = refresh.coins();
        assert_eq!(opening, 18);
        assert_eq!(
            save.settle_node_gold(ROUTE[2], 20, NodeResult::Loss)
                .total(),
            7
        );
        // 独立收益使当前余额又达到 20，利息仍按开战时的 18 算。
        refresh.set_coins(opening + 2);
        assert_eq!(
            refresh
                .settle_node_gold(ROUTE[2], opening, NodeResult::Loss)
                .total(),
            6
        );
        assert_eq!((save.coins(), refresh.coins()), (27, 26));
    }
}
