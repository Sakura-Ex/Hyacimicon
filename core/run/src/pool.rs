use crate::{CharacterCatalog, CharacterId};
use std::sync::Arc;

const COPIES_PER_CHARACTER: [u32; 5] = [30, 25, 18, 10, 9];

#[derive(Clone, Debug)]
pub struct CardPool {
    catalog: Arc<CharacterCatalog>,
    stock: Vec<u32>,
    totals: [usize; 5],
}

impl CardPool {
    pub fn new(catalog: Arc<CharacterCatalog>) -> Self {
        let mut stock = Vec::with_capacity(catalog.tier_range(4).end);
        let totals = std::array::from_fn(|tier| {
            let range = catalog.tier_range(tier);
            let copies = COPIES_PER_CHARACTER[tier];
            stock.resize(range.end, copies);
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

    pub fn remaining(&self, id: CharacterId) -> u32 {
        self.stock[id.index()]
    }

    pub fn return_copies(&mut self, id: CharacterId, copies: u32) {
        let tier = usize::from(self.catalog.get(id).base_cost - 1);
        let entry = &mut self.stock[id.index()];
        debug_assert!(copies <= COPIES_PER_CHARACTER[tier] - *entry);
        *entry += copies;
        self.totals[tier] += copies as usize;
    }

    pub(crate) fn reserve(&mut self, id: CharacterId, copies: u32) {
        let tier = usize::from(self.catalog.get(id).base_cost - 1);
        let entry = &mut self.stock[id.index()];
        *entry = entry
            .checked_sub(copies)
            .expect("enough copies in the pool");
        self.totals[tier] -= copies as usize;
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
            if roll < *copies as usize {
                *copies -= 1;
                self.totals[tier] -= 1;
                return Some(self.catalog.id_at(index));
            }
            roll -= *copies as usize;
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
