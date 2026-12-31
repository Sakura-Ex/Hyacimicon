use super::{ActiveEnvironment, Effect, EnvironmentError};
use crate::{CardPool, CharacterId, RunState};
use std::sync::Arc;

/// 121 的一次二星机会。实际发牌从 1 计，货位从 0 计。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TwoStarTrial {
    pub deal: u64,
    pub slot: usize,
}

/// 仅供显式回放。按发牌次序和货位严格递增，未列出的货位按一星处理。
#[derive(Clone)]
pub struct TwoStarTrials(Arc<[TwoStarTrial]>);

impl TwoStarTrials {
    pub fn new(trials: impl IntoIterator<Item = TwoStarTrial>) -> Self {
        Self(trials.into_iter().collect())
    }
}

// 输入、局面和对局的调试输出都不展开预置记录。
impl std::fmt::Debug for TwoStarTrials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TwoStarTrials").finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct TwoStarShelf {
    trials: Option<TwoStarTrials>,
    deals: u64,
}

impl TwoStarShelf {
    pub(super) fn random() -> Self {
        Self {
            trials: None,
            deals: 0,
        }
    }
    pub(super) fn new(trials: &TwoStarTrials, size: usize) -> Result<Self, EnvironmentError> {
        let mut previous = None;
        for &trial in trials.0.iter() {
            if trial.deal == 0 || trial.slot >= size || previous.is_some_and(|last| trial <= last) {
                return Err(EnvironmentError::InvalidTwoStarTrial(trial));
            }
            previous = Some(trial);
        }
        Ok(Self {
            trials: Some(trials.clone()),
            deals: 0,
        })
    }

    pub(crate) fn begin_deal(&mut self) {
        self.deals = self.deals.checked_add(1).expect("shop deal IDs exhausted");
    }
    pub(crate) fn reserve_stars(
        &self,
        index: usize,
        offer: Option<CharacterId>,
        single: Option<CharacterId>,
        pool: &mut CardPool,
        below: &mut impl FnMut(usize) -> usize,
    ) -> u8 {
        if let Some(ch) = offer
            && Some(ch) != single
            && pool.catalog().get(ch).max_stars >= 2
            && pool.remaining(ch) >= 2
            && self
                .trials
                .as_ref()
                .map_or_else(|| below(100) < 8, |t| self.eligible(t, index))
        {
            pool.reserve(ch, 2);
            2
        } else {
            1
        }
    }
    fn eligible(&self, trials: &TwoStarTrials, slot: usize) -> bool {
        trials
            .0
            .binary_search(&TwoStarTrial {
                deal: self.deals,
                slot,
            })
            .is_ok()
    }
}

impl ActiveEnvironment {
    pub(crate) fn two_star_shelf_mut(&mut self) -> Option<&mut TwoStarShelf> {
        match &mut self.effect {
            Effect::TwoStar(shelf) => Some(shelf),
            _ => None,
        }
    }
}

impl RunState {
    pub(crate) fn two_star_shelf(&self) -> Option<&TwoStarShelf> {
        match &self.environment.as_ref()?.effect {
            Effect::TwoStar(shelf) => Some(shelf),
            _ => None,
        }
    }

    /// 121 已实际发牌的次数。锁店跳过的入场和付款失败均不计。
    pub fn two_star_deals(&self) -> Option<u64> {
        Some(self.two_star_shelf()?.deals)
    }
}
