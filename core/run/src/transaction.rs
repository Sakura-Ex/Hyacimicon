//! 各类操作的预检与提交。
//!
//! 用 [`crate::RunState::economy`] 读取 [`Economy`]。准备购买经验时，先取
//! [`crate::RunState::shop_xp_price`] 核对金币或生命成本，再调用 [`crate::RunState::buy_shop_xp`]。
//! 买牌、手刷与经验购买以支付前的资源判断能否成交，发奖后再读取余额和等级。
mod grant;
use crate::{
    RunState,
    affix::{BAD_START, FINANCING_CRISIS, GROWING_PAINS},
    effect::ShopReward,
    generated_run_catalog::economy::XP_PER_PURCHASE,
    shop::{BuyXpError, PurchaseError, SHOP_XP_PRICE},
};
pub(crate) use grant::ExtraChoice;

/// 本次购买经验支付的资源和数量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopXpPrice {
    /// 从余额支付指定数量的金币。
    Coins(u32),
    /// 按战斗外扣血规则支付指定点数的生命。
    Health(u32),
}

const NORMAL_LEVEL_CAP: u8 = 10;

/// 本局的金币、商店升级进度与普通刷新次数。跨来源的支付由 [`crate::RunState`] 合并结算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Economy {
    coins: u32,
    level: u8,
    experience: u32,
    refreshes: u32,
    financing_left: u8,
}

impl Economy {
    pub(crate) fn new() -> Self {
        Self {
            coins: 0,
            level: 1,
            experience: 0,
            refreshes: 0,
            financing_left: 0,
        }
    }

    pub(crate) fn count_manual_refresh(&mut self) {
        self.financing_left = self.financing_left.saturating_sub(1);
    }

    /// 当前可用于交易的金币余额。
    pub fn coins(&self) -> u32 {
        self.coins
    }

    pub(crate) fn credit(&mut self, gold: u32) {
        self.coins = self.coins().saturating_add(gold);
    }

    /// 当前商店等级，用于选择发牌概率与升级门槛。
    pub fn level(&self) -> u8 {
        self.level
    }

    /// 当前等级已积累的经验。升级时扣除该级门槛，满级时清零。
    pub fn experience(&self) -> u32 {
        self.experience
    }

    pub(crate) fn grant_free_refreshes(&mut self, count: u32) {
        self.refreshes = self.refreshes.saturating_add(count);
    }

    fn advance(&mut self, amount: u32, cap: u8, difficulty: crate::Difficulty) {
        if amount == 0 || self.level >= cap {
            return;
        }
        let mut xp = u64::from(self.experience) + u64::from(amount);
        let curve = difficulty.xp_curve();
        while self.level < cap {
            let required = u64::from(curve[usize::from(self.level - 1)]);
            if xp < required {
                break;
            }
            xp -= required;
            self.level += 1;
        }
        self.experience = if self.level == cap { 0 } else { xp as u32 };
        if self.level >= 9 {
            self.financing_left = 0;
        }
    }
}

/// 同一次操作的收支。付款资格按操作前余额判断。
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) spend: u32,
    pub(crate) gold: u32,
    pub(crate) xp: u32,
    pub(crate) refreshes: u32,
    pub(crate) use_refresh: bool,
}

pub(crate) struct Prepared {
    next: Economy,
    spend: u32,
}

impl Prepared {
    pub(crate) fn balance(&self) -> u32 {
        self.next.coins
    }
    pub(crate) fn commit(self, run: &mut RunState) {
        let level = run.economy.level();
        run.economy = self.next;
        run.effects.record_spending(self.spend);
        if self.next.level > level {
            run.level_changed(level, self.next.level);
        }
    }
}

impl Changes {
    /// 调用方已检查可用余额和免费次数。按支付、发放、升级的顺序合并变化。
    pub(crate) fn prepare(self, run: &RunState) -> Prepared {
        self.prepare_with_balance(run, run.economy.coins())
    }

    // 资源交换可以指定新的起始余额，只有真实付款参与购物支出累计。
    fn prepare_with_balance(self, run: &RunState, balance: u32) -> Prepared {
        let mut next = run.economy;
        next.refreshes = next
            .refreshes
            .saturating_sub(u32::from(self.use_refresh))
            .saturating_add(self.refreshes);
        next.advance(self.xp, run.shop_level_cap(), run.shop.difficulty());
        let reward = run.effects.level_income(run.economy.level(), next.level);
        next.coins = balance
            .saturating_sub(self.spend)
            .saturating_add(self.gold)
            .saturating_add(reward);
        Prepared {
            next,
            spend: self.spend,
        }
    }
}

impl RunState {
    pub(crate) fn apply_opening_affixes(&mut self) {
        if self
            .environment()
            .is_some_and(|env| env.opening_affix(BAD_START))
        {
            self.spend_health(20);
        }
        if self.has_affix(FINANCING_CRISIS) {
            self.economy.financing_left = 30;
        }
    }

    /// 「融资危机」还需手动刷新的次数，含免费刷新。达到 9 级后返回 0，词缀失效时返回 None。
    pub fn financing_refreshes_left(&self) -> Option<u8> {
        self.has_affix(FINANCING_CRISIS)
            .then_some(self.economy.financing_left)
    }

    /// 恢复局面余额，保留消费记录。
    pub fn set_coins(&mut self, coins: u32) {
        self.economy.coins = coins;
    }

    // 交换不记作购物消费。新余额取交换前生命，生命按存活下限和上限截断。
    fn exchange_balance(&self, health: &mut crate::Health) -> u32 {
        health.current = self.economy.coins().max(1).min(health.maximum);
        self.health.current
    }

    pub(crate) fn exchange_health_and_coins(&mut self) {
        let mut health = self.health;
        let balance = self.exchange_balance(&mut health);
        let loss = self.health.current.saturating_sub(health.current);
        self.health = health;
        let gold = self.queue_loss_rewards(loss);
        Changes {
            gold,
            ..Default::default()
        }
        .prepare_with_balance(self, balance)
        .commit(self);
    }

    // 非战斗扣血与其他交易共用消耗计数。随机装备在操作结束时由调用方的随机源发放。
    fn queue_loss_rewards(&mut self, loss: u32) -> u32 {
        let claim = self.record_health_loss(loss, self.health.current);
        let gold = self.effects.loss_gold(loss).saturating_add(claim);
        let count = self.effects.consume_loss(loss);
        if count != 0 {
            self.effects.enqueue_shop(ShopReward::BasicEquipment(count));
        }
        gold
    }

    pub(crate) fn spend_health(&mut self, cost: u32) {
        let loss = self.health.lose_outside_battle(cost);
        let gold = self.queue_loss_rewards(loss);
        self.economy.credit(gold);
    }

    pub(crate) fn pay_checked(&mut self, price: u32) {
        self.economy.coins = self.economy.coins.saturating_sub(price);
        self.effects.record_spending(price);
    }

    pub(crate) fn pay_for_units(
        &mut self,
        cost: u8,
        count: u32,
        spend: u32,
    ) -> Result<(), PurchaseError> {
        if self.economy.coins() < spend {
            return Err(PurchaseError::InsufficientCoins);
        }
        let (mut gold, xp) = self.effects.purchase_rewards(cost, count);
        if cost == 5 {
            gold = gold.saturating_add(
                self.shop
                    .effects()
                    .cashback_purchases
                    .min(count)
                    .saturating_mul(2),
            );
        }
        let plan = Changes {
            spend,
            gold,
            xp,
            ..Changes::default()
        }
        .prepare(self);
        plan.commit(self);
        self.effects.commit_purchase(cost, count);
        Ok(())
    }

    // 经验十人档直接突破自然上限，仍遵守投资指定的上限。跨级奖励统一按旧等级结算。
    pub(crate) fn ascend_shop(&mut self) {
        let old = self.economy.level();
        let next = self.effects.shop().level_cap.unwrap_or(11);
        self.economy.credit(99);
        if next > old && self.set_shop_progress(next, 0) {
            let income = self.effects.level_income(old, next);
            self.economy.credit(income);
            self.level_changed(old, next);
        }
    }

    /// 本局自然升级的上限。幻月游戏经验十人档可直接到达 11 级。
    pub fn shop_level_cap(&self) -> u8 {
        self.effects
            .shop()
            .level_cap
            .unwrap_or(NORMAL_LEVEL_CAP)
            .max(self.economy.level())
    }

    /// 当前等级升到下一级需要的总经验。到顶后返回 None。
    pub fn shop_xp_to_next(&self) -> Option<u32> {
        if self.economy.level() >= self.shop_level_cap() {
            return None;
        }
        self.shop.difficulty().xp_to_next(self.economy.level())
    }

    pub(crate) fn enforce_level_cap(&mut self, cap: u8) {
        if self.economy.level() >= cap {
            self.economy.level = cap;
            self.economy.experience = 0;
            self.sync_field_slots();
        }
    }

    /// 恢复有效的等级与经验。人口减少时阵容留在场上，超出人数通过 [Self::field_overflow] 查看。
    pub fn set_shop_progress(&mut self, level: u8, experience: u32) -> bool {
        if !(1..=11).contains(&level)
            || self
                .effects
                .shop()
                .level_cap
                .is_some_and(|limit| level > limit || (level == limit && experience > 0))
        {
            return false;
        }
        self.economy.level = level;
        self.economy.experience = experience;
        if level >= 9 {
            self.economy.financing_left = 0;
        }
        self.sync_field_slots();
        true
    }

    /// 增加经验并返回结算后的（等级，当前级经验）。升级金币达到上限时封顶。
    /// 随机奖励通过 [Self::resolve_shop_rewards] 结算。
    pub fn add_shop_xp(&mut self, amount: u32) -> (u8, u32) {
        self.grant_income(0, amount);
        (self.economy.level(), self.economy.experience())
    }

    pub(crate) fn grant_income(&mut self, gold: u32, xp: u32) {
        Changes {
            gold,
            xp,
            ..Default::default()
        }
        .prepare(self)
        .commit(self);
    }

    /// 当前投资组合下购买一次经验的价格。生命支付优先于金币折扣。
    /// 按生命计价时，保留最后 1 点生命后须能足额支付。
    pub fn shop_xp_price(&self) -> ShopXpPrice {
        let discount = self.effects.shop().discount[usize::from(self.economy.level() - 1)];
        self.xp_price_at(SHOP_XP_PRICE.saturating_sub(discount.into()))
    }
    fn xp_price_at(&self, coins: u32) -> ShopXpPrice {
        self.effects
            .shop()
            .xp_payment
            .unwrap_or(ShopXpPrice::Coins(coins))
    }
    /// 按当前标价成功购买经验后，「成长的烦恼」会额外扣除的金币。只剩标价时仍可购买。
    pub fn shop_xp_coin_loss(&self) -> u32 {
        self.xp_coin_loss_at(self.shop_xp_price())
    }

    fn xp_coin_loss_at(&self, price: ShopXpPrice) -> u32 {
        let payment = match price {
            ShopXpPrice::Coins(amount) => amount,
            ShopXpPrice::Health(_) => 0,
        };
        u32::from(
            self.economy.level() >= 8
                && self.economy.coins() > payment
                && self.has_affix(GROWING_PAINS),
        )
    }

    /// 按当前价格购买经验。需要发牌时用 [Self::resolve_shop_rewards] 结算，或直接用 [Self::buy_shop_xp_with]。
    pub fn buy_shop_xp(&mut self) -> Result<(u8, u32), BuyXpError> {
        self.purchase_xp(self.shop_xp_price())
    }
    /// 指定最终金币价，零表示免费。按生命计价时仍支付完整的生命价格。
    pub fn buy_shop_xp_at(&mut self, price: u32) -> Result<(u8, u32), BuyXpError> {
        self.purchase_xp(self.xp_price_at(price))
    }
    /// 按当前价格购买并结算本次升级和购买引起的发牌。
    ///
    /// 达到等级上限或支付能力不足时，保留当前状态和随机源。
    /// 随机源接收正整数上界，返回从零开始且小于上界的下标。
    ///
    /// ```
    /// use run_core::{Layout, RunState, board::CharacterCatalog, transaction::ShopXpPrice};
    /// let catalog = CharacterCatalog::new(std::array::from_fn(|_| vec![]));
    /// let mut run = RunState::empty(Layout { offers: 5, field: 1, bench: 1 }, catalog.into());
    /// run.set_coins(10);
    /// run.set_shop_progress(4, 5);
    /// assert_eq!(run.shop_xp_price(), ShopXpPrice::Coins(4));
    /// assert_eq!(run.buy_shop_xp_with(|_| 0), Ok((5, 3)));
    /// assert_eq!(run.economy().coins(), 6);
    /// assert!(!run.effects().has_pending_shop_rewards());
    /// ```
    pub fn buy_shop_xp_with(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(u8, u32), BuyXpError> {
        let result = self.buy_shop_xp()?;
        self.resolve_shop_rewards(below);
        Ok(result)
    }
    fn purchase_xp(&mut self, price: ShopXpPrice) -> Result<(u8, u32), BuyXpError> {
        if self.effects.has_pending_shop_rewards() {
            return Err(BuyXpError::PendingShopRewards);
        }
        if self.economy.level() >= self.shop_level_cap() {
            return Err(BuyXpError::AtLevelCap);
        }
        let mut changes = Changes {
            xp: XP_PER_PURCHASE + self.companion.xp(),
            ..Default::default()
        };
        match price {
            ShopXpPrice::Coins(n) => {
                if self.economy.coins() < n {
                    return Err(BuyXpError::InsufficientCoins);
                }
                changes.spend = n;
            }
            ShopXpPrice::Health(n) => {
                let mut health = self.health;
                if health.lose_outside_battle(n) != n {
                    return Err(BuyXpError::InsufficientHealth);
                }
                self.health = health;
                changes.gold = self.queue_loss_rewards(n);
            }
        }
        // 按购买前的等级和付完标价后的余额计算。损失不计入购物支出，也不抵扣升级奖励。
        let loss = self.xp_coin_loss_at(price);
        changes.prepare(self).commit(self);
        self.economy.coins = self.economy.coins.saturating_sub(loss);
        if self.effects.shop().promote {
            self.effects.enqueue_shop(ShopReward::Promote);
        }
        Ok((self.economy.level(), self.economy.experience()))
    }
    pub(crate) fn clear_shop_refreshes(&mut self) {
        self.economy.refreshes = 0;
        self.effects.clear_plane_credits();
    }

    /// 合计常驻和当前位面的普通免费手刷次数。环境与商会的专用次数另行结算。
    pub fn free_shop_refreshes(&self) -> u32 {
        self.economy
            .refreshes
            .saturating_add(self.effects.plane_credits())
    }

    pub(crate) fn elapse_free_refreshes(&mut self, ms: u32) {
        if self.effects.expire_refreshes(ms) {
            self.clear_shop_refreshes();
        }
    }
}
