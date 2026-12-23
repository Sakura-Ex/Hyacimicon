use crate::{
    RunState,
    route::{FinishNodeError, NodeKind, RouteNode},
};

/// 除开局前两关和补给外的节点基础收入。
pub(crate) const STANDARD_NODE_GOLD: u32 = 5;

/// 已确认解锁的两项连胜金币加成。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreakBonuses {
    pub claims_business: bool,
    pub fantastic_animals: bool,
}

/// 普通战斗、遭遇和首领战的正式结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeResult {
    Win,
    Loss,
}

/// 已完成的节点事件。奖励关携带路线位置以区分开局金币档位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletedNode {
    Battle(NodeResult),
    Reward(RouteNode),
    TeaBreak,
    Supply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeSettlement {
    pub gold: NodeGold,
    /// 规则发放的经验；商店按自身等级上限入账。
    pub shop_xp: u32,
}

/// 本次金币明细和结算后的火热连胜数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeGold {
    pub base: u32,
    pub interest: u32,
    pub streak_gold: u32,
    pub miracle_gold: u32,
    pub crown_gold: u32,
    pub streak_after: u32,
}

impl NodeGold {
    pub fn total(self) -> u32 {
        self.base + self.interest + self.streak_gold + self.miracle_gold + self.crown_gold
    }
}

impl CompletedNode {
    // 未附带进度的胜利或奖励领取按已打满处理。正式路线传入实际完胜判定。
    fn assumed_perfect(self) -> bool {
        matches!(self, Self::Battle(NodeResult::Win) | Self::Reward(_))
    }

    fn settlement(
        self,
        opening_coins: u32,
        streak_before: u32,
        bonuses: StreakBonuses,
    ) -> NodeSettlement {
        let (base, shop_xp, streak_after) = match self {
            Self::Battle(NodeResult::Win) => (STANDARD_NODE_GOLD, 2, streak_before + 1),
            Self::Battle(NodeResult::Loss) => (STANDARD_NODE_GOLD, 2, 0),
            Self::Reward(node) => {
                debug_assert_eq!(node.kind, NodeKind::Reward);
                let base = match node.id {
                    "1-1" => 3,
                    "1-2" => 4,
                    _ => STANDARD_NODE_GOLD,
                };
                (base, 2, streak_before)
            }
            Self::TeaBreak => (STANDARD_NODE_GOLD, 0, streak_before),
            Self::Supply => {
                return NodeSettlement {
                    gold: NodeGold {
                        base: 0,
                        interest: 0,
                        streak_gold: 0,
                        miracle_gold: 0,
                        crown_gold: 0,
                        streak_after: streak_before,
                    },
                    shop_xp: 0,
                };
            }
        };
        let streak_gold = match streak_after {
            0 => u32::from(bonuses.claims_business),
            1 => 1,
            2..=4 => 2,
            6.. if bonuses.fantastic_animals => 4,
            _ => 3,
        };
        NodeSettlement {
            gold: NodeGold {
                base,
                interest: (opening_coins / 10).min(5),
                streak_gold,
                miracle_gold: 0,
                crown_gold: 0,
                streak_after,
            },
            shop_xp,
        }
    }
}

impl RunState {
    pub fn win_streak(&self) -> u32 {
        self.win_streak
    }

    pub fn set_streak_bonuses(&mut self, bonuses: StreakBonuses) {
        self.streak_bonuses = bonuses;
    }

    pub fn pending_champagne_gold(&self) -> u32 {
        self.battle_effects.champagne_gold
    }

    /// 简化结算将胜利和常规奖励领取视为完胜。含实际进度的战斗由路线结算。
    pub fn preview_node(&self, node: CompletedNode, opening_coins: u32) -> NodeSettlement {
        self.preview_with_perfect(node, opening_coins, node.assumed_perfect())
    }

    pub(super) fn preview_with_perfect(
        &self,
        node: CompletedNode,
        opening_coins: u32,
        perfect: bool,
    ) -> NodeSettlement {
        let mut payout = node.settlement(opening_coins, self.win_streak, self.streak_bonuses);
        if node != CompletedNode::Supply {
            payout.gold.crown_gold = self.preview_crown_gold();
        }
        if perfect {
            payout.gold.miracle_gold =
                self.battle_effects.champagne_gold + self.battle_effects.damage_gold;
        }
        payout
    }

    /// 与 preview_node 采用相同的完胜约定。无法保证人口和余额有效时使用 [Self::try_settle_node]。
    pub fn settle_node(&mut self, node: CompletedNode, opening_coins: u32) -> NodeSettlement {
        self.try_settle_node(node, opening_coins)
            .expect("node settlement exceeds the population or coin limit")
    }

    /// 按开战余额计算利息。战斗或奖励关超员、金币溢出时保留原状态。
    pub fn try_settle_node(
        &mut self,
        node: CompletedNode,
        opening_coins: u32,
    ) -> Result<NodeSettlement, FinishNodeError> {
        self.check_settlement_population(node)?;
        let payout = self.preview_node(node, opening_coins);
        self.coins
            .checked_add(payout.gold.total())
            .ok_or(FinishNodeError::BalanceOverflow)?;
        self.apply_settlement(node, payout, node.assumed_perfect());
        Ok(payout)
    }

    pub(crate) fn check_settlement_population(
        &self,
        node: CompletedNode,
    ) -> Result<(), FinishNodeError> {
        if matches!(node, CompletedNode::Battle(_) | CompletedNode::Reward(_))
            && self.over_population_limit()
        {
            return Err(FinishNodeError::PopulationExceeded);
        }
        Ok(())
    }

    /// 路线先核对本次节点收入和同时到期的奖励，再提交同一次预览。
    pub(crate) fn apply_settlement(
        &mut self,
        node: CompletedNode,
        payout: NodeSettlement,
        perfect: bool,
    ) {
        if node != CompletedNode::Supply {
            self.settle_crown_income();
        }
        self.coins += payout.gold.total();
        self.win_streak = payout.gold.streak_after;
        if matches!(node, CompletedNode::Battle(NodeResult::Win)) {
            self.grant_arena_reward();
        }
        self.add_shop_xp(payout.shop_xp);
        self.settle_shop_effects(node);
        self.close_trailblaze_shop();
        if matches!(node, CompletedNode::Battle(_) | CompletedNode::Reward(_)) {
            self.settle_battle_effects(node, perfect);
            self.settle_trailblaze();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CardPool, Layout, route::ROUTE};

    #[test]
    fn shop_xp_levels_exactly_and_carries_excess() {
        for (xp, remaining) in [(2, 0), (3, 1)] {
            let mut run = crate::tests::state();
            run.set_shop_progress(3, xp);
            let node = CompletedNode::Battle(NodeResult::Loss);
            assert_eq!(run.preview_node(node, 0).shop_xp, 2);
            assert_eq!((run.shop_level(), run.shop_experience()), (3, xp));
            assert_eq!(run.settle_node(node, 0).shop_xp, 2);
            assert_eq!((run.shop_level(), run.shop_experience()), (4, remaining));
        }
    }

    #[test]
    fn tea_break_preserves_reward_gold_and_skips_experience() {
        let mut run = crate::tests::state();
        run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
        let xp = (run.shop_level(), run.shop_experience());
        let normal = run.preview_node(CompletedNode::Reward(ROUTE[7]), 20);
        let tea = run.settle_node(CompletedNode::TeaBreak, 20);
        assert_eq!(tea.gold, normal.gold);
        assert_eq!((normal.shop_xp, tea.shop_xp, run.win_streak()), (2, 0, 1));
        run.settle_node(CompletedNode::Supply, 20);
        assert_eq!((run.shop_level(), run.shop_experience()), xp);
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
            let before = (run.coins(), run.win_streak());
            let preview = run.preview_node(node, 20);
            assert_eq!((run.coins(), run.win_streak()), before);
            let paid = run.settle_node(node, 20);
            assert_eq!(preview, paid);
            assert_eq!(
                (run.win_streak(), paid.gold.streak_gold),
                (expected_count, expected_gold)
            );
            assert_eq!(
                run.coins(),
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
                _ => CompletedNode::Battle(NodeResult::Loss),
            };
            run.set_coins(55);
            let payout = run.settle_node(event, 50);
            assert_eq!(payout.shop_xp, if base == 0 { 0 } else { 2 });
            assert_eq!(
                payout.gold,
                NodeGold {
                    base,
                    interest,
                    streak_gold: 0,
                    miracle_gold: 0,
                    crown_gold: 0,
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
                CompletedNode::Battle(NodeResult::Loss)
                    .settlement(balance, 0, StreakBonuses::default())
                    .gold,
                NodeGold {
                    base: 5,
                    interest,
                    streak_gold: 0,
                    miracle_gold: 0,
                    crown_gold: 0,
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
        let opening = refresh.coins();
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
        assert_eq!((save.coins(), refresh.coins()), (27, 26));
    }
}
