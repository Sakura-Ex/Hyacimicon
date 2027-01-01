//! 货架、发牌与刷新。买牌和合成共用同一份牌库预留。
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
pub use crate::generated_run_catalog::economy::{SHOP_REFRESH_PRICE, SHOP_XP_PRICE};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyXpError {
    PendingShopRewards,
    AtLevelCap,
    InsufficientHealth,
    InsufficientCoins,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseError {
    PendingShopRewards,
    ShopBlocked,
    EmptyOffer,
    InsufficientCoins,
    BenchFull,
    UnsupportedMiracle,
    InsufficientCandidates,
    MissingCardPool,
}

/// 本次手动刷新的支付方式。零价优惠保留两类免费次数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshPayment {
    Coins(u32),
    EnvironmentCredit,
    /// 千星商会六档专用手刷，独立于普通免费次数。
    ChamberCredit,
    ShopCredit,
    ZeroPrice,
}

/// 刷新完成后立即开战时的经济预览。奖励在扣款后入账。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshPreview {
    pub payment: RefreshPayment,
    pub bonus: u32,
    /// 本次实际支付金币后获得的商店经验，满级时由商店封顶。
    pub shop_xp: u32,
    pub employee_projector: bool,
    pub balance: u32,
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
        let pool = self.pool.as_mut().unwrap();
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
mod tests {
    use super::*;
    use crate::tests::character as fixture_character;
    #[test]
    fn lock_preserves_a_partly_bought_shelf_for_one_auto_refresh() {
        let pool = crate::shop::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
        let first = pool.character_id(1, 0);
        let last = pool.character_id(1, 1);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 2,
                field: 0,
                bench: 1,
            },
            pool,
        );
        assert!(!run.shop.locked());
        run.set_offer(0, Some(first));
        run.set_offer(1, Some(last));
        run.set_coins(1);
        run.set_shop_locked(true);
        run.buy_shop_offer(0).unwrap();
        assert!(run.shop.locked());
        assert_eq!(
            run.buy_shop_refresh(|_| panic!("insufficient coins")),
            Err(PurchaseError::InsufficientCoins)
        );
        assert!(run.shop.locked());
        run.auto_refresh_shop(|_| panic!("locked shelf should not draw"));
        assert!(!run.shop.locked());
        assert_eq!(run.shop.offers(), &[None, Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 29);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);
        run.auto_refresh_shop(|_| 0);
        assert_eq!(run.shop.offers(), &[Some(first); 2]);
        assert_eq!(run.economy.coins(), 0);

        run.set_shop_locked(true);
        run.buy_shop_refresh_at(0, |n| n - 1).unwrap();
        assert!(!run.shop.locked());
        assert_eq!(run.shop.offers(), &[Some(last); 2]);
    }

    #[test]
    fn refresh_preview_preserves_lock_and_rejects_missing_stock() {
        let layout = crate::Layout {
            offers: 1,
            field: 1,
            bench: 1,
        };
        let catalog = crate::tests::catalog([1, 0, 0, 0, 0], 3);
        let mut run = RunState::empty(layout, catalog.clone());
        run.set_coins(20);
        assert_eq!(
            run.buy_shop_refresh(|_| unreachable!()),
            Err(PurchaseError::MissingCardPool)
        );
        assert_eq!(run.economy.coins(), 20);
        let mut run = RunState::with_card_pool(layout, crate::shop::CardPool::new(catalog));
        run.set_coins(20);
        run.set_shop_locked(true);
        let preview = run.preview_shop_refresh(2).unwrap();
        assert_eq!(preview.payment, crate::shop::RefreshPayment::Coins(2));
        assert_eq!((preview.balance, preview.interest), (18, 1));
        assert!(run.shop.locked());
        assert_eq!(run.economy.coins(), 20);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.economy.coins(), preview.balance);
        assert!(!run.shop.locked());
    }

    #[test]
    fn manual_refresh_charges_once_and_preserves_stock_on_rejection() {
        let pool = crate::shop::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
        let first = pool.character_id(1, 0);
        let last = pool.character_id(1, 1);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 1,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_offer(0, Some(first));
        run.set_coins(1);
        assert_eq!(
            run.buy_shop_refresh(|_| panic!("rejected refresh drew a random number")),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(run.economy.coins(), 1);
        assert_eq!(run.shop.offers(), &[Some(first)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 29);
        assert_eq!(run.card_pool().unwrap().remaining(last), 30);

        run.buy_shop_refresh_at(1, |n| n - 1).unwrap();
        assert_eq!(run.economy.coins(), 0);
        assert_eq!(run.shop.offers(), &[Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 30);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);

        run.buy_shop_refresh_at(0, |_| 0).unwrap();
        assert_eq!(run.economy.coins(), 0);
        assert_eq!(run.shop.offers(), &[Some(first)]);

        run.set_coins(2);
        run.buy_shop_refresh(|n| n - 1).unwrap();
        assert_eq!(run.economy.coins(), 0);
        assert_eq!(run.shop.offers(), &[Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 30);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);
    }

    #[test]
    fn buying_xp_carries_excess_and_only_changes_future_draws() {
        let pool = crate::shop::CardPool::new(crate::tests::catalog([1, 1, 1, 1, 1], 3));
        let current = pool.character_id(1, 0);
        let next = pool.character_id(4, 0);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 1,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_shop_progress(4, 5);
        run.set_offer(0, Some(current));
        run.set_coins(6);
        assert_eq!(run.roll_shop_cost(99), 3);
        assert_eq!(run.buy_shop_xp(), Ok((5, 3)));
        assert_eq!(run.economy.coins(), 2);
        assert_eq!(run.shop.offers(), &[Some(current)]);
        run.refresh_shop(|bound| bound - 1);
        assert_eq!(run.shop.offers(), &[Some(next)]);
    }

    #[test]
    fn xp_prices_change_only_the_current_payment() {
        let mut run = crate::tests::state();
        run.set_shop_progress(5, 0);
        run.set_coins(3);
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
        assert_eq!(
            (
                run.economy.coins(),
                run.economy.level(),
                run.economy.experience()
            ),
            (3, 5, 0)
        );
        assert_eq!(run.buy_shop_xp_at(2), Ok((5, 4)));
        assert_eq!(run.buy_shop_xp_at(0), Ok((5, 8)));
        assert_eq!(run.economy.coins(), 1);
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
        assert_eq!(run.economy.experience(), 8);
    }

    #[test]
    fn xp_crosses_multiple_levels_and_stops_at_the_normal_cap() {
        let mut run = crate::tests::state();
        assert_eq!(run.add_shop_xp(0), (1, 0));
        assert_eq!(run.add_shop_xp(15), (5, 1));
        assert_eq!(run.add_shop_xp(19), (6, 0));
        assert_eq!(run.add_shop_xp(40 + 52 + 72), (9, 0));
        assert_eq!(run.add_shop_xp(83), (9, 83));
        run.set_coins(10);
        assert_eq!(run.buy_shop_xp(), Ok((10, 0)));
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::AtLevelCap));
        assert_eq!(run.economy.coins(), 6);
        run.set_shop_progress(11, 0);
        assert_eq!(run.buy_shop_xp_at(0), Err(BuyXpError::AtLevelCap));
        assert_eq!(run.add_shop_xp(u32::MAX), (11, 0));
    }

    #[test]
    fn s2_difficulty_stages_round_trip_and_preserve_boundary() -> Result<(), &'static str> {
        use crate::{Difficulty, shop::DifficultyStage};
        let mut run = crate::tests::state();
        assert_eq!(run.shop.stage().id(), Some(20601));
        for (level, count) in (0..=8).zip([3, 3, 3, 5, 7, 10, 10, 10, 20]) {
            let difficulty = Difficulty::try_from(level)?;
            assert_eq!(difficulty.configured_stage_count(), count);
            assert!(difficulty.stage(0).is_none());
            assert_eq!(
                difficulty.stage(count + 1).is_some(),
                difficulty == Difficulty::A8
            );
            for progress in 1..=count {
                let stage = difficulty.stage(progress).ok_or("missing stage")?;
                let id = 20100 + u32::from(level) * 100 + progress;
                assert_eq!(stage.id(), Some(id));
                assert_eq!(
                    stage.enemy_difficulty(),
                    u64::from(difficulty.stages()[(progress - 1) as usize].1)
                );
                assert_eq!(DifficultyStage::try_from(id)?, stage);
                assert!(run.set_difficulty_stage(stage));
                assert_eq!(run.shop.stage(), stage);
                assert_eq!(
                    run.shop.difficulty().xp_to_next(5),
                    Some(if level < 5 { 16 } else { 20 })
                );
            }
        }
        for id in [10601, 20508, 20600, 20921] {
            assert!(DifficultyStage::try_from(id).is_err());
        }
        run.set_shop_progress(5, 16);
        assert!(!run.set_difficulty_stage(DifficultyStage::try_from(20507)?));
        assert_eq!(run.shop.stage().id(), Some(20920));
        Ok(())
    }

    #[test]
    fn a8_enemy_difficulty_extends_each_ten_stages() -> Result<(), &'static str> {
        use crate::Difficulty;
        for (progress, level) in [
            (1, 67),
            (10, 76),
            (11, 80),
            (20, 89),
            (21, 93),
            (30, 102),
            (31, 106),
            (101, 197),
            (u32::MAX, 5583457548),
        ] {
            let stage = Difficulty::A8.stage(progress).ok_or("missing A8 stage")?;
            assert_eq!(stage.enemy_difficulty(), level);
            assert_eq!(stage.id().is_some(), progress <= 20);
        }
        for (difficulty, level) in [
            (Difficulty::A5, 48),
            (Difficulty::A6, 58),
            (Difficulty::A7, 72),
        ] {
            assert_eq!(
                difficulty
                    .stage(10)
                    .ok_or("missing final stage")?
                    .enemy_difficulty(),
                level
            );
            assert!(difficulty.stage(11).is_none());
        }
        Ok(())
    }

    #[test]
    fn difficulty_changes_xp_from_a5_without_changing_draw_odds() {
        assert!(crate::Difficulty::try_from(9).is_err());
        assert!(crate::Difficulty::try_from(10).is_err());
        let mut run = crate::tests::state();
        use crate::Difficulty as D;
        for (level, difficulty) in (0..=8).zip([
            D::A0,
            D::A1,
            D::A2,
            D::A3,
            D::A4,
            D::A5,
            D::A6,
            D::A7,
            D::A8,
        ]) {
            assert_eq!(D::try_from(level), Ok(difficulty));
            run.set_shop_progress(5, 0);
            assert!(run.set_difficulty(difficulty));
            let expected = if level < 5 {
                [4, 6, 16, 36, 48, 60, 72]
            } else {
                [4, 6, 20, 40, 52, 72, 84]
            };
            assert_eq!(
                [3, 4, 5, 6, 7, 8, 9].map(|l| difficulty.xp_to_next(l)),
                expected.map(Some)
            );
            for invalid in [0, 10, 11, 255] {
                assert_eq!(difficulty.xp_to_next(invalid), None);
            }
            assert_eq!(run.shop_cost_odds(), &[45, 33, 20, 2, 0]);
            run.add_shop_xp(12);
            assert_eq!(
                run.buy_shop_xp_at(0),
                Ok(if level < 5 { (6, 0) } else { (5, 16) })
            );
        }
        assert!(!run.set_difficulty(D::A4));
        assert_eq!(run.economy.experience(), 16);
        assert_eq!(run.shop.difficulty(), D::A8);
    }

    #[test]
    fn every_level_allocates_exactly_its_percentages() {
        let mut run = crate::tests::state();
        assert_eq!(run.economy.level(), 1);
        for level in 1..=11 {
            run.set_shop_progress(level, 0);
            let mut counts = [0; 5];
            for roll in 0..100 {
                counts[usize::from(run.roll_shop_cost(roll) - 1)] += 1;
            }
            assert_eq!(&counts, run.shop_cost_odds());
        }
        run.set_shop_progress(7, 0);
        assert_eq!(
            [0, 18, 19, 48, 49, 88, 89, 98, 99].map(|r| run.roll_shop_cost(r)),
            [1, 1, 2, 2, 3, 3, 4, 4, 5]
        );
    }

    #[test]
    fn partial_pool_preserves_relative_odds() {
        let mut three_cost = 0;
        let pool = crate::shop::CardPool::new(crate::tests::catalog([0, 0, 1, 1, 0], 3));
        let three = pool.character_id(3, 0);
        let four = pool.character_id(4, 0);
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 1,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_shop_progress(7, 0);
        for roll in 0..50 {
            run.refresh_shop(|bound| match bound {
                50 => roll,
                18 | 10 => 0,
                _ => panic!("unexpected draw range"),
            });
            if run.shop.offers()[0] == Some(three) {
                three_cost += 1;
            } else {
                assert_eq!(run.shop.offers()[0], Some(four));
            }
        }
        assert_eq!(three_cost, 40);
    }

    #[test]
    fn refresh_draws_cost_then_one_remaining_copy() {
        let mut pool = crate::shop::CardPool::new(crate::tests::catalog([2, 1, 1, 1, 1], 3));
        let ids = [(1, 0), (1, 1), (2, 0), (3, 0), (4, 0), (5, 0)]
            .map(|(cost, i)| pool.character_id(cost, i));
        // 将库存缩到可在一次刷新内依次抽尽各档。
        for (index, held) in [28, 29, 24, 17, 9, 8].into_iter().enumerate() {
            pool.reserve(ids[index], held);
        }
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 7,
                field: 0,
                bench: 0,
            },
            pool,
        );
        run.set_shop_progress(10, 0);
        let mut draws = [
            (100, 0),
            (3, 2),
            (100, 5),
            (1, 0),
            (90, 5),
            (1, 0),
            (70, 5),
            (1, 0),
            (30, 5),
            (1, 0),
            (5, 4),
            (2, 1),
            (5, 0),
            (1, 0),
        ]
        .into_iter();
        run.set_offer(5, Some(ids[1]));
        run.refresh_shop(|bound| {
            let (expected, value) = draws.next().unwrap();
            assert_eq!(bound, expected);
            value
        });
        assert!(draws.next().is_none());
        assert_eq!(
            run.shop.offers(),
            &[
                Some(ids[1]),
                Some(ids[2]),
                Some(ids[3]),
                Some(ids[4]),
                Some(ids[5]),
                Some(ids[0]),
                Some(ids[0])
            ]
        );
        assert_eq!(run.card_pool().unwrap().remaining(ids[0]), 0);
    }

    #[test]
    fn ordinary_purchase_is_atomic() {
        let mut run = crate::tests::state();
        let held = Unit {
            character: fixture_character(2),
            stars: 1,
        };
        let first = run.insert_unit(held);
        run.set_position(Position::Bench(0), Some(first)).unwrap();
        let card = run.catalog().character_id(2, 0);
        run.set_offer(0, Some(held.character));
        run.set_offer(1, Some(card));
        run.set_coins(1);

        assert_eq!(
            run.buy_shop_offer(run.shop.offers().len()),
            Err(PurchaseError::EmptyOffer)
        );
        assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::InsufficientCoins));
        assert_eq!(run.economy.coins(), 1);
        assert_eq!(run.shop.offers(), &[Some(held.character), Some(card), None]);
        assert_eq!(
            run.board.bench(),
            &[Some(crate::board::BenchOccupant::Unit(first)), None]
        );
        assert_eq!(run.unit_slots(), &[Some(held)]);

        run.set_coins(2);
        let bought = run.buy_shop_offer(1).unwrap();
        assert_eq!(
            run.unit(bought),
            &Unit {
                character: card,
                stars: 1,
            }
        );
        assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::EmptyOffer));
        run.set_coins(1);
        assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::BenchFull));
        assert_eq!(run.economy.coins(), 1);
        assert_eq!(run.shop.offers(), &[Some(held.character), None, None]);
        assert_eq!(
            run.board.bench(),
            &[
                Some(crate::board::BenchOccupant::Unit(first)),
                Some(crate::board::BenchOccupant::Unit(bought))
            ]
        );
        assert_eq!(
            run.unit_slots(),
            &[
                Some(held),
                Some(Unit {
                    character: card,
                    stars: 1,
                })
            ]
        );
    }

    #[test]
    fn clearing_offer_keeps_neighboring_positions() {
        let mut run = crate::tests::state();
        assert_eq!(run.shop.offers(), &[None; 3]);
        for (index, id) in [4, 4, 8].into_iter().enumerate() {
            run.set_offer(index, Some(fixture_character(id)));
        }
        run.set_offer(1, None);
        assert_eq!(
            run.shop.offers(),
            &[Some(fixture_character(4)), None, Some(fixture_character(8))]
        );
    }

    #[test]
    fn full_bench_can_buy_two_cards_in_one_click() {
        let mut run = crate::tests::state();
        let target = run.catalog().character_id(2, 0);
        let survivor = run.insert_unit(Unit {
            character: target,
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(survivor))
            .unwrap();
        for slot in 0..2 {
            let filler = run.insert_unit(Unit {
                character: fixture_character(4),
                stars: 1,
            });
            run.set_position(Position::Bench(slot), Some(filler))
                .unwrap();
        }
        for index in 0..3 {
            run.set_offer(index, Some(target));
        }
        run.set_coins(3);
        assert_eq!(run.buy_shop_offer(2), Err(PurchaseError::InsufficientCoins));
        assert_eq!(run.economy.coins(), 3);
        assert_eq!(run.shop.offers(), &[Some(target); 3]);
        assert_eq!(run.unit(survivor).stars, 1);
        run.set_coins(4);
        let promoted = run.buy_shop_offer(2).unwrap();
        assert_eq!(
            run.unit(promoted),
            &Unit {
                character: target,
                stars: 2,
            }
        );
        assert_eq!(run.board.field(), &[Some(promoted)]);
        assert_eq!(run.economy.coins(), 0);
        assert_eq!(run.shop.offers()[2], None);
        assert_eq!(run.shop.offers().iter().flatten().count(), 1);
    }

    #[test]
    fn full_bench_buys_one_and_merges_equipment_across_advanced_items() {
        use crate::items::EquipmentLocation;
        let mut run = crate::tests::state().with_equipment_catalog(
            crate::items::EquipmentCatalog::new(
                [(1, 2, 12)],
                Default::default(),
                Default::default(),
            )
            .into(),
        );
        let character = run.catalog().character_id(3, 0);
        let copy = Unit {
            character,
            stars: 1,
        };
        let bench = run.insert_unit(copy);
        let field = run.insert_unit(copy);
        let filler = run.insert_unit(Unit {
            character,
            stars: 2,
        });
        run.set_position(Position::Field(0), Some(field)).unwrap();
        run.set_position(Position::Bench(0), Some(bench)).unwrap();
        run.set_position(Position::Bench(1), Some(filler)).unwrap();
        // 装备的插入顺序故意与位置顺序相反。
        let [bag_right, bag_left, _, field_right, field_middle, product] = [
            (60, bench, 2),
            (50, bench, 1),
            (2, bench, 0),
            (30, field, 2),
            (20, field, 1),
            (1, field, 0),
        ]
        .map(|(definition, unit, slot)| {
            crate::tests::place_equipment(
                &mut run,
                definition,
                EquipmentLocation::Equipped { unit, slot },
            )
        });
        run.set_offer(0, Some(character));
        run.set_offer(2, Some(character));
        run.set_coins(3);
        let keep = run.buy_shop_offer(2).unwrap();
        assert_eq!(keep, field);
        assert_eq!(run.unit(keep).stars, 2);
        assert_eq!(run.board.field(), &[Some(field)]);
        assert_eq!(
            run.board.bench(),
            &[None, Some(crate::board::BenchOccupant::Unit(filler))]
        );
        assert_eq!(run.economy.coins(), 0);
        assert_eq!(run.shop.offers(), &[Some(character), None, None]);
        let gear = run.items.equipment();
        assert_eq!(gear.len(), 5);
        for (id, definition, location) in [
            (
                product,
                12,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 0,
                },
            ),
            (
                field_middle,
                20,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 1,
                },
            ),
            (
                field_right,
                30,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 2,
                },
            ),
            (bag_left, 50, EquipmentLocation::Bag),
            (bag_right, 60, EquipmentLocation::Bag),
        ] {
            let item = gear.iter().find(|e| e.instance_id == id).unwrap();
            assert_eq!((item.definition_id, item.location), (definition, location));
        }
    }

    #[test]
    fn bench_only_purchase_uses_leftmost_result_and_minimum_cards() {
        let character = fixture_character(3);
        let unit = Unit {
            character,
            stars: 1,
        };
        for full in [false, true] {
            let mut run = RunState::empty(
                crate::Layout {
                    offers: 2,
                    field: 0,
                    bench: 3,
                },
                crate::tests::fixtures(),
            );
            let right = run.insert_unit(unit);
            let middle = run.insert_unit(unit);
            run.set_position(Position::Bench(2), Some(right)).unwrap();
            run.set_position(Position::Bench(1), Some(middle)).unwrap();
            if full {
                let other = run.insert_unit(Unit {
                    character: fixture_character(9),
                    stars: 1,
                });
                run.set_position(Position::Bench(0), Some(other)).unwrap();
            }
            run.set_offer(0, Some(character));
            run.set_offer(1, Some(character));
            run.set_coins(1);
            let keep = run.buy_shop_offer(1).unwrap();
            assert_eq!(
                run.board.bench()[usize::from(full)],
                Some(crate::board::BenchOccupant::Unit(keep))
            );
            assert_eq!(run.unit(keep).stars, 2);
            assert_eq!(
                run.units()
                    .filter(|(_, u)| u.character == character)
                    .count(),
                1
            );
            assert_eq!(run.shop.offers(), &[Some(character), None]);
        }
    }

    #[test]
    fn overflow_equipment_from_first_merge_cannot_combine_in_second_merge() {
        use crate::{
            Layout,
            items::{EquipmentCatalog, EquipmentLocation},
        };
        let mut run = RunState::empty(
            Layout {
                offers: 3,
                field: 1,
                bench: 3,
            },
            crate::tests::fixtures(),
        )
        .with_equipment_catalog(
            EquipmentCatalog::new([(10, 20, 30)], Default::default(), Default::default()).into(),
        );
        let character = fixture_character(0);
        for (pos, stars, items) in [
            (Position::Field(0), 2, &[10][..]),
            (Position::Bench(0), 1, &[40, 50, 60]),
            (Position::Bench(1), 1, &[20]),
            (Position::Bench(2), 2, &[]),
        ] {
            let unit = run.insert_unit(Unit { character, stars });
            run.set_position(pos, Some(unit)).unwrap();
            for (slot, &definition) in items.iter().enumerate() {
                crate::tests::place_equipment(
                    &mut run,
                    definition,
                    EquipmentLocation::Equipped { unit, slot },
                );
            }
        }
        run.set_offer(0, Some(character));
        run.set_coins(1);
        let keep = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(keep).stars, 3);
        let mut equipped = [0; 3];
        let mut bag = vec![];
        for item in run.items.equipment() {
            match item.location {
                EquipmentLocation::Equipped { unit, slot } => {
                    assert_eq!(unit, keep);
                    equipped[slot] = item.definition_id;
                }
                EquipmentLocation::Implant { .. } => unreachable!(),
                EquipmentLocation::Bag => bag.push(item.definition_id),
            }
        }
        assert_eq!(equipped, [10, 40, 50]);
        bag.sort_unstable();
        assert_eq!(bag, [20, 60]);
    }

    #[test]
    fn purchase_chains_to_three_stars_with_equipment_in_position_order() {
        use crate::{
            Layout,
            items::{Equipment, EquipmentLocation},
        };
        // 有空格买一张、满席买一张、满席补买两张均走同一段二星升三星逻辑。
        for (bench_size, singles, cost) in [(3, 2, 1), (2, 2, 1), (1, 1, 2)] {
            let run = RunState::empty(
                Layout {
                    offers: 3,
                    field: 2,
                    bench: bench_size + 1,
                },
                crate::tests::fixtures(),
            );
            let mut run = run.with_equipment_catalog(
                crate::items::EquipmentCatalog::new(
                    [(10, 20, 30)],
                    Default::default(),
                    Default::default(),
                )
                .into(),
            );
            let character = fixture_character(5);
            let double = Unit {
                character,
                stars: 2,
            };
            let front = run.insert_unit(double);
            let back = run.insert_unit(double);
            run.set_position(Position::Field(0), Some(front)).unwrap();
            run.set_position(Position::Bench(bench_size), Some(back))
                .unwrap();
            for (unit, definition) in [(front, 10), (back, 90)] {
                crate::tests::place_equipment(
                    &mut run,
                    definition,
                    EquipmentLocation::Equipped { unit, slot: 0 },
                );
            }
            for slot in 0..singles {
                let id = run.insert_unit(Unit {
                    character,
                    stars: 1,
                });
                run.set_position(Position::Bench(slot), Some(id)).unwrap();
                if slot == singles - 1 {
                    crate::tests::place_equipment(
                        &mut run,
                        20,
                        EquipmentLocation::Equipped { unit: id, slot: 0 },
                    );
                }
            }
            for index in 0..3 {
                run.set_offer(index, Some(character));
            }
            run.set_coins(5);
            let result = run.buy_shop_offer(2).unwrap();
            assert_eq!(result, front);
            assert_eq!(run.unit(result).stars, 3);
            assert_eq!(run.units().count(), 1);
            assert_eq!(run.board.field(), &[Some(front), None]);
            assert!(run.board.bench().iter().all(Option::is_none));
            assert_eq!(run.economy.coins(), 5 - cost);
            assert_eq!(
                run.shop.offers().iter().flatten().count(),
                3 - cost as usize
            );
            assert_eq!(
                run.items.equipment(),
                &[
                    Equipment {
                        instance_id: 1,
                        definition_id: 30,
                        location: EquipmentLocation::Equipped {
                            unit: front,
                            slot: 0
                        }
                    },
                    Equipment {
                        instance_id: 2,
                        definition_id: 90,
                        location: EquipmentLocation::Equipped {
                            unit: front,
                            slot: 1
                        }
                    },
                ]
            );
        }
    }

    #[test]
    fn character_data_controls_the_last_promotion() {
        for cap in [3, 4] {
            let defs = crate::tests::catalog([1, 0, 0, 0, 0], cap);
            let character = defs.character_id(1, 0);
            let mut run = RunState::empty(
                crate::Layout {
                    offers: 1,
                    field: 1,
                    bench: 6,
                },
                defs,
            );
            for (slot, stars) in [3, 3, 2, 2, 1, 1].into_iter().enumerate() {
                let id = run.insert_unit(Unit { character, stars });
                let pos = if slot == 0 {
                    Position::Field(0)
                } else {
                    Position::Bench(slot - 1)
                };
                run.set_position(pos, Some(id)).unwrap();
            }
            run.set_offer(0, Some(character));
            run.set_coins(1);
            let id = run.buy_shop_offer(0).unwrap();
            assert_eq!(
                (
                    run.unit(id).stars,
                    run.catalog().get(run.unit(id).character).max_stars
                ),
                (cap, cap)
            );
            assert_eq!(run.units().count(), if cap == 4 { 1 } else { 3 });
        }
    }
}
