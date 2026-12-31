//! 根据当前会话的可见条件试抽投资候选。权重来自调用方，仅在正式提交动作后更新会话。
use super::{Decision, DecisionSession, InvestmentId};
use crate::{
    choice::{CandidatePool, PoolError},
    environment::InvestmentQuality,
};

/// 试抽错误。失败保留当前候选与操作编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvestmentDrawError {
    /// 当前阶段不接受对应的候选。
    WrongDecision,
    /// 单格下标越界、刷新额度已用尽，或保留的其他候选已无法领取。
    SlotUnavailable,
    /// 整组刷新额度已用尽。
    GroupUnavailable,
    /// 指定品质的池无法按输入权重抽取。
    Pool {
        quality: InvestmentQuality,
        cause: PoolError,
    },
}

impl DecisionSession {
    /// 为待展示的投资三选一试抽一组。固定品质按路线取得，其他轮次使用 `ordinary`。
    ///
    /// 对每个符合条件的策略调用一次 `weight`，返回零可排除历史候选。先检查所有品质池，
    /// 再按格从左到右无放回抽取。随机源接收正上界，返回小于上界的值。
    /// 把成功结果交给 [super::Action::OfferInvestments] 或 [super::Action::OfferInvestmentSlots]。
    pub fn draw_investments(
        &self,
        ordinary: InvestmentQuality,
        weight: impl FnMut(InvestmentId) -> usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<[InvestmentId; 3], InvestmentDrawError> {
        let Decision::NeedInvestments {
            requirements,
            plane,
            ..
        } = self.decision().1
        else {
            return Err(InvestmentDrawError::WrongDecision);
        };
        let qualities = requirements.map_or_else(
            || [self.session().route().investment_quality(ordinary); 3],
            |r| r.qualities,
        );
        self.draw_investment_set(plane, qualities, weight, below)
    }

    /// 为 [super::Action::RefreshInvestments] 试抽新的一组。整组回放先检查当前剩余额度。
    /// 逐格应用本次刷新品质，排除屏上的三项。回放可以直接提交已揭晓的整组。
    pub fn draw_investment_group(
        &self,
        mut weight: impl FnMut(InvestmentId) -> usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<[InvestmentId; 3], InvestmentDrawError> {
        let Decision::Investments { options, refreshes } = self.decision().1 else {
            return Err(InvestmentDrawError::WrongDecision);
        };
        if refreshes == 0 {
            return Err(InvestmentDrawError::GroupUnavailable);
        }
        self.draw_investment_set(
            self.session().route().plane(),
            options.map(|id| {
                self.session()
                    .run()
                    .investment_refresh_quality(id.quality())
            }),
            |id| if options.contains(&id) { 0 } else { weight(id) },
            below,
        )
    }

    fn draw_investment_set(
        &self,
        plane: u8,
        qualities: [InvestmentQuality; 3],
        mut weight: impl FnMut(InvestmentId) -> usize,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<[InvestmentId; 3], InvestmentDrawError> {
        // 三档品质各用一个池。先核对所有格位，再按显示顺序抽取。
        let mut pools: [_; 3] = std::array::from_fn(|_| CandidatePool::empty());
        for (index, quality) in qualities.into_iter().enumerate() {
            if qualities[..index].contains(&quality) {
                continue;
            }
            let required = qualities.iter().filter(|&&q| q == quality).count();
            let pool = self.investment_pool(plane, quality, &mut weight)?;
            pool.require(required)
                .map_err(|cause| InvestmentDrawError::Pool { quality, cause })?;
            pools[quality as usize] = pool;
        }
        let mut draw = |quality| {
            pools[quality as usize]
                .draw(&mut below)
                .map_err(|cause| InvestmentDrawError::Pool { quality, cause })
        };
        let [a, b, c] = qualities;
        Ok([draw(a)?, draw(b)?, draw(c)?])
    }

    /// 单格试抽按当前格的品质和菇菇兔的首次刷新升档计算，排除本轮已展示的全部策略。
    /// 仅 [super::Action::RefreshInvestmentSlot] 成功后才消耗额度。回放可直接传入已知替换结果。
    pub fn draw_investment_replacement(
        &self,
        index: usize,
        mut weight: impl FnMut(InvestmentId) -> usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<InvestmentId, InvestmentDrawError> {
        let Decision::InvestmentSlots { options, refreshes } = self.decision().1 else {
            return Err(InvestmentDrawError::WrongDecision);
        };
        // 在选择中途开矿可能改变余额等领取条件。提交时会复核整组，试抽也须先核对保留格。
        let run = self.session().run();
        if refreshes.get(index).is_none_or(|&n| n == 0)
            || options
                .iter()
                .enumerate()
                .any(|(i, id)| i != index && id.check_grant(run).is_err())
        {
            return Err(InvestmentDrawError::SlotUnavailable);
        }
        let Some(super::Menu::Slots(_, removed) | super::Menu::Deferred(_, removed)) = &self.menu
        else {
            return Err(InvestmentDrawError::WrongDecision);
        };
        let quality = run.investment_refresh_quality(options[index].quality());
        let mut pool = self.investment_pool(self.session().route().plane(), quality, |id| {
            if options.contains(&id) || removed.contains(&id) {
                0
            } else {
                weight(id)
            }
        })?;
        pool.draw(below)
            .map_err(|cause| InvestmentDrawError::Pool { quality, cause })
    }

    fn investment_pool(
        &self,
        plane: u8,
        quality: InvestmentQuality,
        mut weight: impl FnMut(InvestmentId) -> usize,
    ) -> Result<CandidatePool<InvestmentId>, InvestmentDrawError> {
        let mut pool = CandidatePool::empty();
        for id in self.session().run().investment_candidates(plane, quality) {
            pool.push_unique(id, weight(id))
                .map_err(|cause| InvestmentDrawError::Pool { quality, cause })?;
        }
        Ok(pool)
    }
}
