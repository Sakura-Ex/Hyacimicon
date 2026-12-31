//! 运营资源和发牌规则。固定数值按来源合并，各次升级的随机奖励在同一操作末尾结算。
use super::{Effects, RunState, Variable};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
pub(crate) struct CuratedShop {
    pub count: u8,
    pub cost: u8,
    pub gold: u8,
}
/// 购买与刷新读取的定价规则，升级奖励按同一等级先发牌再招募。
#[derive(Clone, Debug, Default)]
pub(crate) struct ShopRules {
    pub equipment_sales: bool,
    pub shared_aha: Option<u8>,
    pub spotlight_rolls: u32,
    pub cap: Option<u8>,
    pub interest_rolls: Vec<u8>,
    pub level_cap: Option<u8>,
    pub no_interest: bool,
    pub discount: [u8; 11],
    pub xp_payment: Option<crate::ShopXpPrice>,
    pub paid_xp: u8,
    pub refund_chance: u8,
    pub level_gold: u32,
    pub level_energy: u32,
    pub steal: u8,
    pub(super) level_recruits: Vec<LevelRecruit>,
    pub promote: bool,
    pub curated: Option<CuratedShop>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LevelRecruit {
    pub offset: u8,
    pub stars: u8,
}

/// 战前重算难度和路线，战后分别计算生命、连胜收入及掉落。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NodeRules {
    pub boss_heal: u32,
    pub battle_heal: u32,
    pub encounter_rewards: crate::reward::RewardMultiplier,
    pub encounter_upgrade: u8,
    pub extreme_encounters: bool,
    pub auto_investment: Option<crate::environment::InvestmentQuality>,
    pub disable_right_affix: bool,
    pub mining: u8,
    pub loss_factor: u8,
    pub route_threshold: Option<u8>,
    pub streak_multiplier: u8,
    pub streak_difficulty: bool,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum ShopReward {
    Steal {
        level: u8,
        count: u8,
    },
    Recruit {
        cost: u8,
        stars: u8,
    },
    Promote,
    BasicEquipment(u32),
    InterestRolls {
        coins: u32,
        percent: u8,
    },
    CopyRolls {
        character: crate::CharacterId,
        count: u32,
        percent: u8,
    },
}
#[derive(Default, Clone, Debug)]
pub(super) struct Pending {
    pub shop: VecDeque<ShopReward>,
    pub open_shop: bool,
    pub crystals: Vec<u32>,
    pub expiry: Option<Variable>,
    pub employees: bool,
}
impl Effects {
    pub(crate) fn shop(&self) -> &ShopRules {
        &self.bindings.shop
    }
    pub(crate) fn node(&self) -> &NodeRules {
        &self.bindings.node
    }
    pub(crate) fn earned_interest(&mut self, coins: u32) {
        if coins == 0 {
            return;
        }
        for &percent in &self.bindings.shop.interest_rolls {
            self.pending
                .shop
                .push_back(ShopReward::InterestRolls { coins, percent });
        }
    }
    pub(crate) fn enqueue_shop(&mut self, reward: ShopReward) {
        self.pending.shop.push_back(reward);
    }
    pub(crate) fn next_shop_reward(&mut self) -> Option<ShopReward> {
        self.pending.shop.pop_front()
    }
    pub(crate) fn take_curated_shop(&mut self, plane: bool) -> Option<CuratedShop> {
        let open = std::mem::take(&mut self.pending.open_shop);
        self.bindings.shop.curated.filter(|_| open || plane)
    }
    pub(crate) fn level_gold(&self, levels: u8) -> u32 {
        self.shop().level_gold.saturating_mul(levels.into())
    }
    pub(super) fn level_rewards(&mut self, old: u8, level: u8) {
        let rules = &self.bindings.shop;
        if rules.steal == 0 && rules.level_recruits.is_empty() {
            return;
        }
        for next in old + 1..=level {
            if rules.steal > 0 {
                self.pending.shop.push_back(ShopReward::Steal {
                    level: next,
                    count: rules.steal,
                });
            }
            for &LevelRecruit { offset, stars } in &rules.level_recruits {
                self.pending.shop.push_back(ShopReward::Recruit {
                    cost: next.saturating_sub(offset).clamp(1, 5),
                    stars,
                });
            }
        }
    }
}
impl RunState {
    /// 当前利息上限。买断制优先，其余策略取较高上限。
    pub fn interest_cap(&self) -> u32 {
        let r = self.effects.shop();
        if r.no_interest {
            0
        } else {
            r.cap.map_or(
                crate::generated_run_catalog::economy::INTEREST_CAP,
                u32::from,
            )
        }
    }
    /// 给定可计息余额，计入已选策略的上限。
    pub fn interest_for(&self, coins: u32) -> u32 {
        (coins / crate::generated_run_catalog::economy::INTEREST_STEP).min(self.interest_cap())
    }
    /// 有随机结果尚未发放时，调用 resolve_shop_rewards 并传入本次随机源。
    pub fn has_pending_shop_rewards(&self) -> bool {
        !self.effects.pending.shop.is_empty()
    }

    pub(crate) fn enter_contracts(&mut self, reward_node: bool) {
        if std::mem::take(&mut self.effects.pending.employees) {
            self.clear_employee_projectors();
        }
        if reward_node {
            for orb in std::mem::take(&mut self.effects.pending.crystals) {
                self.request_crystal(crate::CrystalQuality::Rainbow, Some(orb));
            }
        }
    }
    /// 限时刷新剩余的备战毫秒。到期后保留之后新获得的刷新次数。
    pub fn refresh_time_left(&self) -> Option<u32> {
        self.effects
            .pending
            .expiry
            .map(|id| self.effects.vars.read(id))
    }
    pub(crate) fn elapse_free_refreshes(&mut self, ms: u32) {
        if let Some(id) = self.effects.pending.expiry {
            let left = self.effects.vars.read(id).saturating_sub(ms);
            self.effects.vars.set(id, left);
            if left == 0 {
                self.effects.pending.expiry = None;
                self.clear_shop_refreshes();
            }
        }
    }
}
