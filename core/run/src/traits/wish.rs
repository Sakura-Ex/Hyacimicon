use crate::{
    RunState,
    items::{CrystalQuality, CrystalReward},
    traits::TraitId,
};

// 4.8 GridFightTraitBonus 10030211 的累计门槛。进度只展示当前等级内的余量。
const THRESHOLDS: [u16; 10] = [18, 48, 80, 120, 160, 210, 270, 420, 660, 900];
const COLORS: [CrystalQuality; 10] = {
    use CrystalQuality::*;
    [
        White, Blue, Blue, Blue, Gold, Gold, Rainbow, Rainbow, Rainbow, Rainbow,
    ]
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct WishProgress {
    pub level: u8,
    pub points: u16,
}

impl WishProgress {
    pub fn required(self) -> Option<u16> {
        let i = usize::from(self.level.checked_sub(1)?);
        Some(THRESHOLDS.get(i)? - if i == 0 { 0 } else { THRESHOLDS[i - 1] })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Wish {
    trait_id: TraitId,
    progress: WishProgress,
    rewards: [Box<[CrystalReward]>; 10],
}

impl super::Traits {
    pub fn wish_progress(&self) -> Option<WishProgress> {
        self.wish.as_ref().map(|wish| wish.progress)
    }
}

impl RunState {
    /// 选择本局愿力规则。按升到二级至满级的顺序提供十份矿内奖励。
    pub fn enable_wish(&mut self, trait_id: TraitId, rewards: [Box<[CrystalReward]>; 10]) -> bool {
        if self.traits.wish.is_some()
            || trait_id.index() >= self.catalog.trait_count()
            || self.catalog.trait_definition(trait_id).thresholds.as_ref() != [3, 5, 7, 9]
        {
            return false;
        }
        self.traits.wish = Some(Box::new(Wish {
            trait_id,
            progress: WishProgress {
                level: 1,
                points: 0,
            },
            rewards,
        }));
        true
    }

    pub(crate) fn settle_wish(&mut self, perfect: bool) {
        // 1505029701。绯英的个人奖励与羁绊分别结算，完胜只翻倍羁绊部分。
        let bonus = if self.traits.wish.is_some()
            && self.traits.moon == Some(crate::traits::MoonRoute::Wish)
        {
            self.board
                .fielded_units()
                .map(|id| self.unit(id))
                .find(|u| self.battle_role(u.character) == Some(150502))
                .map_or(0, |u| [0u16, 1, 2, 4, 6][usize::from(u.stars.min(4))])
        } else {
            0
        };
        let Some(wish) = &mut self.traits.wish else {
            return;
        };
        let points = match self.traits.counts[wish.trait_id.index()].active_threshold {
            3 => 3,
            5 => 10,
            7 => 20,
            9 => 60,
            _ => 0,
        };
        wish.advance(
            if perfect { points * 2 } else { points },
            bonus,
            &mut self.crystals,
        );
    }
}

impl Wish {
    fn advance(&mut self, points: u16, bonus: u16, crystals: &mut crate::items::Crystals) {
        let progress = &mut self.progress;
        let first = usize::from(progress.level) - 1;
        progress.points = progress.points.saturating_add(points).saturating_add(bonus);
        while let Some(required) = progress.required() {
            if progress.points < required {
                break;
            }
            progress.points = progress.points.saturating_sub(required);
            progress.level += 1;
        }
        let end = usize::from(progress.level) - 1;
        if end == THRESHOLDS.len() {
            progress.points = 0;
        }
        for (color, reward) in COLORS[first..end].iter().zip(&mut self.rewards[first..end]) {
            crystals.grant(*color, std::mem::take(reward));
        }
    }
}

#[cfg(test)]
mod tests;
