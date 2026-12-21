use crate::{CharacterId, Consumable, RunState, TraitId};

const TIERS: [usize; 5] = [2, 4, 6, 8, 10];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailblazeProduct {
    Character(CharacterId),
    Item(Consumable),
    Attachment(u32),
    Power(u32),
    StatBonus(u32),
    TrainUpgrade(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailblazeOffer {
    pub required_tier: usize,
    pub price: u32,
    pub stock: u32,
    pub product: TrailblazeProduct,
}

#[derive(Clone, Debug)]
pub struct TrailblazeShop {
    trait_id: TraitId,
    tier: usize,
    power: u32,
    spent: u32,
    open: bool,
    offers: Box<[TrailblazeOffer]>,
    upgrades: Vec<TrailblazeProduct>,
}

impl TrailblazeShop {
    pub fn power(&self) -> u32 {
        self.power
    }
    pub fn spent(&self) -> u32 {
        self.spent
    }
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 按购买顺序记录属性加成和列车强化，供战斗端读取。
    pub fn upgrades(&self) -> &[TrailblazeProduct] {
        &self.upgrades
    }

    /// 下标来自当局商品表，不随解锁或售罄变化。
    pub fn offers(&self) -> impl Iterator<Item = (usize, &TrailblazeOffer)> {
        self.offers
            .iter()
            .enumerate()
            .filter(|(_, offer)| self.available(offer))
    }

    fn available(&self, offer: &TrailblazeOffer) -> bool {
        self.open && self.tier >= offer.required_tier && offer.stock > 0
    }
}

impl RunState {
    /// 传入本局固定商品。首次绑定后保留库存和累计消费。
    pub fn enable_trailblaze_shop(
        &mut self,
        id: TraitId,
        offers: impl Into<Box<[TrailblazeOffer]>>,
    ) -> bool {
        if self.traits.trailblaze.is_some()
            || id.index() >= self.catalog.trait_count()
            || self.catalog.trait_definition(id).thresholds.as_ref() != TIERS
        {
            return false;
        }
        let offers = offers.into();
        if offers.iter().any(|offer| {
            !TIERS.contains(&offer.required_tier)
                || match offer.product {
                    TrailblazeProduct::Character(character) => {
                        character.index() >= self.catalog.tier_range(4).end
                    }
                    TrailblazeProduct::Attachment(_) => offer.required_tier < 6,
                    _ => false,
                }
        }) {
            return false;
        }
        self.traits.trailblaze = Some(Box::new(TrailblazeShop {
            trait_id: id,
            tier: self.trait_status(id).active_threshold,
            power: 0,
            spent: 0,
            open: false,
            offers,
            upgrades: Vec::new(),
        }));
        true
    }

    pub fn trailblaze_shop(&self) -> Option<&TrailblazeShop> {
        self.traits.trailblaze.as_deref()
    }

    pub(super) fn sync_trailblaze(&mut self) {
        let Some(shop) = &mut self.traits.trailblaze else {
            return;
        };
        shop.tier = self.traits.counts[shop.trait_id.index()].active_threshold;
        if shop.tier == 0 {
            shop.open = false;
        }
    }

    pub(crate) fn join_trailblaze(&mut self, character: CharacterId, power: u32) -> bool {
        let Some(shop) = &mut self.traits.trailblaze else {
            return false;
        };
        let id = shop.trait_id;
        shop.power += power;
        self.add_extra_trait(character, id);
        true
    }

    pub(crate) fn enter_trailblaze_node(&mut self) {
        let power = self.pam_trailblaze_power();
        if let Some(shop) = &mut self.traits.trailblaze {
            shop.power += power;
        }
    }

    pub(crate) fn settle_trailblaze(&mut self) {
        let Some(shop) = &mut self.traits.trailblaze else {
            return;
        };
        shop.power += match shop.tier {
            2 => 20,
            4 => 45,
            6 => 75,
            8 => 125,
            10 => 225,
            _ => 0,
        };
    }

    pub fn open_trailblaze_shop(&mut self) -> bool {
        let Some(shop) = &mut self.traits.trailblaze else {
            return false;
        };
        shop.open = shop.tier > 0;
        shop.open
    }

    pub fn close_trailblaze_shop(&mut self) {
        if let Some(shop) = &mut self.traits.trailblaze {
            shop.open = false;
        }
    }

    /// 每次购买一件。未开店、未解锁、售罄、货位无效或余额不足时原样返回。
    pub fn buy_trailblaze_offer(&mut self, index: usize) -> bool {
        let Some(shop) = &mut self.traits.trailblaze else {
            return false;
        };
        let Some(&offer) = shop.offers.get(index) else {
            return false;
        };
        if !shop.available(&offer) || shop.power < offer.price {
            return false;
        }
        shop.power -= offer.price;
        shop.spent += offer.price;
        shop.offers[index].stock -= 1;
        use TrailblazeProduct::*;
        match offer.product {
            Character(id) => self.grant_reward_character(id),
            Item(item) => self.grant_consumable(item),
            Attachment(id) => {
                self.add_equipment(id);
            }
            Power(amount) => shop.power += amount,
            StatBonus(_) | TrainUpgrade(_) => shop.upgrades.push(offer.product),
        }
        true
    }
}

#[cfg(test)]
mod tests;
