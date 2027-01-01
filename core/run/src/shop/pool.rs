use super::DrawGroup;
use crate::{
    CharacterId,
    board::{CharacterCatalog, PoolEntryId, ShopTier},
    generated_run_catalog::economy::COPIES_PER_CHARACTER,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
struct CharacterStock {
    retreating: bool,
    locked: bool,
    remaining: i64,
    owned: u32,
    excluded: bool,
}

impl CharacterStock {
    fn drawable(self) -> usize {
        if self.excluded || self.locked || self.retreating || self.owned >= 9 {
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
    promoted_aha: Option<PoolEntryId>,
    doubled: Option<Arc<[bool]>>,
}

impl CardPool {
    // 以每个费用中可抽的加权份数计算每张卡的概率。先留足商会牌的历史最高档概率，
    // 剩余区间交给普通角色。无普通候选时只在仍可抽的商会牌间按比例选择。
    pub(super) fn deal_chamber(
        &mut self,
        odds: &[u8; 5],
        floor: super::chamber::Floor,
        guarantee: bool,
        draw: crate::effect::Draw<'_>,
    ) -> Option<CharacterId> {
        const SCALE: usize = 10000;
        let tier = |ch: CharacterId| {
            if self.promoted_aha == Some(ch.pool_entry()) {
                ShopTier::FIVE.index()
            } else {
                self.catalog.base_tier(ch).index()
            }
        };
        let rows = || {
            (0..self.catalog.tier_range(4).end).filter_map(|i| {
                let ch = self.catalog.id_at(i);
                let n = self.drawable(ch) as usize;
                if n == 0 {
                    return None;
                }
                let bonus = self.doubled.as_ref().is_some_and(|v| v[i]);
                let member = self.catalog.get(ch).innate_traits.contains(&floor.trait_id);
                Some((ch, tier(ch), n * (1 + usize::from(bonus)), member))
            })
        };
        let mut totals = [0; 5];
        for (_, t, n, _) in rows() {
            totals[t] += n;
        }
        let weight = |t: usize, n: usize, member: bool| {
            let percent = if member { floor.peaks[t] } else { odds[t] };
            n * usize::from(percent) * SCALE / totals[t]
        };
        let mut group = [0; 2];
        for (_, t, n, member) in rows() {
            group[usize::from(member)] += weight(t, n, member);
        }
        let [ordinary, protected] = group;
        if ordinary + protected == 0 || guarantee && protected == 0 {
            return None;
        }
        let member = ordinary == 0 || guarantee || protected > 0 && draw(100 * SCALE) < protected;
        let mut roll = draw(group[usize::from(member)]);
        let chosen = rows().find_map(|(ch, t, n, m)| {
            if m != member {
                return None;
            }
            let w = weight(t, n, m);
            if roll < w {
                return Some(ch);
            }
            roll -= w;
            None
        })?;
        self.reserve(chosen, 1);
        Some(chosen)
    }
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
                    retreating: false,
                    locked: false,
                    remaining: i64::from(copies),
                    owned: 0,
                    excluded: false,
                },
            );
            range.len() * copies as usize
        });
        Self {
            catalog,
            stock,
            totals,
            promoted_aha: None,
            doubled: None,
        }
    }

    pub fn catalog(&self) -> &Arc<CharacterCatalog> {
        &self.catalog
    }
    pub fn character_id(&self, cost: u8, ordinal: usize) -> CharacterId {
        self.catalog.character_id(cost, ordinal)
    }

    pub fn capacity(&self, id: CharacterId) -> u32 {
        COPIES_PER_CHARACTER[self.catalog.base_tier(id).index()]
    }

    /// 当前允许商店新抽取的张数。持有九张或被「着眼当下」移除后归零。
    pub fn drawable(&self, id: CharacterId) -> u32 {
        self.stock[id.pool_entry().index()].drawable() as u32
    }

    // 保留实际库存和已展示货位，后续发牌使用更新后的可抽总数。
    pub(super) fn exclude_from_shop(&mut self, id: CharacterId) {
        self.update_stock(id, |s| s.excluded = true);
    }

    /// 判断退回旧货架后能否预留两张，保留有符号库存以抵消超领份数。
    pub(super) fn can_offer_pair(&self, id: CharacterId, shop: &super::Shop) -> bool {
        let mut stock = self.stock[id.pool_entry().index()];
        if stock.remaining < 2 {
            for (index, &offer) in shop.offers.iter().enumerate() {
                if offer == Some(id) {
                    stock.remaining = stock
                        .remaining
                        .saturating_add(i64::from(shop.offered_unit(index, id).copies()));
                }
            }
        }
        stock.drawable() >= 2
    }

    pub(super) fn owns(&self, id: CharacterId) -> bool {
        self.stock[id.pool_entry().index()].owned != 0
    }

    pub fn remaining(&self, id: CharacterId) -> u32 {
        self.stock[id.pool_entry().index()].remaining.max(0) as u32
    }

    /// 升费沿用同一份库存。五费和七费形态共用最高抽取档。
    pub(crate) fn promote_aha(&mut self, id: CharacterId) {
        debug_assert!(self.promoted_aha.is_none() && self.catalog.base_tier(id) == ShopTier::FOUR);
        let count = self.stock[id.pool_entry().index()].drawable();
        self.totals[ShopTier::FOUR.index()] =
            self.totals[ShopTier::FOUR.index()].saturating_sub(count);
        self.totals[ShopTier::FIVE.index()] =
            self.totals[ShopTier::FIVE.index()].saturating_add(count);
        self.promoted_aha = Some(id.pool_entry());
    }

    // 条件解锁的角色保留库存。解锁不撤销闭关或「着眼当下」的排除。
    pub(crate) fn set_role_locked(&mut self, id: CharacterId, locked: bool) {
        self.update_stock(id, |s| s.locked = locked);
    }

    // 闭关只影响后续发牌。保留库存和已展示的货位，到期仍受持有上限约束。
    pub(crate) fn set_retreating(&mut self, id: CharacterId, active: bool) {
        self.update_stock(id, |stock| stock.retreating = active);
    }

    fn update_stock(&mut self, id: CharacterId, update: impl FnOnce(&mut CharacterStock)) {
        let tier = if self.promoted_aha == Some(id.pool_entry()) {
            ShopTier::FIVE
        } else {
            self.catalog.base_tier(id)
        }
        .index();
        let stock = &mut self.stock[id.pool_entry().index()];
        let previous = stock.drawable();
        update(stock);
        self.totals[tier] = self.totals[tier]
            .saturating_sub(previous)
            .saturating_add(stock.drawable());
    }

    pub fn return_copies(&mut self, id: CharacterId, copies: u32) {
        let capacity = i64::from(self.capacity(id));
        self.update_stock(id, |s| {
            s.remaining = s.remaining.saturating_add(i64::from(copies)).min(capacity)
        });
    }

    pub(crate) fn reserve(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| {
            assert!(
                s.remaining >= i64::from(copies),
                "enough copies in the pool"
            );
            s.remaining = s.remaining.saturating_sub(i64::from(copies));
        });
    }

    pub(crate) fn acquire_reserved(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| s.owned = s.owned.saturating_add(copies));
    }

    pub(crate) fn return_owned(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| {
            s.owned = s.owned.saturating_sub(copies);
            s.remaining = s.remaining.saturating_add(i64::from(copies));
        });
    }

    pub(super) fn exchange_owned(&mut self, old: crate::Unit, new: crate::Unit) {
        self.return_owned(old.character, old.copies());
        let copies = new.copies();
        self.update_stock(new.character, |s| {
            s.remaining = s.remaining.saturating_sub(i64::from(copies));
            s.owned = s.owned.saturating_add(copies);
        });
    }

    pub(crate) fn claim_reward_copies(&mut self, id: CharacterId, copies: u32) {
        self.update_stock(id, |s| {
            s.remaining = s.remaining.saturating_sub(i64::from(copies))
        });
    }

    /// 只在建局时把角色定义映射为本地牌库下标。各分支共享这份映射。
    pub(crate) fn double_shop_weights(&mut self, roles: &[u32]) {
        self.doubled = Some(
            (0..self.stock.len())
                .map(|i| {
                    self.catalog
                        .s2_role(self.catalog.id_at(i))
                        .is_some_and(|role| roles.contains(&role))
                })
                .collect(),
        );
    }

    /// 先按有库存的费用档概率抽档，再按该档可抽张数和角色权重抽一张。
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
        Some(self.draw_group(DrawGroup::Tier(ShopTier::from_index(tier)), below))
    }

    /// 目标货架的真实可抽数量。概念股加权只影响抽取，不增加可抽张数。
    pub(super) fn available(&self, group: DrawGroup) -> usize {
        let count = self.totals[group.tier().index()];
        let promoted = || {
            self.promoted_aha
                .map_or(0, |entry| self.stock[entry.index()].drawable())
        };
        match group {
            DrawGroup::Tier(_) => count,
            DrawGroup::OriginalFive => count - promoted(),
            DrawGroup::OnlySeven => promoted(),
            DrawGroup::Empty => 0,
        }
    }

    pub(super) fn draw_group(
        &mut self,
        group: DrawGroup,
        mut below: impl FnMut(usize) -> usize,
    ) -> CharacterId {
        let moved = self.promoted_aha.map(PoolEntryId::index);
        let base = match group {
            DrawGroup::OnlySeven | DrawGroup::Empty => 0..0,
            _ => self.catalog.tier_range(group.tier().index()),
        };
        let extra = match group {
            DrawGroup::Tier(ShopTier::FIVE) | DrawGroup::OnlySeven => moved,
            _ => None,
        };
        let indices = base.filter(|&i| Some(i) != moved).chain(extra);
        let weight = |i: usize| {
            let doubled = self.doubled.as_ref().is_some_and(|flags| flags[i]);
            self.stock[i].drawable() * (1 + usize::from(doubled))
        };
        let total = if self.doubled.is_some() {
            indices.clone().map(weight).sum()
        } else {
            self.available(group)
        };
        let mut roll = below(total);
        for index in indices {
            let available = weight(index);
            if roll < available {
                let id = self.catalog.id_at(index);
                self.reserve(id, 1);
                return id;
            }
            roll -= available;
        }
        unreachable!("draw must be below the tier weight")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubled_shop_weights_follow_drawable_copies_and_never_inflate_stock() {
        let mut catalog = crate::tests::catalog([2, 0, 0, 0, 0], 3);
        Arc::get_mut(&mut catalog)
            .unwrap()
            .bind_s2_roles(&[100402, 111202])
            .unwrap();
        let mut pool = CardPool::new(catalog);
        pool.double_shop_weights(&[100402]);
        let first = pool.character_id(1, 0);
        let second = pool.character_id(1, 1);
        pool.reserve(first, 29);
        let group = DrawGroup::Tier(ShopTier::new(1).unwrap());
        assert_eq!(pool.available(group), 31);
        let mut fork = pool.clone();
        assert_eq!(
            pool.draw_group(group, |n| {
                assert_eq!(n, 32);
                1
            }),
            first
        );
        assert_eq!(pool.remaining(first), 0);
        assert_eq!(
            pool.draw_group(group, |n| {
                assert_eq!(n, 30);
                0
            }),
            second
        );
        fork.acquire_reserved(first, 9);
        assert_eq!(fork.remaining(first), 1);
        assert_eq!(
            fork.draw_group(group, |n| {
                assert_eq!(n, 30);
                0
            }),
            second
        );
        fork.return_owned(first, 1);
        assert_eq!(
            fork.draw_group(group, |n| {
                assert_eq!(n, 33);
                3
            }),
            first
        );
    }

    #[test]
    fn owned_cap_blocks_dealing_but_preserves_stock() {
        let mut pool = CardPool::new(crate::tests::fixtures());
        let id = pool.character_id(1, 0);
        pool.reserve(id, 9);
        pool.acquire_reserved(id, 9);
        assert_eq!((pool.remaining(id), pool.drawable(id)), (21, 0));
        pool.return_owned(id, 1);
        assert_eq!((pool.remaining(id), pool.drawable(id)), (22, 22));
        pool.set_retreating(id, true);
        pool.exclude_from_shop(id);
        pool.set_retreating(id, false);
        assert_eq!((pool.remaining(id), pool.drawable(id)), (22, 0));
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
