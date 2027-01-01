//! 4.8 GridFightTrailblazeGoods 与 GridFightRoleGlobalModifier 604202。
//! 商品价和列车前置由配置提供，补货顺序、权重与限购口径见运营备战文档。
use super::{TrailblazeOffer, TrailblazeProduct::*, TrailblazeShop, data};
use crate::{CharacterId, board::CharacterCatalog, shop::CardPool};

pub(super) const PAM_COST: u32 = 500;
const IMPLANT_INCREASE: u32 = 60;
const ENHANCEMENT_INCREASE: u32 = 40;

pub(super) fn goods(catalog: &CharacterCatalog) -> Vec<TrailblazeOffer> {
    let mut goods = data::trailblaze_goods(catalog);
    // 4.7 实战记录中，两人档已能购买开拓者，四人档可见姬子•启行。
    for offer in &mut goods {
        if let Character(ch) = offer.product {
            offer.required_tier = match catalog.s2_role(ch) {
                Some(800902) => 2,
                Some(151002) => 4,
                _ => offer.required_tier,
            };
        }
    }
    goods.push(TrailblazeOffer {
        required_tier: 2,
        price: 1,
        stock: 1,
        product: Refresh,
    });
    goods.push(TrailblazeOffer {
        required_tier: 10,
        price: 0,
        stock: 1,
        product: TrainUpgrade(data::EVOLVED_TRAIN),
    });
    goods
}

pub(super) fn in_stock(offer: &TrailblazeOffer, pool: Option<&CardPool>) -> bool {
    match offer.product {
        Character(ch) => pool.is_none_or(|p| p.drawable(ch) > 0),
        _ => true,
    }
}

impl TrailblazeShop {
    /// 距帕姆王解锁还要累计消费的开拓力。固定回放未配置目标时为 None。
    pub fn pam_remaining(&self) -> Option<u32> {
        self.pam.map(|_| PAM_COST.saturating_sub(self.spent()))
    }

    /// 本局下一个开拓改件的价格。固定回放的各件改件独立定价。
    pub fn attachment_price(&self) -> Option<u32> {
        self.slots.as_ref()?;
        self.offers
            .iter()
            .find(|o| matches!(o.product, Attachment(_)))
            .map(|o| o.price)
    }

    /// 光轨、燃料、加速共用的下一次价格。固定回放或该组售罄时为 None。
    pub fn enhancement_price(&self) -> Option<u32> {
        self.slots.as_ref()?;
        self.offers
            .iter()
            .find(|o| o.stock > 0 && matches!(o.product, TrainUpgrade(203..=205)))
            .map(|o| o.price)
    }

    // 400 是领取后返回原货架的单独一屏。沿用商品表中的 301 前置。
    fn evolution_index(&self) -> Option<usize> {
        if self.tier < 10 || self.train.id == data::EVOLVED_TRAIN {
            return None;
        }
        self.slots.as_ref()?;
        self.offers
            .iter()
            .position(|o| o.product == TrainUpgrade(data::EVOLVED_TRAIN) && self.eligible(o))
    }

    pub(super) fn displayed_slots(&self) -> Option<[Option<usize>; data::TRAILBLAZE_SLOTS]> {
        if let Some(index) = self.evolution_index() {
            let mut slots = [None; data::TRAILBLAZE_SLOTS];
            slots[0] = Some(index);
            return Some(slots);
        }
        self.slots
    }

    // 4.7 录像里四人档可补 I / II，六至八人档出现 II / III。
    // 暂以进化后的列车解锁 IV。两项幸运 IV 同样只卖 50，按商品编号分档。
    fn can_draw(&self, offer: &TrailblazeOffer) -> bool {
        if !self.eligible(offer) {
            return false;
        }
        let evolved = self.tier >= 6 && self.train.id == data::EVOLVED_TRAIN;
        match offer.product {
            TrainUpgrade(data::EVOLVED_TRAIN) => false,
            StatBonus(408..=412 | 417 | 421) => evolved,
            StatBonus(_) => !evolved && (self.tier < 6 || offer.required_tier >= 4),
            Character(_) if evolved => offer.required_tier >= 4,
            Power(30) | Item(crate::items::Consumable::TrailblazeProjector) => !evolved,
            _ => true,
        }
    }

    // 保留同屏其余货位和展示顺序。每格独立抽取，已有货位中的商品不重复入选。
    pub(super) fn restock(&mut self, pool: Option<&CardPool>, below: crate::effect::Draw<'_>) {
        let Some(mut slots) = self.slots else { return };
        // 降档只暂停购买。若把暂时未达门槛的商品清掉，可以反复换人来免费刷新。
        for slot in &mut slots {
            if let Some(i) = *slot
                && !in_stock(&self.offers[i], pool)
            {
                *slot = None;
            }
        }
        for pos in 0..slots.len() {
            if slots[pos].is_some() {
                continue;
            }
            let candidates = self.offers.iter().enumerate().filter(|(i, offer)| {
                !slots.contains(&Some(*i)) && self.can_draw(offer) && in_stock(offer, pool)
            });
            // 攻略描述刷新商品较常出现。它与普通候选的总权重暂按 1:4。
            let mut ordinary = candidates.clone().filter(|(_, o)| o.product != Refresh);
            let count = ordinary.clone().count();
            let refresh = candidates
                .filter(|(_, o)| o.product == Refresh)
                .map(|(i, _)| i)
                .next();
            let total = count
                + if refresh.is_some() {
                    count.div_ceil(4).max(1)
                } else {
                    0
                };
            if total == 0 {
                break;
            }
            let roll = if total > 1 { below(total) } else { 0 };
            slots[pos] = if roll >= count {
                refresh
            } else {
                ordinary.nth(roll).map(|(i, _)| i)
            };
        }
        self.slots = Some(slots);
    }

    // 达到阈值的那次成交发一张帕姆王，之后出售和重新入场都不重复发放。
    pub(super) fn charge(&mut self, index: usize, offer: TrailblazeOffer) -> Option<CharacterId> {
        let spent = self.spent();
        self.power -= offer.price;
        self.train.spent = spent.saturating_add(offer.price);
        let Some(slots) = &mut self.slots else {
            self.offers[index].stock -= 1;
            return None;
        };
        if offer.product == Refresh {
            slots.fill(None);
        } else {
            for slot in slots {
                if *slot == Some(index) {
                    *slot = None
                }
            }
        }
        // 两种开拓力包和每种列车升级暂按各限一次。
        if matches!(offer.product, Power(_) | TrainUpgrade(_)) {
            self.offers[index].stock = 0;
        }
        if matches!(offer.product, Attachment(_) | TrainUpgrade(203..=205)) {
            for item in &mut self.offers {
                let step = match (offer.product, item.product) {
                    (Attachment(_), Attachment(_)) => IMPLANT_INCREASE,
                    (TrainUpgrade(203..=205), TrainUpgrade(203..=205)) => ENHANCEMENT_INCREASE,
                    _ => continue,
                };
                item.price = item.price.saturating_add(step);
            }
        }
        self.pam
            .filter(|_| spent < PAM_COST && self.spent() >= PAM_COST)
    }
}
