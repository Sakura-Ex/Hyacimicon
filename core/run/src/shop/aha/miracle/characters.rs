use crate::{CharacterId, PurchaseError, RunState, sampling::distinct_indices};

impl RunState {
    /// 四费及以上角色按 ID 等概率抽取，发放时再扣牌库份数。
    pub(super) fn grant_recruits<const N: usize>(
        &mut self,
        eligible: impl Fn(&Self, CharacterId) -> bool,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        // 先选齐所有人，再发奖，防止中途升星或升费改变本次候选。
        let range = self.catalog.tier_range(3).start..self.catalog.tier_range(4).end;
        let candidates = || {
            range
                .clone()
                .map(|i| self.catalog.id_at(i))
                .filter(|&ch| eligible(self, ch))
        };
        let count = candidates().count();
        if count < N {
            return Err(PurchaseError::InsufficientCandidates);
        }
        let selected = distinct_indices::<N>(count, below).map(|i| candidates().nth(i).unwrap());
        for ch in selected {
            self.grant_reward_character(ch);
        }
        Ok(())
    }

    pub(super) fn grant_all_fives(&mut self) -> Result<(), PurchaseError> {
        let aha = self.traits.moon_lord_rules().aha;
        let fives = self.catalog.tier_range(4);
        // 阿哈的定义在四费档，先按当前费用处理，再按定义表顺序发放固定五费角色。
        if self.character_cost(aha) == 5 {
            self.grant_reward_character(aha);
        } else if fives.is_empty() {
            return Err(PurchaseError::InsufficientCandidates);
        }
        for index in fives {
            self.grant_reward_character(self.catalog.id_at(index));
        }
        Ok(())
    }
}
