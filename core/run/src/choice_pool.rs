//! 从已核对资格的候选中按整数权重抽取，按输入顺序划分区间。
use std::collections::HashSet;
use std::hash::Hash;

/// 创建或抽取候选池失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoolError {
    /// 输入包含同一候选的多个正权重条目。
    Duplicate,
    /// 权重和超过当前平台的随机上界。
    WeightOverflow,
    /// 正权重候选不足。调用随机源之前检查。
    Insufficient {
        /// 本批需要互不重复的候选数。
        required: usize,
        /// 当前池中可抽取的正权重条目数。
        available: usize,
    },
    /// 随机源没有遵守半开区间约定，候选池保留原状。
    InvalidRoll {
        /// 抽取时提供的开区间上界，有效下标小于此值。
        upper: usize,
        /// 随机源返回的越界下标。
        actual: usize,
    },
}

/// 可复用的无放回候选池。构造时筛除零权重，成功抽取后移除选中项。
///
/// ```
/// use run_core::choice::CandidatePool;
/// let mut pool = CandidatePool::new([(10, 1), (20, 3), (30, 0)])?;
/// assert_eq!(pool.draw(|upper| upper - 1), Ok(20));
/// assert_eq!(pool.draw(|_| panic!("只剩一个候选")), Ok(10));
/// # Ok::<_, run_core::choice::PoolError>(())
/// ```
#[derive(Clone, Debug)]
pub struct CandidatePool<T> {
    available: Vec<(T, usize)>,
    total: usize,
}

impl<T: Copy + Eq + Hash> CandidatePool<T> {
    /// 传入已按玩法限制筛选的候选与权重。等概率抽取时每项传 1。
    /// 不同候选保留输入顺序。重复的正权重 ID 和总权重溢出返回错误。
    pub fn new(items: impl IntoIterator<Item = (T, usize)>) -> Result<Self, PoolError> {
        Self::by_key(items, |&item| item)
    }
}

impl<T> CandidatePool<T> {
    /// 候选带有价格、加成等附加数据时，通过定义 ID 去重。先过滤零权重，再检查 ID。
    ///
    /// ```
    /// use run_core::choice::{CandidatePool, PoolError};
    /// let items = [((10, vec![5]), 1), ((10, vec![8]), 1)];
    /// assert_eq!(CandidatePool::by_key(items, |(id, _)| *id).unwrap_err(), PoolError::Duplicate);
    /// ```
    pub fn by_key<K: Eq + Hash>(
        items: impl IntoIterator<Item = (T, usize)>,
        mut key: impl FnMut(&T) -> K,
    ) -> Result<Self, PoolError> {
        let mut seen = HashSet::new();
        let mut pool = Self::empty();
        for (item, weight) in items {
            if weight != 0 && !seen.insert(key(&item)) {
                return Err(PoolError::Duplicate);
            }
            pool.push_unique(item, weight)?;
        }
        Ok(pool)
    }

    pub(crate) fn empty() -> Self {
        Self {
            available: Vec::new(),
            total: 0,
        }
    }

    // 注册表的下标天然唯一。仅外部传入的候选需要建表查重。
    pub(crate) fn push_unique(&mut self, item: T, weight: usize) -> Result<(), PoolError> {
        if weight > 0 {
            self.total = self
                .total
                .checked_add(weight)
                .ok_or(PoolError::WeightOverflow)?;
            self.available.push((item, weight));
        }
        Ok(())
    }

    /// 抽取多格前先校验各池，防止后续候选不足时提前推进随机源。
    pub fn require(&self, count: usize) -> Result<(), PoolError> {
        if self.available.len() < count {
            return Err(PoolError::Insufficient {
                required: count,
                available: self.available.len(),
            });
        }
        Ok(())
    }

    /// 取出一项。只剩一项时直接取出，多项时调用一次 `below(total_weight)`。
    pub fn draw(&mut self, mut below: impl FnMut(usize) -> usize) -> Result<T, PoolError> {
        self.require(1)?;
        let roll = if self.available.len() == 1 {
            0
        } else {
            below(self.total)
        };
        if roll >= self.total {
            return Err(PoolError::InvalidRoll {
                upper: self.total,
                actual: roll,
            });
        }
        let index =
            crate::sampling::weighted_position(self.available.iter().map(|(_, w)| *w), roll);
        let (item, weight) = self.available.remove(index);
        self.total -= weight;
        Ok(item)
    }
}

#[cfg(test)]
mod tests;
