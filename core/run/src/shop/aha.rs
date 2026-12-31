mod miracle;
use super::PurchaseError;
use crate::{Consumable, EquipmentBox, EquipmentBoxKind, EquipmentKind, Position, RunState};
pub use miracle::Miracle;

pub(super) const AHA_SLOT: usize = 4;

/// 第五格各结果的相对权重。全零时沿用普通角色发牌。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AhaShopWeights {
    pub character: u16,
    pub basic: u16,
    pub advanced: u16,
    pub basic_box: u16,
    pub wrench: u16,
    pub furnace: u16,
    pub privilege_card: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AhaProduct {
    Miracle(Miracle),
    Basic(u32),
    Advanced(u32),
    BasicBox,
    RemovalWrench,
    Furnace,
    PrivilegeCard,
}

impl AhaProduct {
    pub fn price(self) -> u32 {
        match self {
            Self::Miracle(miracle) => miracle.price(),
            Self::Basic(_) => 4,
            Self::Advanced(_) | Self::BasicBox => 6,
            Self::RemovalWrench | Self::Furnace => 1,
            Self::PrivilegeCard => 0,
        }
    }

    pub(super) fn draw(
        lord: Option<(&crate::MoonLordRules, u8)>,
        miracle_ready: bool,
        stars: usize,
        weights: &[AhaShopWeights; 2],
        items: &crate::items::Items,
        below: &mut impl FnMut(usize) -> usize,
    ) -> Option<Self> {
        if miracle_ready && let Some((rules, cost)) = lord {
            let chance = usize::from(rules.miracle_chance);
            if chance == 100 || (chance > 0 && below(100) < chance) {
                return Some(Self::Miracle(Miracle::draw(cost == 7, below)));
            }
        }
        if stars < 2 {
            return None;
        }
        lord.and_then(|(rules, _)| rules.enhanced_props)
            .unwrap_or(weights[usize::from(stars >= 3)])
            .draw(items, below)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopOffer {
    /// 供不应求产生的「卖掉了」占位，不能购买。
    SoldOut,
    Character(crate::CharacterId),
    Aha(AhaProduct),
}

impl AhaShopWeights {
    fn draw(
        self,
        items: &crate::items::Items,
        below: &mut impl FnMut(usize) -> usize,
    ) -> Option<AhaProduct> {
        let basic = items.aha_definitions(EquipmentKind::Basic);
        let advanced = items.aha_definitions(EquipmentKind::Advanced);
        let weights = [
            self.character,
            if basic.is_empty() { 0 } else { self.basic },
            if advanced.is_empty() {
                0
            } else {
                self.advanced
            },
            if basic.len() < 4 { 0 } else { self.basic_box },
            self.wrench,
            self.furnace,
            self.privilege_card,
        ];
        let total: usize = weights.iter().map(|&w| usize::from(w)).sum();
        if total == usize::from(self.character) {
            return None;
        }
        match crate::sampling::weighted_index(&weights, below(total)) {
            0 => None,
            1 => Some(AhaProduct::Basic(basic[below(basic.len())])),
            2 => Some(AhaProduct::Advanced(advanced[below(advanced.len())])),
            3 => Some(AhaProduct::BasicBox),
            4 => Some(AhaProduct::RemovalWrench),
            5 => Some(AhaProduct::Furnace),
            _ => Some(AhaProduct::PrivilegeCard),
        }
    }
}

impl RunState {
    /// 节点入场时从能升一费的不同货位中等概率选择，最多替换两格。
    pub(super) fn upgrade_moon_lord_offers(
        &mut self,
        protected: usize,
        mut below: impl FnMut(usize) -> usize,
    ) {
        let Some(lord) = self.moon_lord_progress().filter(|p| p.active) else {
            return;
        };
        let ceiling = lord.cost.min(5);
        let mut previous = None;
        for _ in 0..if lord.cost == 4 { 1 } else { 2 } {
            let pool = self.pool.as_ref().unwrap();
            let eligible = || {
                self.offers()
                    .iter()
                    .enumerate()
                    .skip(protected)
                    .filter_map(|(index, offer)| {
                        let ch = (*offer)?;
                        let next = self.actual_cost(ch).next_regular()?;
                        let group = self.draw_group(super::DealTarget::ExactCost(next));
                        (Some(index) != previous
                            && next.number() <= ceiling
                            && pool.available(group) > 0)
                            .then_some((index, ch, group))
                    })
            };
            let count = eligible().count();
            if count == 0 {
                break;
            }
            let pick = if count == 1 { 0 } else { below(count) };
            let (index, old, group) = eligible().nth(pick).unwrap();
            let pool = self.pool.as_mut().unwrap();
            let replacement = pool.draw_group(group, &mut below);
            pool.return_copies(old, self.shop.offered_unit(index, old).copies());
            if let Some(stars) = self.shop.offer_stars.get_mut(index) {
                *stars = 1;
            }
            self.shop.offers[index] = Some(replacement);
            previous = Some(index);
        }
    }

    /// 分别设置五欢愉和六欢愉以上的商品权重，下一次刷新生效。
    pub fn set_aha_shop_weights(&mut self, five: AhaShopWeights, six: AhaShopWeights) {
        self.shop.aha_weights = [five, six];
    }

    /// 按货位读取角色、阿哈商品或「卖掉了」。第五格对应下标 4，已买走的商品返回 None。
    pub fn shop_offer(&self, index: usize) -> Option<ShopOffer> {
        if self.shop.sold_out.contains(&index) {
            return Some(ShopOffer::SoldOut);
        }
        if index == AHA_SLOT
            && let Some(product) = self.shop.aha_offer
        {
            return Some(ShopOffer::Aha(product));
        }
        self.offers()
            .get(index)
            .copied()
            .flatten()
            .map(ShopOffer::Character)
    }

    fn aha_price(&self, product: AhaProduct) -> u32 {
        let extra = match product {
            AhaProduct::Basic(_) | AhaProduct::Advanced(_) => {
                self.effects.shop().shared_aha.unwrap_or_default()
            }
            _ => 0,
        };
        product.price().saturating_add(extra.into())
    }

    /// 第五格阿哈商品的实际购入价。独乐乐不如众乐乐只影响简易和进阶装备。
    pub fn aha_offer_price(&self) -> Option<u32> {
        self.shop.aha_offer.map(|product| self.aha_price(product))
    }

    /// 按货架上保留的商品成交，不重新抽取或判断当前羁绊。
    pub fn buy_aha_offer(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<AhaProduct, PurchaseError> {
        self.require_shop_ready()?;
        let product = self.shop.aha_offer.ok_or(PurchaseError::EmptyOffer)?;
        let price = self.aha_price(product);
        let balance = self.coins();
        let Some(remaining) = balance.checked_sub(price) else {
            return Err(PurchaseError::InsufficientCoins);
        };
        // 先为返金币的神迹腾出余额。商品发放失败时不记消费，保留原价款和货架。
        self.set_coins(remaining);
        let next_offer = match self.grant_aha_product(product, below) {
            Ok(next) => next,
            Err(error) => {
                self.set_coins(balance);
                return Err(error);
            }
        };
        self.record_spending(price);
        self.shop.aha_offer = next_offer;
        Ok(product)
    }

    fn grant_aha_product(
        &mut self,
        product: AhaProduct,
        below: impl FnMut(usize) -> usize,
    ) -> Result<Option<AhaProduct>, PurchaseError> {
        let mut next_offer = None;
        match product {
            AhaProduct::Miracle(miracle) => {
                next_offer = self.apply_miracle(miracle, below)?;
                self.shop.miracle_ready = false;
            }
            AhaProduct::Basic(id) | AhaProduct::Advanced(id) => {
                self.add_aha_equipment(id)
                    .ok_or(PurchaseError::EmptyOffer)?;
            }
            AhaProduct::BasicBox => {
                let slot = self
                    .bench()
                    .iter()
                    .position(Option::is_none)
                    .ok_or(PurchaseError::BenchFull)?;
                self.board.set_box(
                    Position::Bench(slot),
                    Some(EquipmentBox::new(EquipmentBoxKind::AhaBasic)),
                );
            }
            AhaProduct::RemovalWrench => self.grant_consumable(Consumable::AhaRemovalWrench),
            AhaProduct::Furnace => self.grant_consumable(Consumable::AhaFurnace),
            AhaProduct::PrivilegeCard => self.grant_consumable(Consumable::AhaPrivilegeCard),
        }
        Ok(next_offer)
    }
}

#[cfg(test)]
mod tests;
