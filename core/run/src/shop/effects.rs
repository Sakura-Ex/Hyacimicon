use super::{CardPool, Shop, aha::AHA_SLOT};
use crate::{CharacterId, CompletedNode, RunState, Unit, UnitId, sampling::distinct_indices};

/// 三种神迹的剩余触发次数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShopEffects {
    pub cashback_purchases: u32,
    pub bonus_purchases: u32,
    pub lineup_refreshes: u32,
}

impl RunState {
    /// 阿哈已随队战斗且本节点尚未购买神迹，可以在刷新时抽取。
    pub fn miracle_ready(&self) -> bool {
        self.shop.miracle_ready
    }

    pub fn shop_effects(&self) -> ShopEffects {
        self.shop.effects
    }

    pub fn last_battle_lineup(&self) -> &[CharacterId] {
        &self.shop.last_lineup
    }

    pub(crate) fn settle_shop_effects(&mut self, node: CompletedNode) {
        if node == CompletedNode::Supply {
            return;
        }
        self.shop.effects.cashback_purchases = 0;
        self.shop.effects.bonus_purchases = 0;
        if node == CompletedNode::TeaBreak {
            return;
        }
        self.shop.miracle_ready = self.moon_lord_progress().is_some_and(|lord| lord.active);
        self.shop.last_lineup.clear();
        for i in 0..self.field().len() {
            if let Some(id) = self.field()[i] {
                let character = self.unit(id).character;
                self.shop.last_lineup.push(character);
            }
        }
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
            if !self.has_unit(survivor) {
                return granted;
            }
        }
        survivor
    }
}

impl Shop {
    // 已经标为卖掉了的格子不会占用保底角色的库存。
    pub(super) fn reserve_slot(
        &mut self,
        slot: usize,
        ch: crate::CharacterId,
        pool: &mut CardPool,
    ) {
        if !self.sold_out.contains(&slot) {
            pool.reserve(ch, 1);
            self.offers[slot] = Some(ch);
        }
    }

    /// 旧牌已归还，其它保底货位已扣库存。保留第五格的阿哈商品判定。
    pub(super) fn reserve_last_lineup(
        &mut self,
        pool: &mut CardPool,
        start: usize,
        below: impl FnMut(usize) -> usize,
    ) -> usize {
        if self.effects.lineup_refreshes == 0 {
            return 0;
        }
        let available = || {
            self.last_lineup
                .iter()
                .copied()
                .filter(|&ch| pool.drawable(ch) > 0)
        };
        let count = available().count();
        let slots = (self.offers.len().min(AHA_SLOT) - start).min(count).min(2);
        match slots {
            0 => return 0,
            1 => {
                let [i] = distinct_indices(count, below);
                let ch = available().nth(i).unwrap();
                self.reserve_slot(start, ch, pool);
            }
            _ => {
                let chosen =
                    distinct_indices::<2>(count, below).map(|i| available().nth(i).unwrap());
                for (i, ch) in chosen.into_iter().enumerate() {
                    self.reserve_slot(start + i, ch, pool);
                }
            }
        }
        self.effects.lineup_refreshes = self.effects.lineup_refreshes.saturating_sub(1);
        slots
    }
}
