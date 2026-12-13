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
    trials: TwoStarTrials,
    deals: u64,
    pub(crate) slots: Box<[bool]>,
}

impl TwoStarShelf {
    pub(super) fn new(trials: &TwoStarTrials, size: usize) -> Result<Self, EnvironmentError> {
        let mut previous = None;
        for &trial in trials.0.iter() {
            if trial.deal == 0 || trial.slot >= size || previous.is_some_and(|last| trial <= last) {
                return Err(EnvironmentError::InvalidTwoStarTrial(trial));
            }
            previous = Some(trial);
        }
        Ok(Self {
            trials: trials.clone(),
            deals: 0,
            slots: vec![false; size].into(),
        })
    }

    pub(crate) fn refresh(
        &mut self,
        pool: &mut CardPool,
        offers: &mut [Option<CharacterId>],
        odds: &[u8; 5],
        mut below: impl FnMut(usize) -> usize,
    ) {
        for (offer, &two_star) in offers.iter().zip(&self.slots) {
            if let Some(id) = offer {
                pool.return_copies(*id, if two_star { 3 } else { 1 });
            }
        }
        self.deals = self.deals.checked_add(1).expect("shop deal IDs exhausted");
        let trials = &self.trials.0;
        let start = trials.partition_point(|trial| trial.deal < self.deals);
        let mut current = trials[start..].iter().peekable();
        for (index, offer) in offers.iter_mut().enumerate() {
            *offer = pool.deal(odds, &mut below);
            self.slots[index] = false;
            // 先抽一张，再尝试补足两张。缺货、星级受限或空格均不顺延本次机会。
            if current
                .next_if(|trial| trial.deal == self.deals && trial.slot == index)
                .is_some()
                && let Some(character) = *offer
                && pool.catalog().get(character).max_stars >= 2
                && pool.remaining(character) >= 2
            {
                pool.reserve(character, 2);
                self.slots[index] = true;
            }
        }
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
