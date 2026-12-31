//! 升级和购买经验引起的发牌。按提交顺序消费奖励，所有抽取共用本次操作的随机源。
use super::{PurchaseError, RunState};
use crate::effect::{CuratedShop, ShopReward};
use crate::sampling::pick;

impl RunState {
    /// 购买角色，按需补充杨叔的人才黑洞货位，再结算购买经验奖励可能引起的合成和重新发牌。
    pub fn buy_shop_offer_with(
        &mut self,
        index: usize,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        self.buy_with_companion(index, &mut below)?;
        self.resolve_shop_rewards(below);
        Ok(())
    }
    /// 结算升级发牌、随机招募和货位升费。调用方的随机源须返回小于上界的下标。
    #[inline]
    pub fn resolve_shop_rewards(&mut self, mut below: impl FnMut(usize) -> usize) {
        if self.has_pending_shop_rewards() {
            self.grant_shop_rewards(&mut below);
        }
    }
    // 先归还货位占用，再按实际星级入队，奖励可以临时溢出。
    pub(crate) fn collect_shop_reward(&mut self, index: usize) {
        if let Some(unit) = self.shop_unit(index) {
            self.set_offer(index, None);
            self.grant_reward_unit(unit);
        }
    }

    fn grant_shop_rewards(&mut self, below: crate::effect::Draw<'_>) {
        while let Some(reward) = self.effects.next_shop_reward() {
            match reward {
                ShopReward::Steal { level, count } => {
                    if self.pool.is_none() {
                        continue;
                    }
                    self.deal_shop(level, &mut *below);
                    for _ in 0..count {
                        let best = (0..self.offers().len())
                            .rev()
                            .filter_map(|i| self.shop_unit_price(i).map(|price| (i, price)))
                            .max_by_key(|&(_, price)| price);
                        let Some((index, _)) = best else { break };
                        self.collect_shop_reward(index);
                    }
                }
                ShopReward::Recruit { cost, stars } => {
                    let selected = pick(self.recruitable(cost, stars), below);
                    if let Some(character) = selected {
                        self.grant_reward_unit(crate::Unit { character, stars });
                    }
                }
                ShopReward::CopyRolls {
                    character,
                    count,
                    percent,
                } => {
                    for _ in 0..count {
                        if below(100) < usize::from(percent) {
                            self.place_reward_character(character);
                        }
                    }
                }
                ShopReward::InterestRolls { coins, percent } => {
                    let count = (0..coins)
                        .filter(|_| below(100) < usize::from(percent))
                        .count() as u32;
                    if count != 0 {
                        self.grant_free_refreshes(count);
                    }
                }
                ShopReward::Promote => self.promote_offer(&mut *below),
                ShopReward::BasicEquipment(count) => self.grant_basic_items(count, &mut *below),
            }
        }
    }
    fn promote_offer(&mut self, mut below: impl FnMut(usize) -> usize) {
        let Some(pool) = self.card_pool() else { return };
        let slots = (0..self.offers().len()).filter_map(|i| {
            let unit = self.shop_unit(i)?;
            let next = self.actual_cost(unit.character).next_regular()?;
            let eligible = self
                .recruitable(next.number(), unit.stars)
                .filter(move |&ch| pool.drawable(ch) >= unit.copies());
            eligible.clone().next().map(|_| (i, unit, eligible))
        });
        let Some((i, unit, candidates)) = pick(slots, &mut below) else {
            return;
        };
        let Some(replacement) = pick(candidates, &mut below) else {
            return;
        };
        let discounted = self.shop.discounted.contains(&i);
        self.set_offer(i, Some(replacement));
        if discounted {
            self.shop.discounted.push(i);
        }
        if unit.stars > 1
            && let Some(pool) = &mut self.pool
        {
            pool.reserve(replacement, unit.copies() - 1);
            self.shop.offer_stars[i] = unit.stars;
        }
    }
    pub(crate) fn open_curated_shop(
        &mut self,
        rule: CuratedShop,
        mut below: impl FnMut(usize) -> usize,
    ) {
        self.credit(rule.gold.into());
        let mut candidates: Vec<_> = self.characters_at_cost(rule.cost).collect();
        let shortage = self.has_affix(crate::affix::SHORTAGE);
        let Some(pool) = &mut self.pool else { return };
        self.shop.begin_refresh(pool, shortage, &mut below);
        candidates.retain(|&ch| pool.drawable(ch) > 0);
        for (i, offer) in self
            .shop
            .offers
            .iter_mut()
            .enumerate()
            .take(rule.count.into())
        {
            if self.shop.sold_out.contains(&i) {
                continue;
            }
            if candidates.is_empty() {
                break;
            }
            let ch = candidates.swap_remove(below(candidates.len()));
            pool.reserve(ch, 1);
            *offer = Some(ch);
        }
        let _ = self.advance_refresh_tier();
        self.finish_fixed_shop(self.shop_level(), below);
    }
}
