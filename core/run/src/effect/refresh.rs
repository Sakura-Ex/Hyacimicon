//! 商店手刷先按付款方式报价，再随交易提交进度。自动发牌与候选菜单刷新不经过这里。
use super::{EffectSource, Effects, Variable};
use crate::{
    environment::{CountedRefreshes, UnusedRefreshes},
    shop::RefreshPayment,
};

/// 单个来源的一次性手刷目标。达标后的最高价从下一次手刷开始生效。
#[derive(Clone, Copy, Debug)]
pub(crate) struct RefreshGoal {
    pub scope: CountedRefreshes,
    pub count: u8,
    pub gold: u8,
    pub projector: bool,
    pub price_after: Option<u32>,
}

impl RefreshGoal {
    fn counts(self, payment: RefreshPayment) -> bool {
        self.scope == CountedRefreshes::AllManual || payment.charge() > 0
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    pub source: EffectSource,
    pub rule: RefreshGoal,
    pub left: Variable,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PlaneCredits {
    pub active: bool,
    pub grants: [u8; 3],
    pub policy: UnusedRefreshes,
    pub remaining: Variable,
}

#[derive(Default)]
pub(crate) struct RefreshPayout {
    pub gold: u32,
    pub projectors: u32,
}

impl Effects {
    pub(crate) fn grant_plane_credits(&mut self, plane: usize) {
        for entry in &self.bindings.triggers.plane_credits {
            let n = if entry.active {
                entry.grants[plane].into()
            } else {
                0
            };
            match entry.policy {
                UnusedRefreshes::Carry => self.vars.add(entry.remaining, n),
                UnusedRefreshes::Expire => self.vars.set(entry.remaining, n),
            }
        }
    }
    pub(crate) fn clear_plane_credits(&mut self) {
        for entry in &self.bindings.triggers.plane_credits {
            self.vars.set(entry.remaining, 0);
        }
    }

    pub(crate) fn plane_credits(&self) -> u32 {
        self.bindings
            .triggers
            .plane_credits
            .iter()
            .filter(|entry| entry.active)
            .fold(0u32, |n, entry| {
                n.saturating_add(self.vars.read(entry.remaining))
            })
    }

    /// 环境 106 和 120 距一次性奖励的剩余刷新次数。领奖后为 0，其他环境返回 None。
    pub fn refreshes_until_reward(&self) -> Option<u8> {
        self.bindings
            .triggers
            .refresh_goals
            .iter()
            .find(|g| matches!(g.source, EffectSource::Environment(_)))
            .map(|g| self.vars.read(g.left) as u8)
    }

    pub(crate) fn manual_price(&self, price: u32) -> u32 {
        self.bindings
            .triggers
            .refresh_goals
            .iter()
            .filter(|goal| self.vars.read(goal.left) == 0)
            .filter_map(|goal| goal.rule.price_after)
            .fold(price, u32::min)
    }

    pub(crate) fn refresh_payout(&self, payment: RefreshPayment) -> RefreshPayout {
        let mut payout = RefreshPayout::default();
        for goal in &self.bindings.triggers.refresh_goals {
            if self.vars.read(goal.left) == 1 && goal.rule.counts(payment) {
                payout.gold = payout.gold.saturating_add(goal.rule.gold.into());
                payout.projectors = payout
                    .projectors
                    .saturating_add(u32::from(goal.rule.projector));
            }
        }
        payout
    }

    pub(crate) fn commit_manual_refresh(&mut self, payment: RefreshPayment) {
        let triggers = &self.bindings.triggers;
        if payment == RefreshPayment::EnvironmentCredit
            && let Some(entry) = triggers
                .plane_credits
                .iter()
                .find(|entry| entry.active && self.vars.read(entry.remaining) > 0)
        {
            self.vars.tick(entry.remaining);
        }
        for goal in &triggers.refresh_goals {
            if goal.rule.counts(payment) {
                self.vars.tick(goal.left);
            }
        }
    }
}

#[cfg(test)]
mod tests;
