//! 货架、发牌与刷新。买牌和合成共用同一份牌库预留。
//!
//! 按 [`Shop::offer`] 的原始下标区分角色、特殊商品和「卖掉了」。
//! 买牌用 [`RunState::buy_shop_offer`]，手动刷新前可用 [`RunState::preview_shop_refresh`] 预估实际扣款与利息。
//! [`RunState::refresh_shop`] 负责直接发牌，玩家付费手刷使用 [`RunState::buy_shop_refresh`]。
//!
//! # 预览一次手刷并核对余额
//!
//! ```
//! use run_core::{Layout, RunState, shop::{CardPool, SHOP_REFRESH_PRICE}};
//! use run_core::board::{CharacterCatalog, CharacterSpec};
//!
//! let card = CharacterSpec { max_stars: 3 };
//! let catalog = CharacterCatalog::new([vec![card], vec![], vec![], vec![], vec![]]);
//! let layout = Layout { offers: 1, field: 1, bench: 1 };
//! let mut run = RunState::with_card_pool(layout, CardPool::new(catalog.into()));
//! run.set_coins(12);
//! let preview = run.preview_shop_refresh(SHOP_REFRESH_PRICE)?;
//! assert_eq!(run.economy().coins(), 12);
//! run.buy_shop_refresh(|_| 0)?;
//! assert_eq!(run.economy().coins(), preview.balance);
//! assert!(run.shop().unit(0).is_some());
//! # Ok::<(), run_core::shop::PurchaseError>(())
//! ```
mod aha;
mod chamber;
mod difficulty;
mod division;
mod effects;
mod investment;
mod odds;
mod pool;
mod purchase;

pub use aha::{AhaProduct, AhaShopWeights, Miracle, ShopOffer};
pub use difficulty::{Difficulty, DifficultyStage};
pub use division::LevelRatios;
pub use effects::ShopEffects;
pub use pool::CardPool;

use crate::{
    CharacterId, Position, RunState, Unit, UnitId,
    board::{CharacterCost, ShopTier},
    event::RunEvent,
};

pub(crate) enum DealTarget {
    // 采购专员使用普通商店概率档，最高档包含七费阿哈。
    ShopTier(ShopTier),
    ExactCost(CharacterCost),
}

/// 定向发牌和普通发牌在预留之前确定抽取范围，库存计数与实际抽取共用该范围。
#[derive(Clone, Copy)]
enum DrawGroup {
    Tier(ShopTier),
    OriginalFive,
    OnlySeven,
    Empty,
}
impl DrawGroup {
    fn tier(self) -> ShopTier {
        match self {
            Self::Tier(tier) => tier,
            _ => ShopTier::FIVE,
        }
    }
}

/// 普通商店手动刷新一次的基础金币价格。实际扣款见 [`RunState::shop_refresh_price`]。
pub const SHOP_REFRESH_PRICE: u32 = crate::generated_run_catalog::economy::SHOP_REFRESH_PRICE;

/// 购买一次商店经验的基础金币价格。考虑支付方式和折扣时使用 [`RunState::shop_xp_price`]。
pub const SHOP_XP_PRICE: u32 = crate::generated_run_catalog::economy::SHOP_XP_PRICE;

/// 购买商店经验被拒绝的原因。失败时保留余额、生命和等级。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyXpError {
    /// 前一次交易还有升级或发牌奖励待结算。
    PendingShopRewards,
    /// 商店已达到当前局面的等级上限。
    AtLevelCap,
    /// 战斗外扣血规则允许支付的生命低于标价。
    InsufficientHealth,
    /// 当前金币不足以支付经验标价。
    InsufficientCoins,
}

/// 货位购买或手动刷新未完成的原因。先处理挂起的奖励，再按当前货架和余额重新选择。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseError {
    /// 前一次交易的奖励仍在队列中。
    PendingShopRewards,
    /// 当前效果禁止该交易，或伙伴已接管普通商店刷新。
    ShopBlocked,
    /// 下标越界、货位已空或商品与购买入口不符。
    EmptyOffer,
    /// 支付前的余额不足，购买后的返奖无法用于本次付款。
    InsufficientCoins,
    /// 购买后无法放入备战席，也无法通过合成腾出位置。
    BenchFull,
    /// 当前神迹编号缺少可执行的购买效果。
    UnsupportedMiracle,
    /// 满足神迹抽取或转换条件的候选不足。
    InsufficientCandidates,
    /// 神迹抽取收到越界下标，原货位、金币和候选角色保持不变。
    Draw(crate::choice::PoolError),
    /// 当前局面缺少发牌或转换所需的牌库。
    MissingCardPool,
}

/// 本次手动刷新的支付方式。零价优惠保留两类免费次数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshPayment {
    /// 从当前余额中扣除的金币数。
    Coins(u32),
    /// 使用环境提供的一次免费刷新。
    EnvironmentCredit,
    /// 千星商会六档专用手刷，独立于普通免费次数。
    ChamberCredit,
    /// 使用商店的一次普通免费刷新。
    ShopCredit,
    /// 本次标价为零，保留免费次数。
    ZeroPrice,
}

/// 刷新完成后立即开战时的经济预览。奖励在扣款后入账。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshPreview {
    /// 本次刷新的支付来源和应付金额。
    pub payment: RefreshPayment,
    /// 完成支付后立即返还的金币数。
    pub bonus: u32,
    /// 本次实际支付金币后获得的商店经验，满级时由商店封顶。
    pub shop_xp: u32,
    /// 本次手刷是否触发员工投影仪奖励。
    pub employee_projector: bool,
    /// 支付及即时返奖后的金币余额。
    pub balance: u32,
    /// 按预览余额开战可得的利息，单位为金币。
    pub interest: u32,
}

impl RefreshPayment {
    /// 本次实际扣款，未扣除返奖。
    pub fn charge(self) -> u32 {
        match self {
            Self::Coins(amount) => amount,
            _ => 0,
        }
    }
}

/// 本局的货架、锁店标记、难度和神迹进度。通过 [`crate::RunState::shop`] 读取，交易由局面统一结算。
#[derive(Clone, Debug)]
pub struct Shop {
    stage: DifficultyStage,
    offers: Box<[Option<CharacterId>]>,
    // 供不应求占据的原始货位。普通空格和已买走的商品都不在其中。
    sold_out: Vec<usize>,
    // 普通货架为空，出现二星商品时才按货位记录星级。
    offer_stars: Vec<u8>,
    // 六星商会在发牌时确定一星标价，阵容变化不重算已展示的价格。
    discounted: Vec<usize>,
    aha_offer: Option<AhaProduct>,
    aha_weights: [AhaShopWeights; 2],
    locked: bool,
    effects: ShopEffects,
    pub(crate) miracle_ready: bool,
    last_lineup: Vec<CharacterId>,
}

impl Shop {
    fn stars(&self, index: usize) -> u8 {
        self.offer_stars.get(index).copied().unwrap_or(1)
    }

    fn offered_unit(&self, index: usize, character: CharacterId) -> Unit {
        Unit {
            character,
            stars: self.stars(index),
        }
    }

    /// 先归还上轮库存，再按原始下标独立判定供不应求。所有发牌方式共用本轮占位。
    fn begin_refresh(
        &mut self,
        pool: &mut CardPool,
        shortage: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        for (index, &offer) in self.offers.iter().enumerate() {
            if let Some(id) = offer {
                pool.return_copies(id, self.offered_unit(index, id).copies());
            }
        }
        self.offers.fill(None);
        self.sold_out.clear();
        if shortage {
            self.sold_out
                .extend((0..self.offers.len()).filter(|_| below(10) == 0));
        }
        self.offer_stars.clear();
        self.discounted.clear();
        self.aha_offer = None;
        self.locked = false;
    }

    pub(crate) fn empty(size: usize) -> Self {
        Self {
            stage: Difficulty::A5.first_stage(),
            locked: false,
            effects: ShopEffects::default(),
            miracle_ready: false,
            last_lineup: Vec::new(),
            offer_stars: Vec::new(),
            discounted: Vec::new(),
            sold_out: Vec::new(),
            aha_offer: None,
            aha_weights: [AhaShopWeights::default(); 2],
            offers: vec![None; size].into(),
        }
    }

    fn price(&self, index: usize, mut unit: Unit, cost: CharacterCost) -> u32 {
        if self.discounted.contains(&index) {
            unit.stars = 1;
        }
        unit.purchase_price(cost)
    }

    /// 返回角色商品的定义和星级。空位、阿哈道具和神迹均返回 None。
    pub fn unit(&self, index: usize) -> Option<Unit> {
        let character = self.offers.get(index).copied().flatten()?;
        Some(self.offered_unit(index, character))
    }

    /// 当前局面的商店经验档。未指定时沿用 A5 曲线。
    pub fn difficulty(&self) -> Difficulty {
        self.stage.difficulty()
    }

    /// 当前局面的完整难度，默认 A5 的第 1 级。
    pub fn stage(&self) -> DifficultyStage {
        self.stage
    }

    /// 下一次自动发牌是否原样保留货架。保留一次后自动解锁。
    pub fn locked(&self) -> bool {
        self.locked
    }

    /// 角色货架视图。阿哈商品、卖掉了和空位均为 None。完整货位见 [crate::shop::Shop::offer]。
    pub fn offers(&self) -> &[Option<CharacterId>] {
        &self.offers
    }
}

impl RunState {
    fn draw_group(&self, target: DealTarget) -> DrawGroup {
        let ascended = || {
            self.traits
                .moon_lord_progress()
                .is_some_and(|p| p.cost == CharacterCost::SEVEN.number())
        };
        match target {
            DealTarget::ShopTier(tier) => DrawGroup::Tier(tier),
            DealTarget::ExactCost(CharacterCost::FIVE) if ascended() => DrawGroup::OriginalFive,
            DealTarget::ExactCost(CharacterCost::SEVEN) => {
                if ascended() {
                    DrawGroup::OnlySeven
                } else {
                    DrawGroup::Empty
                }
            }
            DealTarget::ExactCost(cost) => DrawGroup::Tier(cost.shop_tier()),
        }
    }

    /// 选择大难度的第 1 级。恢复具体进度时使用 [Self::set_difficulty_stage]。
    pub fn set_difficulty(&mut self, difficulty: Difficulty) -> bool {
        self.set_difficulty_stage(difficulty.first_stage())
    }

    /// 指定完整难度。若当前经验已达到新门槛，保留原有难度和进度并返回 false。
    pub fn set_difficulty_stage(&mut self, stage: DifficultyStage) -> bool {
        if stage
            .difficulty()
            .xp_to_next(self.economy.level())
            .is_some_and(|xp| self.economy.experience() >= xp)
        {
            return false;
        }
        self.shop.stage = stage;
        true
    }

    /// 当前等级的一至五费百分比。
    pub fn shop_cost_odds(&self) -> &[u8; 5] {
        self.odds_at_level(self.economy.level())
    }
    pub(crate) fn odds_at_level(&self, level: u8) -> &[u8; 5] {
        odds::for_level(
            level,
            self.environment().and_then(|env| env.rotation_cost()),
            self.traits.garden_five_cost(),
        )
    }
    /// 根据 0..100 的均匀抽样返回费用 1..=5，可独立用于仅模拟费用的场景。
    pub fn roll_shop_cost(&self, roll: u8) -> u8 {
        debug_assert!(roll < 100);
        ShopTier::from_index(crate::sampling::weighted_index(
            self.shop_cost_odds(),
            usize::from(roll),
        ))
        .number()
    }

    /// 切换下一次自动发牌的锁店状态。设为 `true` 时保留当前货架，包括空位。主动重新发牌会清除锁定。
    pub fn set_shop_locked(&mut self, locked: bool) {
        self.shop.locked = locked;
    }

    /// 回合自动刷新。锁店只保留一次货架，空货位也原样保留。
    pub fn auto_refresh_shop(&mut self, below: impl FnMut(usize) -> usize) {
        self.automatic_deal(false, below);
    }

    pub(crate) fn automatic_deal(&mut self, entry: bool, mut below: impl FnMut(usize) -> usize) {
        if self.shop.locked {
            self.shop.locked = false;
            return;
        }
        if self.pool.is_some()
            && let Some(protected) = self.deal(self.economy.level(), entry, &mut below)
        {
            self.upgrade_moon_lord_offers(protected, below);
        }
    }

    /// 以普通手动刷新价格重新发牌。局面需要关联牌库。
    pub fn buy_shop_refresh(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        self.buy_shop_refresh_at(SHOP_REFRESH_PRICE, below)
    }

    /// 传入其他折扣后的价格。零价手刷保留免费余额，106 由所选口径决定是否计次。
    pub fn buy_shop_refresh_at(
        &mut self,
        price: u32,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let purchase = self.manual_refresh_purchase(price)?;
        let boosted = purchase.preview.payment == RefreshPayment::ChamberCredit;
        purchase.apply(self);
        self.companion.refresh();
        self.deal_shop(self.economy.level(), &mut below);
        if boosted && self.chamber_rank() >= 6 {
            self.shop.roll_chamber_stars(
                self.pool.as_mut().expect("刷新通过牌库检查"),
                &self.traits,
                &mut below,
            );
        }
        self.resolve_shop_rewards(below);
        Ok(())
    }

    /// 先退回所有未购买的货位，再从本局牌库发牌。
    pub fn refresh_shop(&mut self, below: impl FnMut(usize) -> usize) {
        if !self.effects.shop_actions_blocked() && !self.effects.has_pending_shop_rewards() {
            self.deal_shop(self.economy.level(), below);
        }
    }

    // 升级奖励在付款完成后发放。跨级时每轮沿用触发它的等级和二星概率。
    pub(crate) fn roll_hole(&mut self, draw: crate::effect::Draw<'_>) {
        self.companion.hole = None;
        if matches!(self.companion.effect(), 105003 | 105004) && draw(100) < 10 {
            let n = self.shop.offers().iter().flatten().count();
            if n > 0 {
                self.companion.hole = self
                    .shop
                    .offers()
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.is_some())
                    .nth(draw(n))
                    .map(|(i, _)| i);
            }
        }
    }
    fn deal_shop(&mut self, level: u8, below: impl FnMut(usize) -> usize) -> Option<usize> {
        self.deal(level, false, below)
    }
    fn deal(&mut self, level: u8, entry: bool, below: impl FnMut(usize) -> usize) -> Option<usize> {
        if let Some(target) = self.advance_refresh_tier() {
            self.deal_targeted(level, target, below);
            None
        } else {
            Some(self.refresh_with_guaranteed(level, &[], entry, below))
        }
    }

    fn refresh_with_guaranteed(
        &mut self,
        level: u8,
        guaranteed: &[CharacterId],
        entry: bool,
        mut below: impl FnMut(usize) -> usize,
    ) -> usize {
        let odds = *self.odds_at_level(level);
        let floor = chamber::Floor::at(self, level);
        let chamber = entry && self.chamber_rank() >= 3;
        let stars = self.traits.aha_stars();
        let lord = self.traits.active_moon_lord();
        let single = self.traits.single_star_aha();
        let shortage = self.has_affix(crate::affix::SHORTAGE);
        let pool = self.pool.as_mut().expect("refresh requires a card pool");
        self.shop.begin_refresh(pool, shortage, &mut below);
        let mut shelf = self
            .environment
            .as_mut()
            .and_then(|a| a.two_star_shelf_mut());
        if let Some(s) = &mut shelf {
            s.begin_deal();
            self.shop.offer_stars.resize(self.shop.offers.len(), 1);
        }
        for (i, &character) in guaranteed.iter().enumerate() {
            self.shop.reserve_slot(i, character, pool);
        }
        let n = guaranteed.len();
        let mut protected = n + self.shop.reserve_last_lineup(pool, n, &mut below);
        if chamber
            && let Some(floor) = floor
            && protected < self.shop.offers.len()
            && !self.shop.sold_out.contains(&protected)
            && !self.shop.offers[..protected]
                .iter()
                .flatten()
                .any(|&ch| self.catalog.get(ch).innate_traits.contains(&floor.trait_id))
            && let Some(ch) = pool.deal_chamber(&odds, floor, true, &mut below)
        {
            self.shop.offers[protected] = Some(ch);
            protected += 1;
        }
        for (index, offer) in self.shop.offers.iter_mut().enumerate().skip(protected) {
            if self.shop.sold_out.contains(&index) {
                continue;
            }
            if index == aha::AHA_SLOT {
                self.shop.aha_offer = AhaProduct::draw(
                    lord,
                    self.shop.miracle_ready,
                    stars,
                    &self.shop.aha_weights,
                    &self.items,
                    &mut below,
                );
                if self.shop.aha_offer.is_some() {
                    *offer = None;
                    continue;
                }
            }
            *offer = if let Some(floor) = floor {
                pool.deal_chamber(&odds, floor, false, &mut below)
            } else {
                pool.deal(&odds, &mut below)
            };
            if let Some(s) = &shelf {
                self.shop.offer_stars[index] =
                    s.reserve_stars(index, *offer, single, pool, &mut below);
            }
        }
        self.roll_investment_stars(level, protected, single, &mut below);
        self.dispatch(RunEvent::OffersDealt { draw: &mut below });
        protected
    }

    /// 商店变绿先正常发牌，再为每个二星商品补扣两份库存。
    pub(crate) fn refresh_two_star_shop(&mut self, below: impl FnMut(usize) -> usize) {
        self.shop.miracle_ready = false;
        // 奇迹已经成交，触发的发牌与手动刷新限制分开处理。
        self.deal_shop(self.economy.level(), below);
        let single = self.traits.single_star_aha();
        let pool = self.pool.as_mut().expect("商店变绿已从本局牌库发牌");
        self.shop.offer_stars.resize(self.shop.offers.len(), 1);
        for (slot, stars) in self.shop.offers.iter().zip(&mut self.shop.offer_stars) {
            if let Some(ch) = *slot
                && *stars == 1
                && Some(ch) != single
                && self.catalog.get(ch).max_stars >= 2
            {
                *stars = 2;
                pool.claim_reward_copies(ch, 2);
            }
        }
    }

    /// 神迹优先发指定费用的角色，缺牌时按本级其余费用的权重补位。
    pub(crate) fn refresh_shop_at_cost(
        &mut self,
        cost: CharacterCost,
        below: impl FnMut(usize) -> usize,
    ) {
        self.deal_targeted(self.economy.level(), DealTarget::ExactCost(cost), below)
    }
    fn deal_targeted(
        &mut self,
        level: u8,
        target: DealTarget,
        mut below: impl FnMut(usize) -> usize,
    ) {
        let group = self.draw_group(target);
        let mut odds = *self.odds_at_level(level);
        let shortage = self.has_affix(crate::affix::SHORTAGE);
        let pool = self.pool.as_mut().expect("refresh requires a card pool");
        self.shop.begin_refresh(pool, shortage, &mut below);
        let mut available = pool.available(group);
        odds[group.tier().index()] = 0;
        for (i, offer) in self.shop.offers.iter_mut().enumerate() {
            if self.shop.sold_out.contains(&i) {
                continue;
            }
            *offer = if available > 0 {
                available -= 1;
                Some(pool.draw_group(group, &mut below))
            } else {
                pool.deal(&odds, &mut below)
            };
        }
        self.finish_fixed_shop(level, below);
    }
    // 定费发牌先留足整排角色，再从余牌补星。每整排推进一次环境的发牌序号。
    fn finish_fixed_shop(&mut self, level: u8, mut below: impl FnMut(usize) -> usize) {
        let single = self.traits.single_star_aha();
        if let Some(pool) = &mut self.pool
            && let Some(s) = self
                .environment
                .as_mut()
                .and_then(|a| a.two_star_shelf_mut())
        {
            s.begin_deal();
            for (i, &offer) in self.shop.offers.iter().enumerate() {
                self.shop
                    .offer_stars
                    .push(s.reserve_stars(i, offer, single, pool, &mut below));
            }
        }
        self.roll_investment_stars(level, 0, single, &mut below);
        self.dispatch(RunEvent::OffersDealt { draw: &mut below });
    }
    // 先发满货架，再从剩余库存中补齐二星。已升级、保底货位、低库存均跳过。
    fn roll_investment_stars(
        &mut self,
        level: u8,
        start: usize,
        single: Option<CharacterId>,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        self.apply_social_guarantee(level, start, below);
        let chance = self.effects.two_star_chance(level);
        let future = self.future_reinforcements();
        if chance == 0 && future[0].is_none() {
            return;
        }
        let Some(pool) = self.pool.as_mut() else {
            return;
        };
        self.shop.offer_stars.resize(self.shop.offers.len(), 1);
        for (index, &offer) in self.shop.offers.iter().enumerate().skip(start) {
            let Some(ch) = offer else { continue };
            let spec = self.catalog.get(ch);
            if self.shop.offer_stars[index] == 1
                && Some(ch) != single
                && spec.max_stars >= 2
                && pool.remaining(ch) >= 2
                && ((matches!(spec.base_cost, 1 | 2)
                    && chance != 0
                    && below(100) < usize::from(chance))
                    || (future.contains(&Some(ch)) && below(100) < 33))
            {
                pool.reserve(ch, 2);
                self.shop.offer_stars[index] = 2;
            }
        }
    }

    /// 改写成一星角色或清空货位，退回原商品占用的全部份数。
    pub fn set_offer(&mut self, index: usize, offer: Option<CharacterId>) {
        let old = self.shop.offers[index];
        self.shop.sold_out.retain(|&slot| slot != index);
        self.shop.discounted.retain(|&slot| slot != index);
        if index == aha::AHA_SLOT {
            self.shop.aha_offer = None;
        }
        if old == offer && self.shop.stars(index) == 1 {
            return;
        }

        if let Some(pool) = &mut self.pool {
            if let Some(id) = offer
                && old != offer
            {
                pool.reserve(id, 1);
            }
            if let Some(id) = old {
                let retained = u32::from(old == offer);
                pool.return_copies(id, self.shop.offered_unit(index, id).copies() - retained);
            }
        }
        if let Some(stars) = self.shop.offer_stars.get_mut(index) {
            *stars = 1;
        }
        self.shop.offers[index] = offer;
    }
}

#[cfg(test)]
mod tests;
