//! 遭遇使用两格整组刷新。选择成功时直接开战，重开或重进保留已选分支。
use super::{ActionError, Decision, MatchSession};
use crate::{
    choice::{ChoiceState, RefreshRule, RefreshTarget},
    route::NodeKind,
};

/// 本次遭遇可使用的难度范围，按已确认的账号权限和候选池选择。
///
/// [Self::pairs] 列出规则允许的组合。调用方按当前资料赋权，或直接回放已揭晓的一组。
/// 第一、第二位面各组合的实际出现率及刷新范围仍待核实。
///
/// ```
/// use run_core::route::session::EncounterPool;
/// use run_core::choice::CandidatePool;
/// let allowed = EncounterPool::AllFour.pairs(3, Some([1, 4]));
/// let mut pool = CandidatePool::new(allowed.map(|pair| (pair, 1)))?;
/// assert_eq!(pool.draw(|_| panic!("只剩一个组合")), Ok([2, 3]));
/// # Ok::<_, run_core::choice::PoolError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncounterPool {
    /// 未解锁风险对冲。只提供 1 至 3，第三位面必须包含难度 3。
    Standard,
    /// 已解锁风险对冲，可出现 4。实际刷新范围由本次回放提供。
    RiskHedge,
    /// 已确认本轮 1 至 4 全部可用。刷新必须换成原先没有展示的两档。
    AllFour,
}

impl EncounterPool {
    /// 根据本局投资筛选遭遇。二极管固定展示账号可选的两个极值，无法刷新。
    pub fn pairs_for(
        self,
        run: &crate::RunState,
        plane: u8,
        previous: Option<[u8; 2]>,
    ) -> impl Iterator<Item = [u8; 2]> + use<> {
        let fixed = run.effects.node().extreme_encounters;
        let highest = if self == Self::Standard { 3 } else { 4 };
        self.pairs(plane, previous)
            .filter(move |&pair| !fixed || (previous.is_none() && pair == [1, highest]))
    }

    /// 按左、右格升序列出可用组合。位面从 1 开始，首次传 None，刷新传原组合。
    /// 位面或原组合无效时返回空序列。
    pub fn pairs(self, plane: u8, previous: Option<[u8; 2]>) -> impl Iterator<Item = [u8; 2]> {
        let valid = move |[low, high]: [u8; 2]| {
            (1..=3).contains(&plane)
                && low > 0
                && low < high
                && high <= 4
                && (self != Self::Standard || (high <= 3 && (plane != 3 || high == 3)))
        };
        let previous_ok = previous.is_none_or(valid);
        [[1, 2], [1, 3], [1, 4], [2, 3], [2, 4], [3, 4]]
            .into_iter()
            .filter(move |&pair| {
                previous_ok
                    && valid(pair)
                    && previous.is_none_or(|old| {
                        self != Self::AllFour || pair.iter().all(|level| !old.contains(level))
                    })
            })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Round {
    plane: u8,
    pool: EncounterPool,
    menu: ChoiceState<[u8; 2]>,
}

impl Round {
    pub(super) fn open(
        game: &MatchSession,
        options: [u8; 2],
        pool: EncounterPool,
        refreshable: bool,
    ) -> Result<Self, ActionError> {
        let route = game.route();
        if route.current().kind != NodeKind::Encounter {
            return Err(ActionError::UnexpectedAction);
        }
        route
            .check_attempt(game.run())
            .map_err(ActionError::Start)?;
        let plane = route.plane();
        if !pool
            .pairs_for(game.run(), plane, None)
            .any(|p| p == options)
        {
            return Err(ActionError::InvalidEncounter);
        }
        let refreshable = refreshable && !game.run().effects.node().extreme_encounters;
        let menu = ChoiceState::new(options, RefreshRule::group(u32::from(refreshable)))?;
        Ok(Self { plane, pool, menu })
    }

    pub(super) fn refresh(&mut self, options: [u8; 2]) -> Result<(), ActionError> {
        self.menu.preview(RefreshTarget::All)?;
        if !self
            .pool
            .pairs(self.plane, Some(*self.menu.options()))
            .any(|p| p == options)
        {
            return Err(ActionError::InvalidEncounter);
        }
        self.menu.refresh(RefreshTarget::All, options, None)?;
        Ok(())
    }

    pub(super) fn options(&self) -> [u8; 2] {
        *self.menu.options()
    }

    pub(super) fn decision(&self) -> Decision<'_> {
        Decision::Encounters {
            options: self.options(),
            pool: self.pool,
            refresh_available: self.menu.preview(RefreshTarget::All).is_ok(),
        }
    }
}
