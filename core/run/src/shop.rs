mod effects;
pub use effects::ShopEffects;
mod aha;
pub use aha::{AhaProduct, AhaShopWeights, Miracle, ShopOffer};
mod pool;
use crate::{CharacterId, Position, RunState, Unit, UnitId};
pub use pool::CardPool;

/// 按商店等级排列，每行从一费到五费，单位为百分比。
const COST_ODDS: [[u8; 5]; 11] = [
    [100, 0, 0, 0, 0],
    [100, 0, 0, 0, 0],
    [100, 0, 0, 0, 0],
    [65, 25, 10, 0, 0],
    [45, 33, 20, 2, 0],
    [30, 40, 25, 5, 0],
    [19, 30, 40, 10, 1],
    [18, 25, 32, 22, 3],
    [15, 20, 25, 30, 10],
    [5, 10, 20, 40, 25],
    [3, 7, 15, 45, 30],
];

// 114 试算。目标翻倍后至多占 100%，其余费用按累计比例向下取整再作差。
static ROTATION_ODDS: std::sync::LazyLock<[[[u8; 5]; 11]; 5]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|target| {
        COST_ODDS.map(|base| {
            let selected = base[target];
            if selected == 0 || selected == 100 {
                return base;
            }
            let doubled = (selected * 2).min(100);
            let mut seen = 0_u16;
            let mut assigned = 0_u16;
            std::array::from_fn(|tier| {
                if tier == target {
                    return doubled;
                }
                seen += u16::from(base[tier]);
                let share = seen * u16::from(100 - doubled) / u16::from(100 - selected);
                let points = share - assigned;
                assigned = share;
                points as u8
            })
        })
    })
});

// 下标为当前等级减一。十级为普通经验升级的终点。
const XP_TO_NEXT: [u32; 9] = [0, 0, 4, 6, 20, 40, 52, 72, 84];
const NORMAL_LEVEL_CAP: u8 = 10;
pub const SHOP_REFRESH_PRICE: u32 = 2;
pub const SHOP_XP_PRICE: u32 = 4;
const XP_PER_PURCHASE: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyXpError {
    AtLevelCap,
    InsufficientCoins,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseError {
    EmptyOffer,
    InsufficientCoins,
    BenchFull,
    UnsupportedMiracle,
    InsufficientCandidates,
    RewardOverflow,
}

#[derive(Clone, Debug)]
pub(crate) struct Shop {
    level: u8,
    experience: u32,
    offers: Box<[Option<CharacterId>]>,
    // 普通货架为空，出现二星商品时才按货位记录星级。
    offer_stars: Vec<u8>,
    aha_offer: Option<AhaProduct>,
    aha_weights: [AhaShopWeights; 2],
    locked: bool,
    free_refreshes: u32,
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

    /// 归还未售角色，调用方随后覆盖所有角色货位。
    fn begin_refresh(&mut self, pool: &mut CardPool) {
        for (index, &offer) in self.offers.iter().enumerate() {
            if let Some(id) = offer {
                pool.return_copies(id, self.offered_unit(index, id).copies());
            }
        }
        self.offer_stars.clear();
        self.aha_offer = None;
        self.locked = false;
    }

    pub(crate) fn empty(size: usize) -> Self {
        Self {
            level: 1,
            experience: 0,
            locked: false,
            free_refreshes: 0,
            effects: ShopEffects::default(),
            miracle_ready: false,
            last_lineup: Vec::new(),
            offer_stars: Vec::new(),
            aha_offer: None,
            aha_weights: [AhaShopWeights::default(); 2],
            offers: vec![None; size].into(),
        }
    }
}

impl RunState {
    /// 返回角色商品的定义和星级。空位、阿哈道具和神迹均返回 None。
    pub fn shop_unit(&self, index: usize) -> Option<Unit> {
        let character = self.shop.offers.get(index).copied().flatten()?;
        Some(self.shop.offered_unit(index, character))
    }

    /// 单个角色货位的价格。满席合成可能还需购买另一个同名同星货位。
    pub fn shop_unit_price(&self, index: usize) -> Option<u32> {
        let unit = self.shop_unit(index)?;
        Some(unit.purchase_price(self.character_cost(unit.character)))
    }

    /// 购买指定货位的角色，返回合成后存活的实例。
    pub fn buy_shop_offer(&mut self, index: usize) -> Result<UnitId, PurchaseError> {
        let offer = self.shop_unit(index).ok_or(PurchaseError::EmptyOffer)?;
        let character = offer.character;
        let cost = self.character_cost(character);
        let (unit, count) = self.purchase_character(index, offer, offer.purchase_price(cost))?;
        if cost == 5 {
            return Ok(self.apply_five_cost_purchase(character, unit, count));
        }
        Ok(unit)
    }

    /// 成交后返回存活实例，以及这次实际买下的张数。
    fn purchase_character(
        &mut self,
        index: usize,
        offer: Unit,
        price: u32,
    ) -> Result<(UnitId, u32), PurchaseError> {
        let Unit { character, stars } = offer;
        let max_stars = self.catalog.get(character).max_stars;
        let mut balance = self
            .coins
            .checked_sub(price)
            .ok_or(PurchaseError::InsufficientCoins)?;
        if let Some(body) = self.moon_lord_body(character) {
            self.coins = balance;
            self.shop.offers[index] = None;
            if let Some(pool) = &mut self.pool {
                pool.return_copies(character, offer.copies());
            }
            self.absorb_moon_lord();
            return Ok((body, 1));
        }
        let empty = self.bench().iter().position(Option::is_none);
        let (first, second) = if stars >= max_stars {
            (None, None)
        } else {
            let mut copies = self.positioned_copies(character, stars);
            (copies.next(), copies.next())
        };
        if let Some(slot) = empty {
            let bought = self.insert_reserved_unit(offer);
            self.write_position(Position::Bench(slot), Some(bought));
            self.coins = balance;
            self.shop.offers[index] = None;
            let (Some(first), Some(second)) = (first, second) else {
                return Ok((bought, 1));
            };
            // 新买的角色进入备战席后，三个位置共同决定保留实例。
            let promoted = self.merge_three([first, second, (Position::Bench(slot), bought)]);
            return Ok((self.finish_promotion(promoted, character), 1));
        }

        // 满席的商店材料直接参与升星，没有临时站位或实例。
        let promoted = first.ok_or(PurchaseError::BenchFull)?;
        let (_, keep) = promoted;
        if let Some((position, consumed)) = second {
            self.consume_promotion_material(keep, position, consumed);
        } else {
            let other = self
                .offers()
                .iter()
                .enumerate()
                .find(|(i, other)| {
                    *i != index && **other == Some(character) && self.shop.stars(*i) == stars
                })
                .map(|(i, _)| i)
                .ok_or(PurchaseError::BenchFull)?;
            balance = balance
                .checked_sub(price)
                .ok_or(PurchaseError::InsufficientCoins)?;
            self.shop.offers[other] = None;
        }
        self.coins = balance;
        self.shop.offers[index] = None;
        let count = if second.is_some() { 1 } else { 2 };
        if let Some(pool) = &mut self.pool {
            pool.acquire_reserved(character, count * offer.copies());
        }
        self.record_console_acquisition(character, count);
        self.promote_unit(promoted);
        Ok((self.finish_promotion(promoted, character), count))
    }

    pub(crate) fn positioned_copies(
        &self,
        character: CharacterId,
        stars: u8,
    ) -> impl Iterator<Item = (Position, UnitId)> + '_ {
        self.field()
            .iter()
            .enumerate()
            .map(|(i, id)| (Position::Field(i), *id))
            .chain(
                self.board
                    .reserve_positions()
                    .map(|pos| (pos, self.board.unit_at(pos))),
            )
            .filter_map(move |(pos, slot)| {
                let id = slot?;
                let unit = self.unit(id);
                (unit.character == character && unit.stars == stars && !self.is_summoned(id))
                    .then_some((pos, id))
            })
    }

    pub(crate) fn consume_promotion_material(
        &mut self,
        keep: UnitId,
        position: Position,
        consumed: UnitId,
    ) {
        self.merge_equipment(keep, &[consumed]);
        self.write_position(position, None);
        self.remove_reserved_unit(consumed);
    }

    pub(crate) fn promote_unit(&mut self, (position, unit): (Position, UnitId)) {
        self.unit_mut(unit).stars += 1;
        if matches!(position, Position::Field(_)) {
            self.field_unit_promoted(unit);
        }
    }

    fn merge_three(&mut self, mut copies: [(Position, UnitId); 3]) -> (Position, UnitId) {
        copies.sort_unstable_by_key(|(position, _)| *position);
        let [survivor, (pos_b, b), (pos_c, c)] = copies;
        let (_, keep) = survivor;
        self.merge_equipment(keep, &[b, c]);
        for (position, id) in [(pos_b, b), (pos_c, c)] {
            self.write_position(position, None);
            self.remove_reserved_unit(id);
        }
        self.promote_unit(survivor);
        survivor
    }

    pub(crate) fn finish_promotion(
        &mut self,
        mut promoted: (Position, UnitId),
        character: CharacterId,
    ) -> UnitId {
        loop {
            let unit = self.unit(promoted.1);
            if unit.stars >= self.catalog.get(character).max_stars {
                break;
            }
            let pair = {
                let mut others = self
                    .positioned_copies(character, unit.stars)
                    .filter(|&(_, id)| id != promoted.1);
                others.next().zip(others.next())
            };
            let Some((a, b)) = pair else { break };
            promoted = self.merge_three([promoted, a, b]);
        }
        // 一次连升可能经过三星直达四星，只检查最后保留的实例。
        self.check_environment_promotion(promoted.1);
        promoted.1
    }

    pub fn shop_level(&self) -> u8 {
        self.shop.level
    }
    pub fn shop_experience(&self) -> u32 {
        self.shop.experience
    }
    pub fn set_shop_progress(&mut self, level: u8, experience: u32) -> bool {
        if !(1..=11).contains(&level) || !self.resize_team(level, self.extra_population) {
            return false;
        }
        self.shop.level = level;
        self.shop.experience = experience;
        true
    }
    /// 增加经验并返回结算后的（等级，当前级经验）。
    pub fn add_shop_xp(&mut self, amount: u32) -> (u8, u32) {
        if amount == 0 || self.shop.level >= NORMAL_LEVEL_CAP {
            return (self.shop.level, self.shop.experience);
        }
        self.apply_shop_xp(amount)
    }

    fn apply_shop_xp(&mut self, amount: u32) -> (u8, u32) {
        let shop = &mut self.shop;
        debug_assert!(amount > 0 && shop.level < NORMAL_LEVEL_CAP);
        let mut xp = u64::from(shop.experience) + u64::from(amount);
        while shop.level < NORMAL_LEVEL_CAP {
            let required = u64::from(XP_TO_NEXT[usize::from(shop.level - 1)]);
            if xp < required {
                break;
            }
            xp -= required;
            shop.level += 1;
        }
        shop.experience = if shop.level == NORMAL_LEVEL_CAP {
            0
        } else {
            xp as u32
        };
        (shop.level, shop.experience)
    }

    /// 按基础价购买四点经验。
    pub fn buy_shop_xp(&mut self) -> Result<(u8, u32), BuyXpError> {
        self.buy_shop_xp_at(SHOP_XP_PRICE)
    }

    /// price 是本次结算的金币数，零表示免费。
    pub fn buy_shop_xp_at(&mut self, price: u32) -> Result<(u8, u32), BuyXpError> {
        if self.shop.level >= NORMAL_LEVEL_CAP {
            return Err(BuyXpError::AtLevelCap);
        }
        self.coins = self
            .coins
            .checked_sub(price)
            .ok_or(BuyXpError::InsufficientCoins)?;
        Ok(self.apply_shop_xp(XP_PER_PURCHASE))
    }

    /// 当前等级的一至五费百分比。
    pub fn shop_cost_odds(&self) -> &[u8; 5] {
        let level = usize::from(self.shop.level - 1);
        match self.rotation_cost() {
            Some(cost) => &ROTATION_ODDS[usize::from(cost - 1)][level],
            None => &COST_ODDS[level],
        }
    }

    /// 根据 0..100 的均匀抽样返回费用 1..=5，可独立用于仅模拟费用的场景。
    pub fn roll_shop_cost(&self, roll: u8) -> u8 {
        debug_assert!(roll < 100);
        crate::sampling::weighted_index(self.shop_cost_odds(), usize::from(roll)) as u8 + 1
    }

    pub fn shop_locked(&self) -> bool {
        self.shop.locked
    }

    pub fn set_shop_locked(&mut self, locked: bool) {
        self.shop.locked = locked;
    }

    /// 回合自动刷新。锁店只保留一次货架，空货位也原样保留。
    pub fn auto_refresh_shop(&mut self, mut below: impl FnMut(usize) -> usize) {
        if self.shop.locked {
            self.shop.locked = false;
            return;
        }
        if self.pool.is_some() {
            let protected = self.refresh_with_guaranteed([], &mut below);
            self.upgrade_moon_lord_offers(protected, below);
        }
    }

    pub fn free_shop_refreshes(&self) -> u32 {
        self.shop.free_refreshes + u32::from(self.environment_free_refreshes())
    }

    pub(crate) fn grant_free_refreshes(&mut self, count: u32) {
        self.shop.free_refreshes += count;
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
        below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let use_shop_credit =
            price > 0 && self.environment_free_refreshes() == 0 && self.shop.free_refreshes > 0;
        let purchase = self.manual_refresh_purchase(if use_shop_credit { 0 } else { price })?;
        self.refresh_shop(below);
        purchase.apply(self);
        if use_shop_credit {
            self.shop.free_refreshes -= 1;
        }
        Ok(())
    }

    /// 先退回所有未购买的货位，再从本局牌库发牌。
    pub fn refresh_shop(&mut self, below: impl FnMut(usize) -> usize) {
        self.refresh_with_guaranteed([], below);
    }

    fn refresh_with_guaranteed<const N: usize>(
        &mut self,
        guaranteed: [CharacterId; N],
        mut below: impl FnMut(usize) -> usize,
    ) -> usize {
        let odds = *self.shop_cost_odds();
        let stars = self.aha_stars();
        let lord = self.traits.active_moon_lord();
        let single = self
            .moon_lord_progress()
            .filter(|p| p.cost < 7)
            .map(|_| self.traits.moon_lord_rules().aha);
        let pool = self.pool.as_mut().expect("refresh requires a card pool");
        self.shop.begin_refresh(pool);
        let mut shelf = self
            .environment
            .as_mut()
            .and_then(|a| a.two_star_shelf_mut());
        if let Some(s) = &mut shelf {
            s.begin_deal();
            self.shop.offer_stars.resize(self.shop.offers.len(), 1);
        }
        for (slot, character) in self.shop.offers.iter_mut().zip(guaranteed) {
            pool.reserve(character, 1);
            *slot = Some(character);
        }
        let protected = N + self.shop.reserve_last_lineup(pool, N, &mut below);
        for (index, offer) in self.shop.offers.iter_mut().enumerate().skip(protected) {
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
            *offer = pool.deal(&odds, &mut below);
            if let Some(s) = &shelf {
                self.shop.offer_stars[index] = s.reserve_stars(index, *offer, single, pool);
            }
        }
        protected
    }

    /// 商店变绿先正常发牌，再为每个二星商品补扣两份库存。
    pub(crate) fn refresh_two_star_shop(&mut self, below: impl FnMut(usize) -> usize) {
        self.shop.miracle_ready = false;
        self.refresh_shop(below);
        let single = self
            .moon_lord_progress()
            .filter(|lord| lord.cost < 7)
            .map(|_| self.traits.moon_lord_rules().aha);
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
    pub(crate) fn refresh_shop_at_cost(&mut self, cost: u8, mut below: impl FnMut(usize) -> usize) {
        let tier = usize::from(cost - 1);
        let mut odds = *self.shop_cost_odds();
        let single = self
            .moon_lord_progress()
            .filter(|p| p.cost < 7)
            .map(|_| self.traits.moon_lord_rules().aha);
        let seven = self.moon_lord_progress().is_some_and(|lord| lord.cost == 7);
        let pool = self.pool.as_mut().expect("refresh requires a card pool");
        self.shop.begin_refresh(pool);
        let available = pool.exact_cost_stock(cost, seven);
        let count = available.min(self.shop.offers.len());
        let (target, rest) = self.shop.offers.split_at_mut(count);
        for (i, offer) in target.iter_mut().enumerate() {
            *offer = Some(pool.draw_tier(tier, below(available - i)));
        }
        odds[tier] = 0;
        for offer in rest {
            *offer = pool.deal(&odds, &mut below);
        }
        // 指定费用的神迹先保证整排张数，再从余牌补星。
        if let Some(s) = self
            .environment
            .as_mut()
            .and_then(|a| a.two_star_shelf_mut())
        {
            s.begin_deal();
            for (i, &offer) in self.shop.offers.iter().enumerate() {
                self.shop
                    .offer_stars
                    .push(s.reserve_stars(i, offer, single, pool));
            }
        }
    }

    /// 角色货架视图，阿哈商品在此处为 None。完整货位用 shop_offer 读取。
    pub fn offers(&self) -> &[Option<CharacterId>] {
        &self.shop.offers
    }
    /// 改写成一星角色或清空货位，退回原商品占用的全部份数。
    pub fn set_offer(&mut self, index: usize, offer: Option<CharacterId>) {
        let old = self.shop.offers[index];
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
        let pool = crate::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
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
        assert!(!run.shop_locked());
        run.set_offer(0, Some(first));
        run.set_offer(1, Some(last));
        run.set_coins(1);
        run.set_shop_locked(true);
        run.buy_shop_offer(0).unwrap();
        assert!(run.shop_locked());
        assert_eq!(
            run.buy_shop_refresh(|_| panic!("insufficient coins")),
            Err(PurchaseError::InsufficientCoins)
        );
        assert!(run.shop_locked());
        run.auto_refresh_shop(|_| panic!("locked shelf should not draw"));
        assert!(!run.shop_locked());
        assert_eq!(run.offers(), &[None, Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 29);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);
        run.auto_refresh_shop(|_| 0);
        assert_eq!(run.offers(), &[Some(first); 2]);
        assert_eq!(run.coins(), 0);

        run.set_shop_locked(true);
        run.buy_shop_refresh_at(0, |n| n - 1).unwrap();
        assert!(!run.shop_locked());
        assert_eq!(run.offers(), &[Some(last); 2]);
    }

    #[test]
    fn manual_refresh_charges_once_and_preserves_stock_on_rejection() {
        let pool = crate::CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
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
        assert_eq!(run.coins(), 1);
        assert_eq!(run.offers(), &[Some(first)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 29);
        assert_eq!(run.card_pool().unwrap().remaining(last), 30);

        run.buy_shop_refresh_at(1, |n| n - 1).unwrap();
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 30);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);

        run.buy_shop_refresh_at(0, |_| 0).unwrap();
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(first)]);

        run.set_coins(2);
        run.buy_shop_refresh(|n| n - 1).unwrap();
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(last)]);
        assert_eq!(run.card_pool().unwrap().remaining(first), 30);
        assert_eq!(run.card_pool().unwrap().remaining(last), 29);
    }

    #[test]
    fn buying_xp_carries_excess_and_only_changes_future_draws() {
        let pool = crate::CardPool::new(crate::tests::catalog([1, 1, 1, 1, 1], 3));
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
        assert_eq!(run.coins(), 2);
        assert_eq!(run.offers(), &[Some(current)]);
        run.refresh_shop(|bound| bound - 1);
        assert_eq!(run.offers(), &[Some(next)]);
    }

    #[test]
    fn xp_prices_change_only_the_current_payment() {
        let mut run = crate::tests::state();
        run.set_shop_progress(5, 0);
        run.set_coins(3);
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
        assert_eq!(
            (run.coins(), run.shop_level(), run.shop_experience()),
            (3, 5, 0)
        );
        assert_eq!(run.buy_shop_xp_at(2), Ok((5, 4)));
        assert_eq!(run.buy_shop_xp_at(0), Ok((5, 8)));
        assert_eq!(run.coins(), 1);
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientCoins));
        assert_eq!(run.shop_experience(), 8);
    }

    #[test]
    fn xp_crosses_multiple_levels_and_stops_at_the_normal_cap() {
        let mut run = crate::tests::state();
        assert_eq!(run.add_shop_xp(0), (1, 0));
        assert_eq!(run.add_shop_xp(11), (5, 1));
        assert_eq!(run.add_shop_xp(19), (6, 0));
        assert_eq!(run.add_shop_xp(40 + 52 + 72), (9, 0));
        assert_eq!(run.add_shop_xp(83), (9, 83));
        run.set_coins(10);
        assert_eq!(run.buy_shop_xp(), Ok((10, 0)));
        assert_eq!(run.buy_shop_xp(), Err(BuyXpError::AtLevelCap));
        assert_eq!(run.coins(), 6);
        run.set_shop_progress(11, 0);
        assert_eq!(run.buy_shop_xp_at(0), Err(BuyXpError::AtLevelCap));
        assert_eq!(run.add_shop_xp(u32::MAX), (11, 0));
    }

    #[test]
    fn every_level_allocates_exactly_its_percentages() {
        let mut run = crate::tests::state();
        assert_eq!(run.shop_level(), 1);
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
        let pool = crate::CardPool::new(crate::tests::catalog([0, 0, 1, 1, 0], 3));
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
            if run.offers()[0] == Some(three) {
                three_cost += 1;
            } else {
                assert_eq!(run.offers()[0], Some(four));
            }
        }
        assert_eq!(three_cost, 40);
    }

    #[test]
    fn refresh_draws_cost_then_one_remaining_copy() {
        let mut pool = crate::CardPool::new(crate::tests::catalog([2, 1, 1, 1, 1], 3));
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
            run.offers(),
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
            run.buy_shop_offer(run.offers().len()),
            Err(PurchaseError::EmptyOffer)
        );
        assert_eq!(run.buy_shop_offer(1), Err(PurchaseError::InsufficientCoins));
        assert_eq!(run.coins(), 1);
        assert_eq!(run.offers(), &[Some(held.character), Some(card), None]);
        assert_eq!(
            run.bench(),
            &[Some(crate::BenchOccupant::Unit(first)), None]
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
        assert_eq!(run.coins(), 1);
        assert_eq!(run.offers(), &[Some(held.character), None, None]);
        assert_eq!(
            run.bench(),
            &[
                Some(crate::BenchOccupant::Unit(first)),
                Some(crate::BenchOccupant::Unit(bought))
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
        assert_eq!(run.offers(), &[None; 3]);
        for (index, id) in [4, 4, 8].into_iter().enumerate() {
            run.set_offer(index, Some(fixture_character(id)));
        }
        run.set_offer(1, None);
        assert_eq!(
            run.offers(),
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
        assert_eq!(run.coins(), 3);
        assert_eq!(run.offers(), &[Some(target); 3]);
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
        assert_eq!(run.field(), &[Some(promoted)]);
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers()[2], None);
        assert_eq!(run.offers().iter().flatten().count(), 1);
    }

    #[test]
    fn full_bench_buys_one_and_merges_equipment_across_advanced_items() {
        use crate::EquipmentLocation;
        let mut run = crate::tests::state().with_equipment_catalog(
            crate::EquipmentCatalog::new([(1, 2, 12)], Default::default(), Default::default())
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
        assert_eq!(run.field(), &[Some(field)]);
        assert_eq!(
            run.bench(),
            &[None, Some(crate::BenchOccupant::Unit(filler))]
        );
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(character), None, None]);
        let gear = run.equipment();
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
                run.bench()[usize::from(full)],
                Some(crate::BenchOccupant::Unit(keep))
            );
            assert_eq!(run.unit(keep).stars, 2);
            assert_eq!(
                run.units()
                    .filter(|(_, u)| u.character == character)
                    .count(),
                1
            );
            assert_eq!(run.offers(), &[Some(character), None]);
        }
    }

    #[test]
    fn overflow_equipment_from_first_merge_cannot_combine_in_second_merge() {
        use crate::{EquipmentCatalog, EquipmentLocation, Layout};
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
        for item in run.equipment() {
            match item.location {
                EquipmentLocation::Equipped { unit, slot } => {
                    assert_eq!(unit, keep);
                    equipped[slot] = item.definition_id;
                }
                EquipmentLocation::Bag => bag.push(item.definition_id),
            }
        }
        assert_eq!(equipped, [10, 40, 50]);
        bag.sort_unstable();
        assert_eq!(bag, [20, 60]);
    }

    #[test]
    fn purchase_chains_to_three_stars_with_equipment_in_position_order() {
        use crate::{Equipment, EquipmentLocation, Layout};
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
                crate::EquipmentCatalog::new(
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
            assert_eq!(run.field(), &[Some(front), None]);
            assert!(run.bench().iter().all(Option::is_none));
            assert_eq!(run.coins(), 5 - cost);
            assert_eq!(run.offers().iter().flatten().count(), 3 - cost as usize);
            assert_eq!(
                run.equipment(),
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
