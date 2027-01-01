use crate::{
    RunState, Unit,
    shop::{AhaProduct, ShopEffects, ShopOffer},
    traits::{TrailblazeOffer, TrailblazeProduct},
    transaction::ShopXpPrice,
};

/// 已显示的商品，价格计入当前折扣和星级。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goods {
    /// 「供不应求」占据的货位。购买后腾出的空位另用 None 表示。
    SoldOut,
    Character {
        unit: Unit,
        price: u32,
    },
    Aha {
        product: AhaProduct,
        price: u32,
    },
}

/// 普通商店。空货位保留下标，选购使用 [操作](crate::simulation::Operation) 中的对应货位。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shop {
    pub offers: Vec<Option<Goods>>,
    pub level: u8,
    pub level_cap: u8,
    pub xp: u32,
    pub xp_to_next: Option<u32>,
    pub xp_price: ShopXpPrice,
    /// 付完经验价格后另扣的金币，余额不足 1 时为 0。
    pub xp_coin_loss: u32,
    pub cost_odds: [u8; 5],
    pub locked: bool,
    pub blocked: bool,
    pub refresh_price: u32,
    /// 融资危机恢复原价前的剩余手刷次数，词缀未生效时为 None。
    pub financing_refreshes_left: Option<u8>,
    pub free_refreshes: u32,
    pub refresh_time_left: Option<u32>,
    /// 菇菇兔的市场混乱。生效时仍可购买，手动刷新暂停。
    pub market: Option<crate::companion::MarketTimer>,
    pub effects: ShopEffects,
    pub miracle_ready: bool,
    pub train: Option<TrainShop>,
    pub jade: Option<crate::traits::JadeMarket>,
}

/// 开拓商店。商品下标可能不连续，沿用购买操作所需的原始编号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainShop {
    pub open: bool,
    pub power: u32,
    pub spent: u32,
    /// 帕姆王在本局还需消费的开拓力，已解锁时为 0。
    pub pam_remaining: Option<u32>,
    /// 下一件专属改件的开拓力价格。
    pub attachment_price: Option<u32>,
    /// 下一件光轨、燃料或加速的价格，售罄时为 None。
    pub enhancement_price: Option<u32>,
    pub upgrades: Vec<TrailblazeProduct>,
    pub offers: Vec<(usize, TrailblazeOffer)>,
}

impl From<&RunState> for Shop {
    fn from(run: &RunState) -> Self {
        let offers = (0..run.shop.offers().len())
            .map(|i| {
                Some(match run.shop.offer(i)? {
                    ShopOffer::SoldOut => Goods::SoldOut,
                    ShopOffer::Character(_) => Goods::Character {
                        unit: run.shop.unit(i)?,
                        price: run.shop_unit_price(i)?,
                    },
                    ShopOffer::Aha(product) => Goods::Aha {
                        product,
                        price: run.aha_offer_price()?,
                    },
                })
            })
            .collect();
        Self {
            offers,
            level: run.economy.level(),
            level_cap: run.shop_level_cap(),
            xp: run.economy.experience(),
            xp_to_next: run.shop_xp_to_next(),
            xp_price: run.shop_xp_price(),
            xp_coin_loss: run.shop_xp_coin_loss(),
            cost_odds: *run.shop_cost_odds(),
            locked: run.shop.locked(),
            blocked: run.effects.shop_actions_blocked(),
            refresh_price: run.shop_refresh_price(),
            financing_refreshes_left: run.financing_refreshes_left(),
            free_refreshes: run.free_shop_refreshes(),
            market: run.companion.market_refreshes(),
            refresh_time_left: run.effects.refresh_time_left(),
            effects: run.shop.effects(),
            miracle_ready: run.shop.miracle_ready(),
            jade: run.jade_market().copied(),
            train: run.traits.trailblaze_shop().map(|shop| TrainShop {
                open: shop.is_open(),
                power: shop.power(),
                spent: shop.spent(),
                pam_remaining: shop.pam_remaining(),
                attachment_price: shop.attachment_price(),
                enhancement_price: shop.enhancement_price(),
                upgrades: shop.upgrades().to_vec(),
                offers: if shop.is_open() {
                    shop.offers().map(|(i, &item)| (i, item)).collect()
                } else {
                    Vec::new()
                },
            }),
        }
    }
}
