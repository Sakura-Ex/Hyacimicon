use crate::CharacterId;
use std::collections::BTreeMap;

/// 每个角色只有一条库存记录。五组输入依次为一到五费，同档保留输入顺序。
#[derive(Clone, Debug)]
pub struct CardPool {
    tiers: [Vec<(CharacterId, u32)>; 5],
    locations: BTreeMap<u32, (usize, usize)>,
    totals: [usize; 5],
}

impl CardPool {
    pub fn new(tiers: [Vec<(CharacterId, u32)>; 5]) -> Self {
        let mut locations = BTreeMap::new();
        let mut totals = [0; 5];
        for (tier, entries) in tiers.iter().enumerate() {
            for (index, &(id, copies)) in entries.iter().enumerate() {
                assert!(
                    locations.insert(id.0, (tier, index)).is_none(),
                    "duplicate pool character"
                );
                totals[tier] += copies as usize;
            }
        }
        Self {
            tiers,
            locations,
            totals,
        }
    }

    pub fn remaining(&self, id: CharacterId) -> u32 {
        let (tier, index) = self.locations[&id.0];
        self.tiers[tier][index].1
    }

    pub fn return_copies(&mut self, id: CharacterId, copies: u32) {
        let (tier, index) = self.locations[&id.0];
        self.tiers[tier][index].1 += copies;
        self.totals[tier] += copies as usize;
    }

    pub(crate) fn reserve(&mut self, id: CharacterId, copies: u32) {
        let (tier, index) = self.locations[&id.0];
        let quantity = &mut self.tiers[tier][index].1;
        *quantity = quantity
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
        for (id, copies) in &mut self.tiers[tier] {
            if roll < *copies as usize {
                *copies -= 1;
                self.totals[tier] -= 1;
                return Some(*id);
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
