use crate::{CharacterCatalog, CharacterId};
use std::sync::Arc;

const COPIES_PER_CHARACTER: [u32; 5] = [30, 25, 18, 10, 9];

#[derive(Clone, Copy, Debug)]
struct CharacterStock {
    remaining: i64,
    owned: u32,
}

impl CharacterStock {
    fn drawable(self) -> usize {
        if self.owned >= 9 {
            0
        } else {
            self.remaining.max(0) as usize
        }
    }
}

#[derive(Clone, Debug)]
pub struct CardPool {
    catalog: Arc<CharacterCatalog>,
    stock: Vec<CharacterStock>,
    totals: [usize; 5],
    promoted_aha: Option<CharacterId>,
}

impl CardPool {
    pub fn new(catalog: Arc<CharacterCatalog>) -> Self {
        let mut stock = Vec::with_capacity(catalog.tier_range(4).end);
        let totals = std::array::from_fn(|tier| {
            let range = catalog.tier_range(tier);
            let copies = COPIES_PER_CHARACTER[tier];
            stock.resize(
                range.end,
                CharacterStock {
                    remaining: i64::from(copies),
                    owned: 0,
                },
            );
            range.len() * copies as usize
        });
        Self {
            catalog,
            stock,
            totals,
            promoted_aha: None,
        }
    }

    pub fn catalog(&self) -> &Arc<CharacterCatalog> {
        &self.catalog
    }
    pub fn character_id(&self, cost: u8, ordinal: usize) -> CharacterId {
        self.catalog.character_id(cost, ordinal)
    }

    pub fn capacity(&self, id: CharacterId) -> u32 {
        COPIES_PER_CHARACTER[usize::from(self.catalog.get(id).base_cost - 1)]
    }

    /// 当前允许商店新抽取的张数，持有九张时归零。
    pub fn drawable(&self, id: CharacterId) -> u32 {
        self.stock[id.index()].drawable() as u32
    }

    /// 判断退回旧货架后能否预留两张，保留有符号库存以抵消超领份数。
    pub(super) fn can_offer_pair(&self, id: CharacterId, shop: &super::Shop) -> bool {
        let mut stock = self.stock[id.index()];
        if stock.remaining < 2 {
            for (index, &offer) in shop.offers.iter().enumerate() {
                if offer == Some(id) {
                    stock.remaining += i64::from(shop.offered_unit(index, id).copies());
                }
            }
        }
        stock.drawable() >= 2
    }

    pub(super) fn owns(&self, id: CharacterId) -> bool {
        self.stock[id.index()].owned != 0
    }

    pub fn remaining(&self, id: CharacterId) -> u32 {
        self.stock[id.index()].remaining.max(0) as u32
    }

    /// 升费沿用同一份库存。五费和七费形态共用最高抽取档。
    pub(crate) fn promote_aha(&mut self, id: CharacterId) {
        debug_assert!(self.promoted_aha.is_none() && self.catalog.get(id).base_cost == 4);
        let count = self.stock[id.index()].drawable();
        self.totals[3] -= count;
        self.totals[4] += count;
        self.promoted_aha = Some(id);
    }

    fn update_stock(&mut self, id: CharacterId, update: impl FnOnce(&mut CharacterStock)) {
        let tier = if self.promoted_aha == Some(id) {
            4
        } else {
            usize::from(self.catalog.get(id).base_cost - 1)
        };
        let stock = &mut self.stock[id.index()];
        let previous = stock.drawable();
        update(stock);
        self.totals[tier] = self.totals[tier] - previous + stock.drawable();
    }

    pub fn return_copies(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| s.remaining += i64::from(copies));
        debug_assert!(self.stock[id.index()].remaining <= i64::from(self.capacity(id)));
    }

    pub(crate) fn reserve(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| {
            assert!(
                s.remaining >= i64::from(copies),
                "enough copies in the pool"
            );
            s.remaining -= i64::from(copies);
        });
    }

    pub(crate) fn acquire_reserved(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| s.owned += copies);
    }

    pub(crate) fn return_owned(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| {
            s.owned -= copies;
            s.remaining += i64::from(copies);
        });
    }

    pub(super) fn exchange_owned(&mut self, old: crate::Unit, new: crate::Unit) {
        self.return_owned(old.character, old.copies());
        let copies = new.copies();
        self.update_stock(new.character, |s| {
            s.remaining -= i64::from(copies);
            s.owned += copies;
        });
    }

    pub(crate) fn claim_reward_copies(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| s.remaining -= i64::from(copies));
    }

    /// 先按剩余费用档的权重抽档，再按该档剩余张数抽一张。
    pub fn deal(
        &mut self,
        odds: &[u8; 5],
        mut below: impl FnMut(usize) -> usize,
    ) -> Option<CharacterId> {
        let weights: [u8; 5] = std::array::from_fn(|tier| {
            if self.totals[tier] == 0 {
                0
            } else {
                odds[tier]
            }
        });
        let total: usize = weights.iter().map(|&w| usize::from(w)).sum();
        if total == 0 {
            return None;
        }
        let tier = crate::sampling::weighted_index(&weights, below(total));
        Some(self.draw_tier(tier, below(self.totals[tier])))
    }

    /// 指定费用的可抽份数。升费阿哈在五费档末尾，缩小抽取范围即可排除七费形态。
    pub(super) fn exact_cost_stock(&self, cost: u8, exclude_seven: bool) -> usize {
        let mut count = self.totals[usize::from(cost - 1)];
        if cost == 5
            && exclude_seven
            && let Some(id) = self.promoted_aha
        {
            count -= self.stock[id.index()].drawable();
        }
        count
    }

    pub(super) fn draw_tier(&mut self, tier: usize, mut roll: usize) -> CharacterId {
        let moved = self.promoted_aha.map(CharacterId::index);
        let extra = if tier == 4 { moved } else { None };
        for index in self.catalog.tier_range(tier).chain(extra) {
            if tier == 3 && moved == Some(index) {
                continue;
            }
            let copies = &mut self.stock[index];
            let available = copies.drawable();
            if roll < available {
                copies.remaining -= 1;
                self.totals[tier] -= 1;
                return self.catalog.id_at(index);
            }
            roll -= available;
        }
        unreachable!("draw must be below the tier total")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_cap_blocks_dealing_but_preserves_stock() {
        let mut pool = CardPool::new(crate::tests::fixtures());
        let id = pool.character_id(1, 0);
        pool.reserve(id, 9);
        pool.acquire_reserved(id, 9);
        assert_eq!((pool.remaining(id), pool.drawable(id)), (21, 0));
        pool.return_owned(id, 1);
        assert_eq!((pool.remaining(id), pool.drawable(id)), (22, 22));
    }

    #[test]
    fn counts_define_ids_and_capacity_per_character() {
        let mut pool = CardPool::new(crate::tests::catalog([2, 1, 2, 1, 1], 3));
        for (index, (cost, ordinal, copies)) in [
            (1, 0, 30),
            (1, 1, 30),
            (2, 0, 25),
            (3, 0, 18),
            (3, 1, 18),
            (4, 0, 10),
            (5, 0, 9),
        ]
        .into_iter()
        .enumerate()
        {
            let id = pool.character_id(cost, ordinal);
            assert_eq!(id.index(), index);
            assert_eq!((pool.capacity(id), pool.remaining(id)), (copies, copies));
        }
        let first = pool.character_id(1, 0);
        let second = pool.character_id(1, 1);
        pool.reserve(first, 30);
        assert_eq!(pool.capacity(first), 30);
        assert_eq!(pool.remaining(second), 30);
        assert_eq!(pool.deal(&[100, 0, 0, 0, 0], |_| 0), Some(second));
    }
}
