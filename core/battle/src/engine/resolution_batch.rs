//! 伤害和拉条共用的批次登记与提交。
//!
//! 同一目标的首次排期或受击统计用 [`BatchEntries`] 直接登记在所属名单里。
//! 每次命中都要执行的工作交给 [`ResolutionBatch`]，按登记顺序保留重复项。
//! 伤害在扣血前复查整段，拉条的后置状态在每次施加前检查接收者。

use super::{DamageFormula, State};

/// 同一键重复登记时，决定保留的值及其在批次中的位置。
pub(super) enum Duplicate {
    /// 保留首次登记的值和位置。
    KeepFirst,
    /// 移除旧值，在当前组末尾重新登记。跟随主人行动的忆灵改用领队排期。
    ReplaceAtEnd,
}

/// 攻击跨段复用原名单，拉条使用本批的行动轴名单。
pub(super) trait BatchEntries<T> {
    /// 返回本次是否首次登记该值。
    fn record_once(&mut self, entry: T) -> bool
    where
        T: Copy + Eq,
    {
        self.record_by(entry, Duplicate::KeepFirst, |value| *value)
    }

    /// 按键登记，返回此次是否追加了条目。其余条目的相对顺序保持不变。
    fn record_by<K: Eq>(&mut self, entry: T, duplicate: Duplicate, key: impl Fn(&T) -> K) -> bool;
}

impl<T> BatchEntries<T> for Vec<T> {
    fn record_by<K: Eq>(&mut self, entry: T, duplicate: Duplicate, key: impl Fn(&T) -> K) -> bool {
        let id = key(&entry);
        match duplicate {
            Duplicate::KeepFirst => {
                if self.iter().any(|item| key(item) == id) {
                    return false;
                }
            }
            Duplicate::ReplaceAtEnd => self.retain(|item| key(item) != id),
        }
        self.push(entry);
        true
    }
}

/// 保存尚未提交的逐击工作。每条记录携带该次命中的上下文。
pub(super) struct ResolutionBatch<T> {
    hits: Vec<T>,
}

impl<T> Default for ResolutionBatch<T> {
    fn default() -> Self {
        Self { hits: Vec::new() }
    }
}

impl<T> ResolutionBatch<T> {
    /// 同一目标的多次命中依次入队，保留各自的选人序号。
    pub(super) fn record(&mut self, hit: T) {
        self.hits.push(hit);
    }

    /// 预览仅读取仍待提交的工作，不能替换或重排登记项。
    pub(super) fn iter(&self) -> impl Iterator<Item = &T> {
        self.hits.iter()
    }

    /// 按登记顺序复查各项和其子项。撤销回调决定是否返回幸存记录。
    /// 请求查看幸存记录时，即使全部取消也返回空切片。
    pub(super) fn recheck(
        &mut self,
        mut current: impl FnMut(&mut T) -> bool,
        mut cancel: impl FnMut(&T) -> bool,
    ) -> Option<&[T]> {
        let mut rebuild = false;
        self.hits.retain_mut(|hit| {
            if current(hit) {
                return true;
            }
            rebuild |= cancel(hit);
            false
        });
        rebuild.then_some(&self.hits)
    }

    /// 一次性交出按命中顺序排列的迭代器。空批跳过回调，失败时保留已经写入的战斗结果。
    /// 逐击切换的选人和伤害上下文在成功或失败后都恢复为提交前的值。
    pub(super) fn commit<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        resolve: impl FnOnce(&mut State<'_, F>, std::vec::IntoIter<T>) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.hits.is_empty() {
            return Ok(());
        }
        let target = state.target_context;
        let damage = state.damage_context;
        let result = resolve(state, self.hits.into_iter());
        state.target_context = target;
        state.damage_context = damage;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_occurrence_keeps_its_value_and_replacement_moves_to_the_end() {
        let mut entries = Vec::new();
        for item in [(2, 10), (1, 20), (2, 30), (3, 40)] {
            entries.record_by(item, Duplicate::KeepFirst, |&(id, _)| id);
        }
        assert_eq!(entries, [(2, 10), (1, 20), (3, 40)]);
        entries.record_by((2, 50), Duplicate::ReplaceAtEnd, |&(id, _)| id);
        assert_eq!(entries, [(1, 20), (3, 40), (2, 50)]);
    }

    #[test]
    fn every_rejection_is_reported_even_when_the_first_requires_rebuilding() {
        let mut batch = ResolutionBatch::default();
        for hit in [(1, 10), (2, 20), (1, 30), (3, 40)] {
            batch.record(hit);
        }
        let mut cancelled = Vec::new();
        let remaining = batch.recheck(
            |&mut (id, _)| id == 1,
            |&(_, index)| {
                cancelled.push(index);
                index == 20
            },
        );
        assert_eq!(cancelled, [20, 40]);
        assert_eq!(remaining, Some(&[(1, 10), (1, 30)][..]));
        // 只有撤销回调请求查看幸存项时才返回切片。
        assert!(batch
            .recheck(|&mut (_, index)| index == 30, |_| false)
            .is_none());
        let mut last = Vec::new();
        let remaining = batch.recheck(
            |_| false,
            |&hit| {
                last.push(hit);
                true
            },
        );
        assert_eq!(last, [(1, 30)]);
        assert_eq!(remaining, Some(&[][..]));
    }
}
