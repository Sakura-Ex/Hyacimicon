//! 光环试抽使用调用方提供的解锁项和权重，确认打开或刷新时再修改局面。
use super::{Decision, DecisionSession, Menu, SpotlightError, SpotlightMode, SpotlightOption};
use crate::{choice::CandidatePool, spotlight::lights};

// 4.8 11100101 的唯一参数为 200，暂按强力光环变为两倍权重处理。
// 同一份规则用于首屏、单格刷新、重选和必须能选中一项的兜底。
fn candidates(run: &crate::RunState) -> impl Iterator<Item = (SpotlightOption, usize)> {
    let hacked = run.companion.hacked_spotlights();
    lights().map(move |(mut option, weight)| {
        if hacked && option.difficulty > 0 {
            option.difficulty = 0;
            (option, 2 * weight)
        } else {
            (option, weight)
        }
    })
}

impl DecisionSession {
    /// 当前决策能否打开首领光环或指定的重选。场上须有普通角色，已有菜单或待处理奖励时返回 false。
    pub fn can_offer_spotlights(&self, mode: SpotlightMode) -> bool {
        matches!(
            self.next_decision(),
            Decision::Preparation | Decision::NeedSpotlightReselection(_)
        ) && self.session().can_offer_spotlights(mode)
    }

    // 固定模拟不改变手填回放或自定义权重。必选轮在余额不足以再刷时保留一项可选结果。
    pub(crate) fn draw_s2_spotlights(
        &self,
        mode: SpotlightMode,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<[SpotlightOption; 2], SpotlightError> {
        let run = self.session().run();
        let mut pair = self.draw_spotlights(mode, candidates(run), &mut below)?;
        if !mode.is_voluntary()
            && run.economy.coins()
                < run
                    .spotlight_price()
                    .with_credits(0, run.spotlights.free_refreshes())
            && pair
                .iter()
                .all(|&o| !run.can_pick_spotlight(o, run.economy.coins()))
        {
            let feasible = candidates(run).filter(|(o, _)| {
                o.id != pair[0].id && run.can_pick_spotlight(*o, run.economy.coins())
            });
            let mut pool =
                CandidatePool::by_key(feasible, |item| item.id).map_err(SpotlightError::Pool)?;
            pair[1] = pool.draw(below).map_err(SpotlightError::Pool)?;
        }
        Ok(pair)
    }

    pub(crate) fn draw_s2_spotlight_replacement(
        &self,
        index: usize,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<SpotlightOption, SpotlightError> {
        let run = self.session().run();
        let candidate = self.draw_spotlight_replacement(index, candidates(run), &mut below)?;
        let (
            Decision::Spotlights {
                mode,
                options,
                price,
                ..
            },
            Some(Menu::Spotlights(round)),
        ) = (self.next_decision(), &self.menu)
        else {
            return Err(SpotlightError::Unavailable);
        };
        // 本次刷新已通过余额检查。下一次可能刚好结束免费或折扣阶段。
        let coins = run.economy.coins() - price;
        if !mode.is_voluntary()
            && coins < round.price_after_refresh()
            && !run.can_pick_spotlight(options[1 - index], coins)
            && !run.can_pick_spotlight(candidate, coins)
        {
            if !run.has_spotlight_target() {
                return Err(SpotlightError::InvalidTarget);
            }
            return self.draw_spotlight_replacement(
                index,
                candidates(run).filter(|(o, _)| run.can_pick_spotlight(*o, coins)),
                below,
            );
        }
        Ok(candidate)
    }

    /// 根据本局可用的定义和整数权重试抽两项。按定义 ID 去重，零权重排除。
    /// 试抽重选保留机会，成功提交 [super::Action::OfferSpotlights] 后才消耗。
    pub fn draw_spotlights(
        &self,
        mode: SpotlightMode,
        items: impl IntoIterator<Item = (SpotlightOption, usize)>,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<[SpotlightOption; 2], SpotlightError> {
        if !self.can_offer_spotlights(mode) {
            return Err(SpotlightError::Unavailable);
        }
        let mut pool =
            CandidatePool::by_key(items, |item| item.id).map_err(SpotlightError::Pool)?;
        pool.require(2).map_err(SpotlightError::Pool)?;
        Ok([
            pool.draw(&mut below).map_err(SpotlightError::Pool)?,
            pool.draw(below).map_err(SpotlightError::Pool)?,
        ])
    }

    /// 单格试抽前核对当前菜单、格位、金币和本轮去重记录。
    /// 成功提交 [super::Action::RefreshSpotlight] 时才扣款、计次、替换候选。
    pub fn draw_spotlight_replacement(
        &self,
        index: usize,
        items: impl IntoIterator<Item = (SpotlightOption, usize)>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<SpotlightOption, SpotlightError> {
        let (Decision::Spotlights { .. }, Some(Menu::Spotlights(round))) =
            (self.next_decision(), &self.menu)
        else {
            return Err(SpotlightError::Unavailable);
        };
        round.check_refresh(self.session().run(), index)?;
        let eligible = items
            .into_iter()
            .filter(|(item, _)| round.accepts(index, item.id));
        let mut pool =
            CandidatePool::by_key(eligible, |item| item.id).map_err(SpotlightError::Pool)?;
        pool.draw(below).map_err(SpotlightError::Pool)
    }
}
