//! 手动刷新、买牌与合成。先核对支付能力和位置，再提交对应的奖励和牌库变更。
use super::*;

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
    /// use run_core::{Layout, RunState};
    /// use run_core::shop::{CardPool, SHOP_REFRESH_PRICE};
    /// use run_core::board::{CharacterCatalog, CharacterSpec};
    ///
    /// let card = CharacterSpec { max_stars: 3 };
    /// let catalog = CharacterCatalog::new([vec![card], vec![], vec![], vec![], vec![]]);
    /// let layout = Layout { offers: 1, field: 1, bench: 1 };
    /// let mut run = RunState::with_card_pool(layout, CardPool::new(catalog.into()));
    /// run.set_coins(10);
    /// let preview = run.preview_shop_refresh(SHOP_REFRESH_PRICE).unwrap();
    /// assert_eq!((preview.balance, preview.interest, run.economy().coins()), (8, 0, 10));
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
        if self.effects.shop_actions_blocked() || self.companion.market_refreshes().is_some() {
            return Err(PurchaseError::ShopBlocked);
        }
        if self.card_pool().is_none() {
            return Err(PurchaseError::MissingCardPool);
        }
        let payment = self.refresh_payment(price);
        let charge = payment.charge();
        if self.economy.coins() < charge {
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
                interest: self.effects.interest_for(balance),
            },
            projectors: payout.projectors,
            payment: plan,
        })
    }

    /// 单个角色货位的价格。满席合成可能还需购买另一个同名同星货位。
    pub fn shop_unit_price(&self, index: usize) -> Option<u32> {
        let unit = self.shop.unit(index)?;
        Some(
            self.shop
                .price(index, unit, self.actual_cost(unit.character)),
        )
    }

    pub(crate) fn require_shop_ready(&self) -> Result<(), PurchaseError> {
        if self.effects.has_pending_shop_rewards() {
            return Err(PurchaseError::PendingShopRewards);
        }
        Ok(())
    }

    /// 购买指定货位的角色，返回合成后存活的实例。
    /// 需要同时结算升级发牌时用 [Self::buy_shop_offer_with]，后续合成可能改变存活实例。
    pub fn buy_shop_offer(&mut self, index: usize) -> Result<UnitId, PurchaseError> {
        self.require_shop_ready()?;
        if self.effects.shop_actions_blocked() {
            return Err(PurchaseError::ShopBlocked);
        }
        let offer = self.shop.unit(index).ok_or(PurchaseError::EmptyOffer)?;
        let character = offer.character;
        let cost = self.actual_cost(character);
        let promote = self
            .effects
            .purchase_stars(cost.number())
            .filter(|_| Some(character) != self.traits.single_star_aha());
        let mut actual = offer;
        if let Some(stars) = promote {
            actual.stars = actual
                .stars
                .max(stars.min(self.catalog.get(character).max_stars));
        }
        let (unit, count) =
            self.purchase_character(index, actual, self.shop.price(index, offer, cost))?;
        if promote.is_some() {
            if let Some(pool) = &mut self.pool {
                pool.claim_reward_copies(character, actual.copies().saturating_sub(offer.copies()));
            }
            if self.effects.finish_purchase_promotion(cost.number())
                && let Some(pool) = &mut self.pool
            {
                pool.exclude_from_shop(character);
            }
        }

        if cost == CharacterCost::FIVE {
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
        let cost = self.character_cost(character);
        if self.economy.coins() < price {
            return Err(PurchaseError::InsufficientCoins);
        }
        if let Some(body) = self.traits.moon_lord_body(character) {
            self.pay_for_units(cost, 1, price)?;
            self.shop.offers[index] = None;
            if let Some(pool) = &mut self.pool {
                pool.return_copies(character, offer.copies());
            }
            self.dispatch(RunEvent::CardAcquired {
                character,
                count: 1,
            });
            self.absorb_moon_lord();
            return Ok((body, 1));
        }
        let empty = self.board.bench().iter().position(Option::is_none);
        let (first, second) = if stars >= max_stars {
            (None, None)
        } else {
            let mut copies = self.positioned_copies(character, stars);
            (copies.next(), copies.next())
        };
        if let Some(slot) = empty {
            self.pay_for_units(cost, 1, price)?;
            let bought = self.insert_reserved_unit(offer);
            self.write_position(Position::Bench(slot), Some(bought));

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
            self.pay_for_units(cost, 1, price)?;
            self.consume_promotion_material(keep, position, consumed);
        } else {
            let other = self
                .shop
                .offers()
                .iter()
                .enumerate()
                .find(|(i, other)| {
                    *i != index && **other == Some(character) && self.shop.stars(*i) == stars
                })
                .map(|(i, _)| i)
                .ok_or(PurchaseError::BenchFull)?;
            let extra = self.shop.price(other, offer, self.actual_cost(character));
            self.pay_for_units(cost, 2, price.saturating_add(extra))?;
            self.shop.offers[other] = None;
        }

        self.shop.offers[index] = None;
        let count: u32 = if second.is_some() { 1 } else { 2 };
        if let Some(pool) = &mut self.pool {
            pool.acquire_reserved(character, count.saturating_mul(offer.copies()));
        }
        self.dispatch(RunEvent::CardAcquired { character, count });
        self.promote_unit(promoted);
        Ok((self.finish_promotion(promoted, character), count))
    }

    pub(crate) fn positioned_copies(
        &self,
        character: CharacterId,
        stars: u8,
    ) -> impl Iterator<Item = (Position, UnitId)> + '_ {
        self.board
            .field()
            .iter()
            .enumerate()
            .map(|(i, id)| (Position::Field(i), *id))
            .chain(
                self.board
                    .reserve_positions()
                    .map(|pos| (pos, self.available_reserve(pos))),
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
        self.units.get_mut(unit).stars += 1;
        self.dispatch(RunEvent::Promoted { unit, position });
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
        self.dispatch(RunEvent::MergesFinished(promoted.1));
        promoted.1
    }
    pub(crate) fn buy_with_companion(
        &mut self,
        i: usize,
        draw: crate::effect::Draw<'_>,
    ) -> Result<(), PurchaseError> {
        let cost = self.shop.unit(i).map(|u| self.actual_cost(u.character));
        self.buy_shop_offer(i)?;
        if self.companion.hole == Some(i) {
            self.companion.hole = None;
            let tier = if self.companion.effect() == 105004 {
                CharacterCost::new(self.companion.plane + 2)
            } else {
                cost
            };
            let group = self.draw_group(DealTarget::ExactCost(tier.expect("purchased cost")));
            if let Some(pool) = &mut self.pool
                && pool.available(group) > 0
                && self.shop.offers[i].is_none()
            {
                self.shop.offers[i] = Some(pool.draw_group(group, draw));
                if let Some(stars) = self.shop.offer_stars.get_mut(i) {
                    *stars = 1;
                }
            }
        }
        Ok(())
    }

    pub(super) fn apply_five_cost_purchase(
        &mut self,
        character: CharacterId,
        survivor: UnitId,
        count: u32,
    ) -> UnitId {
        let effects = &mut self.shop.effects;
        if effects.cashback_purchases > 0 {
            let refunds = effects.cashback_purchases.min(count);
            effects.cashback_purchases = effects.cashback_purchases.saturating_sub(refunds);
        } else if effects.bonus_purchases > 0 {
            effects.bonus_purchases = 0;
            let granted = self.grant_reward_unit(Unit {
                character,
                stars: 1,
            });
            // 赠送的一星可能触发连续合成，成交返回的实例必须仍然存活。
            if !self.units.contains(survivor) {
                return granted;
            }
        }
        survivor
    }
}
