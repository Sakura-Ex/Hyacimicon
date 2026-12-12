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

    pub fn remaining(&self, id: CharacterId) -> u32 {
        self.stock[id.index()].remaining.max(0) as u32
    }

    fn update_stock(&mut self, id: CharacterId, update: impl FnOnce(&mut CharacterStock)) {
        let tier = usize::from(self.catalog.get(id).base_cost - 1);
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

    pub(crate) fn claim_reward_copy(&mut self, id: CharacterId) {
        self.update_stock(id, |s| s.remaining -= 1);
    }

    /// 先按剩余费用档的权重抽档，再按该档剩余张数抽一张。
    pub fn deal(
        &mut self,
        odds: &[u8; 5],
        mut below: impl FnMut(usize) -> usize,
    ) -> Option<CharacterId> {
        let weights = std::array::from_fn(|tier| {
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
        let tier = weighted_index(&weights, below(total));
        let mut roll = below(self.totals[tier]);
        for index in self.catalog.tier_range(tier) {
            let copies = &mut self.stock[index];
            let available = copies.drawable();
            if roll < available {
                copies.remaining -= 1;
                self.totals[tier] -= 1;
                return Some(self.catalog.id_at(index));
            }
            roll -= available;
        }
        unreachable!("draw must be below the tier total")
    }
}

pub(crate) fn weighted_index(weights: &[u8; 5], mut roll: usize) -> usize {
    for (i, &weight) in weights.iter().enumerate() {
        if roll < usize::from(weight) {
            return i;
        }
        roll -= usize::from(weight);
    }
    unreachable!("draw must be below the weight total")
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
