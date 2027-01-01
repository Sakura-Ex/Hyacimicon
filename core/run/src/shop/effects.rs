use super::{CardPool, Shop, aha::AHA_SLOT};
use crate::{CharacterId, route::CompletedNode, sampling::distinct_prefix};

/// 三种神迹的剩余触发次数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShopEffects {
    /// 购买五费牌还能获得返金的张数。
    pub cashback_purchases: u32,
    /// 购买五费牌时还能额外获得同名一星牌的次数。
    pub bonus_purchases: u32,
    /// 刷新时还能为上次战斗阵容预留货位的次数。
    pub lineup_refreshes: u32,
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
        if slots == 0 {
            return 0;
        }
        // 两格先一起抽完。预留第一格会改变牌库，不能再按旧下标找第二格。
        let chosen = distinct_prefix::<2>(count, slots, below)
            .map(|i| available().nth(i).expect("抽取下标属于扣库存前的上阵名单"));
        for (i, ch) in chosen.into_iter().take(slots).enumerate() {
            self.reserve_slot(start + i, ch, pool);
        }
        self.effects.lineup_refreshes = self.effects.lineup_refreshes.saturating_sub(1);
        slots
    }

    /// 阿哈已随队战斗且本节点尚未购买神迹，可以在刷新时抽取。
    pub fn miracle_ready(&self) -> bool {
        self.miracle_ready
    }

    /// 返回当前三种神迹的剩余次数快照。
    pub fn effects(&self) -> ShopEffects {
        self.effects
    }

    /// 返回最近一次已结算战斗的角色定义列表。补给与茶歇保留这份名单。
    pub fn last_battle_lineup(&self) -> &[CharacterId] {
        &self.last_lineup
    }

    pub(crate) fn settle(
        &mut self,
        node: CompletedNode,
        ready: bool,
        lineup: impl Iterator<Item = CharacterId>,
    ) {
        if node == CompletedNode::Supply {
            return;
        }
        self.effects.cashback_purchases = 0;
        self.effects.bonus_purchases = 0;
        if node == CompletedNode::TeaBreak {
            return;
        }
        self.miracle_ready = ready;
        self.last_lineup.clear();
        self.last_lineup.extend(lineup);
    }
}
