use super::Effect;
use crate::{Consumable, PurchaseError, RunState, SHOP_REFRESH_PRICE};

/// 106 的两种手动刷新口径，均不计入场自动发牌。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountedRefreshes {
    PaidOnly,
    AllManual,
}

pub(crate) struct RefreshPurchase {
    balance: u32,
    next: Option<Effect>,
    projector: bool,
}

impl RefreshPurchase {
    pub(crate) fn apply(self, run: &mut RunState) {
        run.coins = self.balance;
        if let (Some(active), Some(next)) = (&mut run.environment, self.next) {
            active.effect = next;
        }
        if self.projector {
            run.grant_consumable(Consumable::EmployeeProjector);
        }
    }
}

impl RunState {
    pub(crate) fn environment_free_refreshes(&self) -> u8 {
        match self.environment.as_ref().map(|active| &active.effect) {
            Some(Effect::FreeRefreshes { remaining, .. }) => *remaining,
            _ => 0,
        }
    }

    /// 106 和 120 距一次性奖励的剩余次数，领奖后为 0。其他环境返回 None。
    pub fn refreshes_until_reward(&self) -> Option<u8> {
        match self.environment.as_ref()?.effect {
            Effect::SecondHand { left, .. } | Effect::LongTerm { left } => Some(left),
            _ => None,
        }
    }

    /// 普通手动刷新实际要扣的金币，不含另行传入的价格优惠。
    pub fn shop_refresh_price(&self) -> u32 {
        if self.free_shop_refreshes() > 0 {
            0
        } else {
            self.refresh_charge(SHOP_REFRESH_PRICE)
        }
    }

    fn refresh_charge(&self, price: u32) -> u32 {
        match self.environment.as_ref().map(|active| &active.effect) {
            Some(Effect::FreeRefreshes { remaining: 1.., .. }) => 0,
            Some(Effect::LongTerm { left: 0 }) => price.min(1),
            _ => price,
        }
    }

    /// 先检查本次能否付款，再核对一次性奖励。发牌成功后才提交余额和计数。
    pub(crate) fn manual_refresh_purchase(
        &self,
        price: u32,
    ) -> Result<RefreshPurchase, PurchaseError> {
        let charge = self.refresh_charge(price);
        let balance = self
            .coins
            .checked_sub(charge)
            .ok_or(PurchaseError::InsufficientCoins)?;
        let mut next = self
            .environment
            .as_ref()
            .and_then(|active| match &active.effect {
                effect @ (Effect::FreeRefreshes { .. }
                | Effect::SecondHand { .. }
                | Effect::LongTerm { .. }) => Some(effect.clone()),
                _ => None,
            });
        let mut projector = false;
        let mut bonus = 0;
        match &mut next {
            Some(Effect::FreeRefreshes { remaining, .. }) if price > 0 && *remaining > 0 => {
                *remaining -= 1;
            }
            Some(Effect::LongTerm { left }) if charge > 0 && *left > 0 => {
                *left -= 1;
                if *left == 0 {
                    bonus = 20;
                }
            }
            Some(Effect::SecondHand { left, scope })
                if *left > 0 && (charge > 0 || *scope == CountedRefreshes::AllManual) =>
            {
                *left -= 1;
                if *left == 0 {
                    bonus = 30;
                    projector = true;
                    if self.employee_projector_uses() == u32::MAX {
                        return Err(PurchaseError::RewardOverflow);
                    }
                }
            }
            _ => {}
        }
        let balance = balance
            .checked_add(bonus)
            .ok_or(PurchaseError::RewardOverflow)?;
        Ok(RefreshPurchase {
            balance,
            next,
            projector,
        })
    }
}
