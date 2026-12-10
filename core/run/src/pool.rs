/// 由牌库签发的角色定义 ID，适用于采用同一角色排列的局面。
///
/// ```compile_fail
/// use run_core::CharacterId;
/// let id = CharacterId(42);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterId(u32);

impl CharacterId {
    /// 读取角色定义表下标。
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

const COPIES_PER_CHARACTER: [u32; 5] = [30, 25, 18, 10, 9];

#[derive(Clone, Debug)]
struct Stock {
    tier: usize,
    remaining: u32,
}

/// ID 按一至五费连续分配，同一档内按从零开始的序号排列。
#[derive(Clone, Debug)]
pub struct CardPool {
    stock: Vec<Stock>,
    offsets: [usize; 6],
    totals: [usize; 5],
}

impl CardPool {
    pub fn new(kinds_per_cost: [u16; 5]) -> Self {
        let mut stock = Vec::with_capacity(kinds_per_cost.iter().map(|&n| usize::from(n)).sum());
        let mut offsets = [0; 6];
        let mut totals = [0; 5];
        for (tier, kinds) in kinds_per_cost.into_iter().enumerate() {
            let copies = COPIES_PER_CHARACTER[tier];
            stock.resize(
                stock.len() + usize::from(kinds),
                Stock {
                    tier,
                    remaining: copies,
                },
            );
            offsets[tier + 1] = stock.len();
            totals[tier] = usize::from(kinds) * copies as usize;
        }
        Self {
            stock,
            offsets,
            totals,
        }
    }

    /// 将费用（1～5）和档内序号映射到本牌库的角色定义 ID。
    pub fn character_id(&self, cost: u8, ordinal: usize) -> CharacterId {
        let tier = usize::from(cost - 1);
        let start = self.offsets[tier];
        assert!(
            ordinal < self.offsets[tier + 1] - start,
            "character ordinal outside cost tier"
        );
        CharacterId((start + ordinal) as u32)
    }

    pub fn capacity(&self, id: CharacterId) -> u32 {
        COPIES_PER_CHARACTER[self.stock[id.index()].tier]
    }

    pub fn remaining(&self, id: CharacterId) -> u32 {
        self.stock[id.index()].remaining
    }

    pub fn return_copies(&mut self, id: CharacterId, copies: u32) {
        let entry = &mut self.stock[id.index()];
        debug_assert!(copies <= COPIES_PER_CHARACTER[entry.tier] - entry.remaining);
        entry.remaining += copies;
        self.totals[entry.tier] += copies as usize;
    }

    pub(crate) fn reserve(&mut self, id: CharacterId, copies: u32) {
        let entry = &mut self.stock[id.index()];
        entry.remaining = entry
            .remaining
            .checked_sub(copies)
            .expect("enough copies in the pool");
        self.totals[entry.tier] -= copies as usize;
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
        for index in self.offsets[tier]..self.offsets[tier + 1] {
            let copies = &mut self.stock[index].remaining;
            if roll < *copies as usize {
                *copies -= 1;
                self.totals[tier] -= 1;
                return Some(CharacterId(index as u32));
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
        let mut pool = CardPool::new([2, 1, 2, 1, 1]);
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
