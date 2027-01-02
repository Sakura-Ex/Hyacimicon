//! 4.8 GridFightJadeUniqueTrait 与 GridFightBasicBonusPoolV2。招牌和轮换分别抽取。
use crate::{
    RunState,
    effect::Draw,
    items::{Consumable, EquipmentBoxKind, EquipmentKind},
    reward::ResolvedReward,
};

/// 黑市商品编号。购买时取自当前的 [JadeMarket]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct JadeSku(u16);
impl JadeSku {
    /// 返回该黑市商品的配置编号。
    pub fn id(self) -> u16 {
        self.0
    }
}

/// 购买一整份黑市商品需要支付的资源和数量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum JadePrice {
    /// 消耗的金币数。
    Coins(u32),
    /// 按战斗外规则支付的生命点数。
    Health(u32),
}

/// 黑市单份商品的产出类型，每次成交的数量由 [`JadeOffer::quantity`] 给出。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum JadeProduct {
    /// 直接入账的金币。
    Coins,
    /// 恢复生命，最多恢复至上限。
    Health,
    /// 增加商店经验，可触发升级。
    Experience,
    /// 增加普通商店免费手动刷新次数。
    ShopRefreshes,
    /// 按指定定义编号发放装备。
    Equipment(u32),
    /// 成交时从进阶装备池抽取。
    RandomAdvanced,
    /// 按指定种类发放道具。
    Item(Consumable),
    /// 按指定种类发放箱子。
    Box(EquipmentBoxKind),
}

/// 一格可购买的黑市商品。提交时使用当前货架中的 [`Self::sku`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct JadeOffer {
    /// 标识该商品的编号，刷新后应重新查询。
    pub sku: JadeSku,
    /// 一次购买的总价，包含全部份数。
    pub price: JadePrice,
    /// 购买后发放的奖励类别。
    pub product: JadeProduct,
    /// 按商品类别计量的一次购买所得点数、次数或件数。
    pub quantity: u8,
}

/// 招牌在本局固定。轮换区前 rank 格已开放，买过的格子留空。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct JadeMarket {
    /// 本局固定且允许重复购买的招牌商品。
    pub signature: JadeOffer,
    /// 由已上阵翡翠的最高星级决定的轮换区开放格数。
    pub rank: u8,
    /// 轮换区三格，售出和未开放的位置均为 `None`。
    pub rotating: [Option<JadeOffer>; 3],
}
impl JadeMarket {
    /// 先返回招牌，再按货位返回尚未售出的轮换商品。
    pub fn offers(&self) -> impl Iterator<Item = JadeOffer> + '_ {
        std::iter::once(self.signature).chain(self.rotating.iter().flatten().copied())
    }
    /// 三格全部开放时可手动重抽轮换区。
    pub fn can_refresh(&self) -> bool {
        self.rank == 3
    }

    fn restock(&mut self, draw: Draw<'_>) {
        let count = usize::from(self.rank);
        let indices = crate::sampling::distinct_prefix::<3>(ROTATING.len(), count, draw);
        self.rotating = std::array::from_fn(|i| (i < count).then(|| ROTATING[indices[i]]));
    }
}

#[derive(Clone, Debug)]
pub(super) struct Ledger {
    shop: JadeMarket,
    due: bool,
}

impl super::Traits {
    pub(crate) fn enter_jade_node(&mut self) {
        if let Some(entry) = &mut self.jade {
            entry.due = true;
        }
    }
}

impl RunState {
    fn jade_stars(&self) -> Option<u8> {
        if self.s2_tier(300402) == 0 {
            return None;
        }
        self.board
            .fielded_units()
            .map(|unit| self.unit(unit))
            .find(|unit| self.catalog().s2_role(unit.character) == Some(131402))
            .map(|unit| unit.stars.clamp(1, 3))
    }

    pub(super) fn sync_jade(&mut self, draw: Draw<'_>) {
        let Some(stars) = self.jade_stars() else {
            return;
        };
        let entry = self.traits.jade.get_or_insert_with(|| {
            Box::new(Ledger {
                shop: JadeMarket {
                    signature: SIGNATURE[draw(SIGNATURE.len())],
                    rank: stars,
                    rotating: [None; 3],
                },
                due: true,
            })
        });
        if entry.due || stars > entry.shop.rank {
            entry.shop.rank = stars.max(entry.shop.rank);
            entry.shop.restock(draw);
            entry.due = false;
        }
    }

    /// 翡翠在场时读取已揭示的黑市。下场保留本节点已售记录。
    pub fn jade_market(&self) -> Option<&JadeMarket> {
        let entry = self.traits.jade.as_ref()?;
        self.jade_stars()?;
        (!entry.due).then_some(&entry.shop)
    }

    pub(crate) fn refresh_jade(&mut self, draw: Draw<'_>) -> bool {
        if !self.jade_market().is_some_and(JadeMarket::can_refresh) {
            return false;
        }
        self.traits
            .jade
            .as_mut()
            .expect("visible shop")
            .shop
            .restock(draw);
        true
    }

    pub(crate) fn buy_jade(&mut self, sku: JadeSku, draw: Draw<'_>) -> bool {
        let Some(offer) = self
            .jade_market()
            .and_then(|m| m.offers().find(|o| o.sku == sku))
        else {
            return false;
        };
        match offer.price {
            JadePrice::Coins(n) if self.economy.coins() >= n => self.pay_checked(n),
            JadePrice::Health(n) if self.health.current > n => self.spend_health(n),
            _ => return false,
        }
        let stock = &mut self
            .traits
            .jade
            .as_mut()
            .expect("visible shop")
            .shop
            .rotating;
        if let Some(slot) = stock.iter_mut().find(|x| x.is_some_and(|o| o.sku == sku)) {
            *slot = None;
        }
        let count = offer.quantity;
        let amount = u32::from(count);
        use JadeProduct::*;
        match offer.product {
            Coins => self.economy.credit(amount),
            Health => {
                self.health.current = self
                    .health
                    .current
                    .saturating_add(amount)
                    .min(self.health.maximum)
            }
            Experience => self.grant_income(0, amount),
            ShopRefreshes => self.economy.grant_free_refreshes(amount),
            Equipment(id) => self.grant_copies(ResolvedReward::Equipment(id), count),
            Item(kind) => self.grant_copies(ResolvedReward::Item(kind), count),
            Box(kind) => self.grant_copies(ResolvedReward::Box(kind), count),
            RandomAdvanced => self.grant_random_equipment(EquipmentKind::Advanced, amount, draw),
        }
        true
    }
}

const fn coins(id: u16, cost: u32, product: JadeProduct, quantity: u8) -> JadeOffer {
    JadeOffer {
        sku: JadeSku(id),
        price: JadePrice::Coins(cost),
        product,
        quantity,
    }
}
const fn health(id: u16, quantity: u8) -> JadeOffer {
    JadeOffer {
        sku: JadeSku(id),
        price: JadePrice::Health(10),
        product: JadeProduct::Coins,
        quantity,
    }
}
use Consumable::*;
use EquipmentBoxKind::{Hiring, StarEmblem};
use JadeProduct::{
    Box as Chest, Equipment, Experience, Health, Item, RandomAdvanced, ShopRefreshes,
};

// 未给出份数的组合按实战记录和试算值发放，见运营备战文档。
const SIGNATURE: [JadeOffer; 14] = [
    coins(10001, 3, ShopRefreshes, 2),
    coins(10002, 3, Experience, 4),
    coins(10003, 1, Item(Furnace), 1),
    coins(10004, 40, Equipment(350701), 1),
    coins(10005, 15, Chest(StarEmblem), 1),
    health(10006, 6),
    coins(10007, 8, Equipment(350201), 1),
    coins(10008, 8, Equipment(350202), 1),
    coins(10009, 8, Equipment(350203), 1),
    coins(10010, 8, Equipment(350204), 1),
    coins(10011, 8, Equipment(350205), 1),
    coins(10012, 8, Equipment(350206), 1),
    coins(10013, 8, Equipment(350207), 1),
    coins(10014, 8, Equipment(350208), 1),
];
const ROTATING: [JadeOffer; 26] = [
    health(20001, 10),
    coins(20002, 5, Health, 10),
    coins(20003, 4, Experience, 8),
    coins(20004, 4, ShopRefreshes, 4),
    coins(20005, 20, ShopRefreshes, 20),
    coins(20101, 12, RandomAdvanced, 1),
    coins(20102, 15, Chest(StarEmblem), 1),
    coins(20103, 30, Equipment(350701), 1),
    coins(20104, 15, Item(LuckyToken), 1),
    coins(20105, 9, Item(EmployeeProjector), 3),
    coins(20106, 9, Item(PerfectProjector), 3),
    coins(20107, 6, Equipment(350201), 1),
    coins(20108, 6, Equipment(350202), 1),
    coins(20109, 6, Equipment(350203), 1),
    coins(20110, 6, Equipment(350204), 1),
    coins(20111, 6, Equipment(350205), 1),
    coins(20112, 6, Equipment(350206), 1),
    coins(20113, 6, Equipment(350207), 1),
    coins(20114, 6, Equipment(350208), 1),
    coins(20201, 5, Item(Furnace), 20),
    coins(20202, 4, Chest(Hiring(4)), 1),
    coins(20203, 5, Chest(Hiring(5)), 1),
    coins(20204, 15, Item(PrivilegeCard), 1),
    coins(30001, 30, Equipment(355101002), 2),
    coins(30002, 30, Equipment(35030203), 3),
    coins(30003, 5, Equipment(350204), 3),
];

#[cfg(test)]
mod tests;
