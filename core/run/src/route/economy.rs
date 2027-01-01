use crate::{
    RunState,
    generated_run_catalog::economy::{BOSS_BONUS_XP, INTEREST_CAP, INTEREST_STEP, WAVE_XP},
    route::{NodeKind, RouteNode},
};

/// 1-1 和 1-2 之后，推进倒计时的节点都发放这笔基础金币。
pub(crate) const STANDARD_BASE_GOLD: u32 = 5;

/// 已确认解锁的两项连胜金币加成。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreakBonuses {
    pub claims_business: bool,
    pub fantastic_animals: bool,
}

/// 普通战斗、遭遇和首领战的正式结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum NodeResult {
    Win,
    Loss,
}

/// 已完成的节点事件。奖励关携带路线位置以区分开局金币档位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletedNode {
    Battle(NodeResult),
    /// 首领战在基础经验上追加奖励，其余战后效果与普通战斗共用。
    Boss(NodeResult),
    Reward(RouteNode),
    TeaBreak,
    Supply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeSettlement {
    pub gold: NodeGold,
    /// 规则发放的经验；商店按自身等级上限入账。
    pub shop_xp: u32,
    /// 开拓银轨的战后收入。简化预览按羁绊档位计算，提交战果后包含燃料收入。
    pub trailblaze_power: u32,
    /// 本场未完美通关时，花园「看乐子」发放的免费商店刷新。
    pub garden_refreshes: u32,
}

/// 本次金币明细和结算后的火热连胜数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeGold {
    pub base: u32,
    pub interest: u32,
    pub streak_gold: u32,
    pub miracle_gold: u32,
    pub investment_gold: u32,
    /// 本场最终尝试抽到的战技点奖券金币。
    pub ticket_gold: u32,
    /// 首次降至 50 点以下的理赔。
    pub claims_gold: u32,
    pub streak_after: u32,
}

impl NodeGold {
    pub fn total(self) -> u32 {
        self.base
            .saturating_add(self.interest)
            .saturating_add(self.streak_gold)
            .saturating_add(self.miracle_gold)
            .saturating_add(self.investment_gold)
            .saturating_add(self.ticket_gold)
            .saturating_add(self.claims_gold)
    }
}

impl CompletedNode {
    // 未附带进度的胜利或奖励领取按已打满处理。正式路线传入实际完胜判定。
    fn assumed_perfect(self) -> bool {
        matches!(
            self,
            Self::Battle(NodeResult::Win) | Self::Boss(NodeResult::Win) | Self::Reward(_)
        )
    }

    fn settlement(
        self,
        interest: u32,
        streak_before: u32,
        bonuses: StreakBonuses,
        keep_streak: bool,
    ) -> NodeSettlement {
        let shop_xp = match self {
            Self::Supply | Self::TeaBreak => 0,
            Self::Boss(_) => WAVE_XP + BOSS_BONUS_XP,
            _ => WAVE_XP,
        };
        let (base, streak_after) = match self {
            Self::Battle(result) | Self::Boss(result) => {
                let streak = if result == NodeResult::Win {
                    streak_before.saturating_add(1)
                } else if keep_streak {
                    streak_before
                } else {
                    0
                };
                (STANDARD_BASE_GOLD, streak)
            }
            Self::Reward(node) => {
                debug_assert_eq!(node.kind, NodeKind::Reward);
                let base = match node.key {
                    super::NodeId(1, 1) => 3,
                    super::NodeId(1, 2) => 4,
                    _ => STANDARD_BASE_GOLD,
                };
                (base, streak_before)
            }
            Self::TeaBreak => (STANDARD_BASE_GOLD, streak_before),
            Self::Supply => {
                return NodeSettlement {
                    gold: NodeGold {
                        base: 0,
                        interest: 0,
                        streak_gold: 0,
                        miracle_gold: 0,
                        investment_gold: 0,
                        ticket_gold: 0,
                        claims_gold: 0,
                        streak_after: streak_before,
                    },
                    shop_xp,
                    trailblaze_power: 0,
                    garden_refreshes: 0,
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
                interest,
                streak_gold,
                miracle_gold: 0,
                investment_gold: 0,
                ticket_gold: 0,
                claims_gold: 0,
                streak_after,
            },
            shop_xp,
            trailblaze_power: 0,
            garden_refreshes: 0,
        }
    }
}

impl RunState {
    /// 按基础上限计算利息。含投资效果的结算使用 [crate::effect::Effects::interest_for]。
    pub fn interest_on(coins: u32) -> u32 {
        (coins / INTEREST_STEP).min(INTEREST_CAP)
    }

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
        let mut payout = node.settlement(
            self.effects.interest_for(opening_coins),
            self.win_streak,
            self.streak_bonuses,
            self.effects.modifiers().keep_streak.is_some(),
        );
        if matches!(
            node,
            CompletedNode::Battle(_) | CompletedNode::Boss(_) | CompletedNode::Reward(_)
        ) {
            payout.trailblaze_power = self.traits.trailblaze_income();
            if !perfect {
                payout.garden_refreshes = self.traits.garden_refreshes();
            }
        }
        if matches!(node, CompletedNode::Boss(NodeResult::Win)) {
            payout.gold.investment_gold = self.next_boss_gold();
        }
        payout.gold.streak_gold = payout
            .gold
            .streak_gold
            .saturating_mul(u32::from(self.effects.node().streak_multiplier.max(1)));
        if perfect {
            payout.gold.miracle_gold = self
                .battle_effects
                .champagne_gold
                .saturating_add(self.battle_effects.damage_gold);
        }
        payout
    }

    /// 与 preview_node 采用相同的完胜约定，以开战余额计算利息。
    pub fn settle_node(&mut self, node: CompletedNode, opening_coins: u32) -> NodeSettlement {
        let payout = self.preview_node(node, opening_coins);
        let heal = self.effects.battle_healing(node);
        if heal > 0 {
            self.health.current = self
                .health
                .current
                .saturating_add(heal)
                .min(self.health.maximum);
        }
        self.apply_settlement(node, payout, node.assumed_perfect());
        payout
    }

    /// 路线先核对本次节点收入和同时到期的奖励，再提交同一次预览。
    pub(crate) fn apply_settlement(
        &mut self,
        node: CompletedNode,
        payout: NodeSettlement,
        perfect: bool,
    ) {
        // 首领经验已计入预览，后续奖励与羁绊按同一场战斗结算一次。
        let node = match node {
            CompletedNode::Boss(result) => {
                self.finish_boss_rewards();
                CompletedNode::Battle(result)
            }
            other => other,
        };
        self.effects.earned_interest(payout.gold.interest);
        self.grant_income(payout.gold.total(), payout.shop_xp);
        self.win_streak = payout.gold.streak_after;
        if matches!(node, CompletedNode::Battle(NodeResult::Win)) {
            self.reward_streak();
        }

        self.settle_shop_effects(node);
        self.traits.close_trailblaze_shop();
        if matches!(node, CompletedNode::Battle(_) | CompletedNode::Reward(_)) {
            let rewards = self.battle_effects.settle(node, perfect);
            self.economy.grant_free_refreshes(3 * u32::from(rewards));
            for _ in 0..rewards {
                self.grant_reward_box(crate::items::EquipmentBoxKind::Basic);
            }
            self.traits.grant_trailblaze_power(payout.trailblaze_power);
            self.economy.grant_free_refreshes(payout.garden_refreshes);
        }
    }

    pub(crate) fn settle_shop_effects(&mut self, node: CompletedNode) {
        let ready = self
            .traits
            .moon_lord_progress()
            .is_some_and(|lord| lord.active);
        self.shop.settle(
            node,
            ready,
            self.board
                .fielded_units()
                .map(|id| self.units.get(id).character),
        );
    }
}

#[cfg(test)]
mod tests;
