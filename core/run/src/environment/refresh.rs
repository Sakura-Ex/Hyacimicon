use crate::event::RunEvent;
use crate::{PurchaseError, RunState, SHOP_REFRESH_PRICE};
use crate::{RefreshPayment, RefreshPreview};

/// 106 的两种手动刷新口径，均不计入场自动发牌。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountedRefreshes {
    PaidOnly,
    AllManual,
}

pub(crate) struct RefreshPurchase {
    pub(crate) preview: RefreshPreview,
    projectors: u32,
    payment: crate::transaction::Prepared,
}

impl RefreshPurchase {
    pub(crate) fn apply(self, run: &mut RunState) {
        self.payment.commit(run);
        run.dispatch(RunEvent::ManualRefresh {
            payment: self.preview.payment,
            projectors: self.projectors,
        });
    }
}

impl RunState {
    /// 106 和 120 距一次性奖励的剩余次数，领奖后为 0。其他环境返回 None。
    pub fn refreshes_until_reward(&self) -> Option<u8> {
        self.effects.environment_goal()
    }

    /// 普通手动刷新实际要扣的金币，不含另行传入的价格优惠。
    pub fn shop_refresh_price(&self) -> u32 {
        self.refresh_payment(SHOP_REFRESH_PRICE).charge()
    }

    fn refresh_payment(&self, price: u32) -> RefreshPayment {
        if price == 0 {
            return RefreshPayment::ZeroPrice;
        }
        if self.boosted_refreshes() > 0 {
            return RefreshPayment::ChamberCredit;
        }
        if self.effects.plane_credits() > 0 {
            return RefreshPayment::EnvironmentCredit;
        }
        if self.free_shop_refreshes() > 0 {
            return RefreshPayment::ShopCredit;
        }
        let price = if price == SHOP_REFRESH_PRICE
            && self.financing_refreshes_left().is_some_and(|left| left > 0)
        {
            3
        } else {
            price
        };
        RefreshPayment::Coins(self.effects.manual_price(price))
    }

    /// 按当前优惠和免费次数预览一次手动刷新。传入折扣后的标价或 [SHOP_REFRESH_PRICE]。
    /// 预览先检查支付能力，再计算本次奖励，保留货架、随机源和免费次数。
    ///
    /// ```
    /// use run_core::{CardPool, CharacterCatalog, CharacterSpec, Layout, RunState, SHOP_REFRESH_PRICE};
    /// let catalog = CharacterCatalog::new([vec![CharacterSpec { max_stars: 3 }], vec![], vec![], vec![], vec![]]);
    /// let mut run = RunState::with_card_pool(Layout { offers: 1, field: 1, bench: 1 }, CardPool::new(catalog.into()));
    /// run.set_coins(10);
    /// let preview = run.preview_shop_refresh(SHOP_REFRESH_PRICE).unwrap();
    /// assert_eq!((preview.balance, preview.interest, run.coins()), (8, 0, 10));
    /// ```
    pub fn preview_shop_refresh(&self, price: u32) -> Result<RefreshPreview, PurchaseError> {
        Ok(self.manual_refresh_purchase(price)?.preview)
    }

    /// 先检查本次能否付款，再核对一次性奖励。实际刷新在发牌前一起提交余额和计数。
    pub(crate) fn manual_refresh_purchase(
        &self,
        price: u32,
    ) -> Result<RefreshPurchase, PurchaseError> {
        self.require_shop_ready()?;
        if self.shop_actions_blocked() || self.market_refreshes().is_some() {
            return Err(PurchaseError::ShopBlocked);
        }
        if self.card_pool().is_none() {
            return Err(PurchaseError::MissingCardPool);
        }
        let payment = self.refresh_payment(price);
        let charge = payment.charge();
        if self.coins() < charge {
            return Err(PurchaseError::InsufficientCoins);
        }
        let payout = self.effects.refresh_payout(payment);
        let bonus = payout.gold;
        let shop_xp = if charge > 0 {
            u32::from(self.effects.shop().paid_xp) + u32::from(self.chamber_rank() >= 1)
        } else {
            0
        };
        let plan = crate::transaction::Changes {
            spend: charge,
            xp: shop_xp,
            gold: bonus,
            use_refresh: payment == RefreshPayment::ShopCredit,
            ..Default::default()
        }
        .prepare(self);
        let balance = plan.balance();
        Ok(RefreshPurchase {
            preview: RefreshPreview {
                balance,
                payment,
                bonus,
                shop_xp,
                employee_projector: payout.projectors > 0,
                interest: self.interest_for(balance),
            },
            projectors: payout.projectors,
            payment: plan,
        })
    }
}
