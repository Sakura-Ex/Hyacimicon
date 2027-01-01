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
    /// 可购买的普通角色牌，星级和价格均按本轮货架确定。
    Character {
        /// 该货位的角色定义和星级。
        unit: Unit,
        /// 购买此牌的金币价格，已计入折扣。
        price: u32,
    },
    /// 第五格的阿哈专属商品。
    Aha {
        /// 该格已揭示的装备、道具或神迹。
        product: AhaProduct,
        /// 当前实际需要支付的金币。
        price: u32,
    },
}

/// 普通商店。空货位保留下标，选购使用 [操作](crate::simulation::Operation) 中的对应货位。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shop {
    /// 原始货架，空位保留为 `None`，供不应求的占位显示 [`Goods::SoldOut`]。
    pub offers: Vec<Option<Goods>>,
    /// 商店当前等级。
    pub level: u8,
    /// 本局规则允许达到的最高等级。
    pub level_cap: u8,
    /// 当前等级已积累的经验。
    pub xp: u32,
    /// 本级升级需要的总经验，达到上限时为 `None`。
    pub xp_to_next: Option<u32>,
    /// 当前购买一次经验的资源种类和价格。
    pub xp_price: ShopXpPrice,
    /// 付完经验价格后另扣的金币，余额不足 1 时为 0。
    pub xp_coin_loss: u32,
    /// 当前一至五费抽取档的概率百分数，七费阿哈并入最高档。
    pub cost_odds: [u8; 5],
    /// 下一次自动刷新是否保留现有货架。
    pub locked: bool,
    /// 当前效果是否限制普通商店交易，额外的刷新限制见 [`Self::market`]。
    pub blocked: bool,
    /// 按现有免费次数和折扣手动刷新一次应扣的金币。
    pub refresh_price: u32,
    /// 融资危机恢复原价前的剩余手刷次数，词缀未生效时为 None。
    pub financing_refreshes_left: Option<u8>,
    /// 普通常驻与位面免费刷新次数之和，专属次数由对应玩法单独记录。
    pub free_refreshes: u32,
    /// 限时免费刷新到期前剩余的备战毫秒数，未设倒计时时为 `None`。
    pub refresh_time_left: Option<u32>,
    /// 菇菇兔的市场混乱。生效时仍可购买，手动刷新暂停。
    pub market: Option<crate::companion::MarketTimer>,
    /// 当前神迹提供的返金、赠牌和阵容保底剩余次数。
    pub effects: ShopEffects,
    /// 本节点是否仍有资格在发牌时抽取神迹。
    pub miracle_ready: bool,
    /// 已绑定的开拓商店状态。关店期间保留进度，隐藏可购货架。
    pub train: Option<TrainShop>,
    /// 翡翠在场时显示的黑市招牌和轮换商品。
    pub jade: Option<crate::traits::JadeMarket>,
}

/// 开拓商店。商品下标可能不连续，沿用购买操作所需的原始编号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainShop {
    /// 开拓商店是否已打开。
    pub open: bool,
    /// 当前可消费的开拓力。
    pub power: u32,
    /// 本局已累计消费的开拓力。
    pub spent: u32,
    /// 帕姆王在本局还需消费的开拓力，已解锁时为 0。
    pub pam_remaining: Option<u32>,
    /// 下一件专属改件的开拓力价格。
    pub attachment_price: Option<u32>,
    /// 下一件光轨、燃料或加速的价格，售罄时为 None。
    pub enhancement_price: Option<u32>,
    /// 按取得顺序列出的属性与列车升级。
    pub upgrades: Vec<TrailblazeProduct>,
    /// 已展示的商品下标和当前报价。购买时使用元组中的下标，可能不连续。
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
