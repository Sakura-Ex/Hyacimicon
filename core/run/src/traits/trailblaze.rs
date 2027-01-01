//! 开拓商店。整局按实际货位购买和补货，固定商品回放按传入库存出售。
mod shelf;
use crate::{
    CharacterId, RunState, generated_run_catalog as data, items::Consumable,
    route::session::TrainRules, traits::TraitId,
};

pub(crate) enum TrainEffect {
    Engine {
        parent: Option<u32>,
        speed: u16,
        base_percent: u16,
        per_power_bp: u16,
    },
    Track {
        limit: u16,
        gain: u16,
        power: u16,
    },
    Fuel(u16),
    Acceleration(u16),
}

const TIERS: [usize; 5] = [2, 4, 6, 8, 10];

/// 一格开拓商店商品的实际产出，使用开拓力支付。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailblazeProduct {
    /// 招募指定角色定义的一张角色牌。
    Character(CharacterId),
    /// 发放指定类别的道具。
    Item(Consumable),
    /// 发放指定定义编号的开拓改件。
    Attachment(u32),
    /// 成交后增加的开拓力点数。
    Power(u32),
    /// 按商品编号记录一项属性强化。
    StatBonus(u32),
    /// 按商品编号登记一次列车升级或强化。
    TrainUpgrade(u32),
    /// 999「全部刷新」占用一个货位，购买后重新抽取整组。
    Refresh,
}

/// 开拓商品的门槛、当前价格、库存和产出。用 [`TrailblazeShop::offers`] 查看可购买项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailblazeOffer {
    /// 购买时需要达到的最低开拓银轨人数档。
    pub required_tier: usize,
    /// 购买一次扣除的开拓力，免费进化为零。
    pub price: u32,
    /// 当前剩余可购次数，耗尽后从可购列表隐藏。
    pub stock: u32,
    /// 成交后执行的奖励或货架变化。
    pub product: TrailblazeProduct,
}

/// 本局开拓力、货架及列车强化进度。关店后保留已购强化与累计消费。
#[derive(Clone, Debug)]
pub struct TrailblazeShop {
    trait_id: TraitId,
    tier: usize,
    power: u32,
    train: TrainRules,
    acceleration: u32,
    open: bool,
    offers: Box<[TrailblazeOffer]>,
    pam: Option<CharacterId>,
    // 固定回放出售传入的整张表。S2 从商品目录抽取四格，格内只存目录下标。
    slots: Option<[Option<usize>; data::TRAILBLAZE_SLOTS]>,
    upgrades: Vec<TrailblazeProduct>,
}

impl TrailblazeShop {
    /// 可用于购买商品的开拓力余额。
    pub fn power(&self) -> u32 {
        self.power
    }
    /// 已计入列车成长的累计开拓力消费。
    pub fn spent(&self) -> u32 {
        self.train.spent
    }

    /// 用当前累计消费和所有强化重算本场列车。羁绊失活期间保留强化。
    pub fn train(&self) -> Option<TrainRules> {
        if self.tier == 0 {
            return None;
        }
        let mut train = self.train;
        train.speed = train
            .speed
            .map(|speed| speed.saturating_add(self.acceleration));
        Some(train)
    }

    fn install(&mut self, id: u32) {
        let Some(effect) = data::train_effect(id) else {
            return;
        };
        let train = &mut self.train;
        match effect {
            TrainEffect::Engine {
                parent,
                speed,
                base_percent,
                per_power_bp,
            } => {
                train.id = id;
                train.speed = parent.map(|_| u32::from(speed));
                train.base_percent = base_percent;
                train.per_power_bp = per_power_bp;
            }
            TrainEffect::Track { limit, gain, power } => train.add_track(limit, gain, power),
            TrainEffect::Fuel(amount) => train.fuel = train.fuel.saturating_add(amount),
            TrainEffect::Acceleration(amount) => {
                self.acceleration = self.acceleration.saturating_add(amount.into())
            }
        }
    }
    /// 商店是否打开。打开后从 [`Self::offers`] 读取下标与价格。
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 按取得顺序记录属性加成和列车强化。整局模式包含羁绊授予的列车。
    pub fn upgrades(&self) -> &[TrailblazeProduct] {
        &self.upgrades
    }

    /// 下标来自当局商品表，不随解锁或售罄变化。
    pub fn offers(&self) -> impl Iterator<Item = (usize, &TrailblazeOffer)> {
        let slots = self.displayed_slots();
        let len = slots.as_ref().map_or(self.offers.len(), |s| s.len());
        (0..len).filter_map(move |i| {
            let index = match &slots {
                Some(slots) => slots[i]?,
                None => i,
            };
            let offer = &self.offers[index];
            (self.open && self.eligible(offer)).then_some((index, offer))
        })
    }

    fn eligible(&self, offer: &TrailblazeOffer) -> bool {
        if self.tier < offer.required_tier || offer.stock == 0 {
            return false;
        }
        if let TrailblazeProduct::Character(ch) = offer.product
            && Some(ch) == self.pam
            && self.spent() < shelf::PAM_COST
        {
            return false;
        }
        if let TrailblazeProduct::TrainUpgrade(id) = offer.product
            && let Some(TrainEffect::Engine { parent, .. }) = data::train_effect(id)
        {
            return parent == Some(self.train.id);
        }
        true
    }

    fn available(&self, index: usize, offer: &TrailblazeOffer) -> bool {
        self.open
            && self.eligible(offer)
            && self
                .displayed_slots()
                .as_ref()
                .is_none_or(|slots| slots.contains(&Some(index)))
    }
}

impl super::Traits {
    /// 已绑定开拓商店时返回当前进度，关店后仍可查询。
    pub fn trailblaze_shop(&self) -> Option<&TrailblazeShop> {
        self.trailblaze.as_deref()
    }

    pub(super) fn sync_trailblaze(&mut self) {
        let Some(shop) = &mut self.trailblaze else {
            return;
        };
        shop.tier = self.counts[shop.trait_id.index()].active_threshold;
        if shop.tier == 0 {
            shop.open = false;
        } else if shop.slots.is_some() && shop.upgrades.is_empty() {
            shop.upgrades
                .push(TrailblazeProduct::TrainUpgrade(data::INITIAL_TRAIN));
        }
    }

    pub(crate) fn grant_trailblaze_power(&mut self, power: u32) {
        if let Some(shop) = &mut self.trailblaze {
            shop.power = shop.power.saturating_add(power);
        }
    }

    pub(crate) fn train_fuel(&self) -> u32 {
        self.trailblaze_shop()
            .filter(|shop| shop.tier > 0)
            .map_or(0, |shop| shop.train.fuel.into())
    }

    pub(crate) fn trailblaze_income(&self) -> u32 {
        self.trailblaze_shop()
            .map_or(0, |shop| data::trailblaze_income(shop.tier))
    }

    pub(crate) fn open_trailblaze_shop(&mut self) -> bool {
        let Some(shop) = &mut self.trailblaze else {
            return false;
        };
        shop.open = shop.tier > 0;
        shop.open
    }

    pub(crate) fn close_trailblaze_shop(&mut self) -> bool {
        self.trailblaze
            .as_mut()
            .is_some_and(|shop| std::mem::take(&mut shop.open))
    }
}

impl RunState {
    pub(crate) fn enable_s2_trailblaze_shop(&mut self) {
        let id = self.catalog.s2_trait(100502).expect("S2 目录包含开拓银轨");
        let goods = shelf::goods(&self.catalog);
        assert!(self.bind_trailblaze_shop(id, goods.into_boxed_slice(), true));
        let pam = self.catalog.s2_character(crate::items::PAM);
        if let (Some(ch), Some(pool)) = (pam, &mut self.pool) {
            pool.set_role_locked(ch, true);
        }
        if let Some(shop) = &mut self.traits.trailblaze {
            shop.pam = pam;
        }
        self.traits.sync_trailblaze();
    }

    /// 传入本局固定商品。首次绑定后保留库存和累计消费。固定货架不接受随机刷新的商品。
    /// 固定回放使用传入的升级表。赛季目录以外的自定义属性和列车商品仅记录在 [TrailblazeShop::upgrades]。
    pub fn enable_trailblaze_shop(
        &mut self,
        id: TraitId,
        offers: impl Into<Box<[TrailblazeOffer]>>,
    ) -> bool {
        self.bind_trailblaze_shop(id, offers.into(), false)
    }

    fn bind_trailblaze_shop(
        &mut self,
        id: TraitId,
        offers: Box<[TrailblazeOffer]>,
        random_shelf: bool,
    ) -> bool {
        if self.traits.trailblaze.is_some()
            || id.index() >= self.catalog.trait_count()
            || self.catalog.trait_definition(id).thresholds.as_ref() != TIERS
        {
            return false;
        }
        if offers.iter().any(|offer| {
            !TIERS.contains(&offer.required_tier)
                || match offer.product {
                    TrailblazeProduct::Character(character) => {
                        character.index() >= self.catalog.tier_range(4).end
                    }
                    TrailblazeProduct::Attachment(_) => offer.required_tier < 6,
                    TrailblazeProduct::Refresh => !random_shelf || offer.price != 1,
                    _ => false,
                }
        }) {
            return false;
        }
        let mut shop = TrailblazeShop {
            trait_id: id,
            tier: self.traits.status(id).active_threshold,
            power: 0,
            train: TrainRules::default(),
            acceleration: 0,
            open: false,
            offers,
            slots: random_shelf.then_some([None; data::TRAILBLAZE_SLOTS]),
            pam: None,
            upgrades: Vec::new(),
        };
        shop.install(data::INITIAL_TRAIN);
        self.traits.trailblaze = Some(Box::new(shop));
        true
    }

    pub(crate) fn join_trailblaze(&mut self, character: CharacterId, power: u32) -> bool {
        let Some(shop) = &mut self.traits.trailblaze else {
            return false;
        };
        let id = shop.trait_id;
        shop.power = shop.power.saturating_add(power);
        self.add_extra_trait(character, id);
        true
    }

    pub(crate) fn enter_trailblaze_node(&mut self) {
        // 开拓力随节点结算。换节点保留未售的商品，开店时再检查角色库存和羁绊。
        self.traits
            .grant_trailblaze_power(self.pam_trailblaze_power());
    }

    pub(crate) fn show_trailblaze_shop(&mut self, below: crate::effect::Draw<'_>) -> bool {
        if self
            .traits
            .trailblaze_shop()
            .is_some_and(TrailblazeShop::is_open)
            || !self.traits.open_trailblaze_shop()
        {
            return false;
        }
        if let Some(shop) = &mut self.traits.trailblaze {
            shop.restock(self.pool.as_ref(), below);
        }
        true
    }

    /// 购买固定回放商品。整局的随机货架用 [Self::buy_trailblaze_offer_with]。
    pub fn buy_trailblaze_offer(&mut self, index: usize) -> bool {
        if self
            .traits
            .trailblaze_shop()
            .is_none_or(|s| s.slots.is_some())
        {
            return false;
        }
        self.purchase_trailblaze(index)
    }

    /// 购买已展示的商品并按当前羁绊补货。传入 [TrailblazeShop::offers] 给出的下标。
    /// 「全部刷新」重抽四格。领取十人档的免费列车进化后恢复原货架。
    /// 余额不足、已关店或商品失效时保留余额、货架和随机源。
    pub fn buy_trailblaze_offer_with(
        &mut self,
        index: usize,
        mut below: impl FnMut(usize) -> usize,
    ) -> bool {
        if !self.purchase_trailblaze(index) {
            return false;
        }
        if let Some(shop) = &mut self.traits.trailblaze {
            shop.restock(self.pool.as_ref(), &mut below);
        }
        true
    }

    fn purchase_trailblaze(&mut self, index: usize) -> bool {
        let Some(shop) = &mut self.traits.trailblaze else {
            return false;
        };
        let Some(&offer) = shop.offers.get(index) else {
            return false;
        };
        if !shop.available(index, &offer)
            || shop.power < offer.price
            || (shop.slots.is_some() && !shelf::in_stock(&offer, self.pool.as_ref()))
        {
            return false;
        }
        let unlock = shop.charge(index, offer);
        use TrailblazeProduct::*;
        match offer.product {
            Refresh => {}
            Character(id) => self.grant_reward_character(id),
            Item(item) => self.grant_consumable(item),
            Attachment(id) => {
                self.grant_equipment(id);
            }
            Power(amount) => shop.power = shop.power.saturating_add(amount),
            StatBonus(id) => {
                use crate::effect::{Effect, MemberRule, Modifier};
                let target = crate::effect::MemberTarget::ActiveTrait(shop.trait_id);
                shop.upgrades.push(offer.product);
                if let Some(bonuses) = data::trailblaze_stat(id) {
                    self.bind_effects(
                        crate::effect::EffectSource::TrailblazeGood(id),
                        &[Effect::Modify(Modifier::Member(MemberRule::Targeted {
                            target,
                            bonuses,
                        }))],
                    );
                }
            }
            TrainUpgrade(id) => {
                shop.install(id);
                shop.upgrades.push(offer.product);
            }
        }
        if let Some(ch) = unlock {
            if let Some(pool) = &mut self.pool {
                pool.set_role_locked(ch, false);
            }
            self.grant_reward_character(ch);
        }
        true
    }
}

#[cfg(test)]
mod tests;
