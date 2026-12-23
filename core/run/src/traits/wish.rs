use crate::{CrystalQuality, CrystalReward, RunState, TraitId};

// 从当前等级升到下一级所需的愿力。
const COSTS: [u16; 10] = [18, 48, 80, 120, 160, 210, 270, 420, 660, 900];
const COLORS: [CrystalQuality; 10] = {
    use CrystalQuality::*;
    [
        White, Blue, Blue, Blue, Gold, Gold, Rainbow, Rainbow, Rainbow, Rainbow,
    ]
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WishProgress {
    pub level: u8,
    pub points: u16,
}

impl WishProgress {
    pub fn required(self) -> Option<u16> {
        COSTS.get(usize::from(self.level.checked_sub(1)?)).copied()
    }
}

#[derive(Clone)]
pub(super) struct Wish {
    trait_id: TraitId,
    progress: WishProgress,
    rewards: [Box<[CrystalReward]>; 10],
}

// 与已发放但未开启的晶矿一样，诊断不展示预先传入的矿内奖励。
impl std::fmt::Debug for Wish {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wish")
            .field("trait_id", &self.trait_id)
            .field("progress", &self.progress)
            .finish_non_exhaustive()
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

    pub fn wish_progress(&self) -> Option<WishProgress> {
        self.traits.wish.as_ref().map(|wish| wish.progress)
    }

    pub(crate) fn settle_wish(&mut self, perfect: bool) {
        let Some(wish) = &mut self.traits.wish else {
            return;
        };
        let points = match self.traits.counts[wish.trait_id.index()].active_threshold {
            3 => 3,
            5 => 10,
            7 => 20,
            9 => 60,
            _ => return,
        };
        let progress = &mut wish.progress;
        let first = usize::from(progress.level) - 1;
        progress.points += if perfect { points * 2 } else { points };
        while let Some(required) = progress.required() {
            if progress.points < required {
                break;
            }
            progress.points -= required;
            progress.level += 1;
        }
        let end = usize::from(progress.level) - 1;
        if end == COSTS.len() {
            progress.points = 0;
        }
        for (color, reward) in COLORS[first..end].iter().zip(&mut wish.rewards[first..end]) {
            self.crystals.grant(*color, std::mem::take(reward));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{route::*, *};
    fn wish_run(count: usize) -> RunState {
        let mut catalog = CharacterCatalog::new([
            vec![CharacterSpec { max_stars: 3 }; 9],
            vec![],
            vec![],
            vec![],
            vec![],
        ]);
        let other = catalog.define_trait(TraitKind::Faction, [2, 4, 6, 8]);
        let id = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
        let chars: [CharacterId; 9] = std::array::from_fn(|i| catalog.character_id(1, i));
        for ch in chars {
            catalog.set_innate_traits(ch, [id]);
        }
        let mut run = RunState::empty(
            Layout {
                field: 10,
                bench: 9,
                offers: 0,
            },
            catalog.into(),
        );
        run.set_shop_progress(9, 0);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        for (i, character) in chars.into_iter().take(count).enumerate() {
            let unit = run.insert_unit(Unit {
                character,
                stars: 1,
            });
            run.set_position(Position::Field(i), Some(unit)).unwrap();
        }
        let rewards = std::array::from_fn(|i| {
            Box::<[CrystalReward]>::from([CrystalReward::Coins(i as u32 + 3)])
        });
        assert!(!run.enable_wish(other, Default::default()));
        assert!(run.enable_wish(id, rewards));
        run
    }

    #[test]
    fn diagnostics_hide_wish_rewards_until_the_crystal_is_opened() {
        let mut first = wish_run(7);
        let mut second = first.clone();
        second.traits.wish.as_mut().unwrap().rewards[0] = Box::from([CrystalReward::Coins(71)]);
        assert!(format!("{first:?}") == format!("{second:?}"));
        assert!(format!("{first:#?}") == format!("{second:#?}"));

        for (run, reward) in [(&mut first, 3), (&mut second, 71)] {
            run.settle_wish(false);
            let id = run.pending_crystals().next().unwrap().0;
            let before = run.coins();
            run.open_crystal(id).unwrap();
            assert_eq!(run.coins(), before + reward);
        }
    }

    #[test]
    fn full_progress_reward_battle_requires_victory_for_double_wish() {
        let mut game = session::MatchSession::new(wish_run(3), RouteProgress::default()).unwrap();
        for (result, total) in [(NodeResult::Loss, 3), (NodeResult::Win, 9)] {
            let battle = game.start_battle(|| 0).unwrap();
            game.finish_battle(battle.id, result, 100.0, &mut vec![], |_| 0)
                .unwrap();
            assert_eq!(game.run().wish_progress().unwrap().points, total);
        }
    }

    #[test]
    fn wish_tracks_final_progress_and_keeps_remainders_when_inactive() {
        let mut run = wish_run(9);
        let mut route = RouteProgress::default();
        route.complete_node(&mut run, |_| 0).unwrap();
        route.complete_node(&mut run, |_| 0).unwrap();
        route.complete_investment(&mut run, |_| 0).unwrap();
        route.start_battle(&run).unwrap();
        assert!(
            route
                .finish_combat_node(&mut run, NodeResult::Win, 101.0, &mut vec![], |_| 0)
                .is_err()
        );
        assert_eq!(run.wish_progress().unwrap().points, 0);
        route
            .finish_combat_node(&mut run, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        let earned = WishProgress {
            level: 3,
            points: 54,
        };
        assert_eq!(run.wish_progress(), Some(earned));
        let pending: Vec<_> = run.pending_crystals().collect();
        assert_eq!(
            [pending[0].1, pending[1].1],
            [CrystalQuality::White, CrystalQuality::Blue]
        );
        for i in 1..9 {
            run.swap_positions(Position::Field(i), Position::Bench(i))
                .unwrap();
        }
        run.settle_wish(true);
        assert_eq!(run.wish_progress(), Some(earned));
        for i in 1..5 {
            run.swap_positions(Position::Field(i), Position::Bench(i))
                .unwrap();
        }
        route.start_battle(&run).unwrap();
        route
            .finish_combat_node(&mut run, NodeResult::Win, 99.99, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(run.wish_progress().unwrap().points, 64);
        let coins = run.coins();
        run.open_crystal(pending[0].0).unwrap();
        assert_eq!(run.coins(), coins + 3);
        let mut rewards_route = RouteProgress::default();
        rewards_route
            .finish_reward_battle(&mut run, 0, 99.99, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(run.wish_progress().unwrap().points, 74);
        rewards_route
            .finish_reward_battle(&mut run, 0, 100.0, &mut vec![], |_| 0)
            .unwrap();
        let after_reward = WishProgress {
            level: 4,
            points: 14,
        };
        assert_eq!(run.wish_progress(), Some(after_reward));
        route.complete_supply(&mut run, |_| 0).unwrap();
        for _ in 0..2 {
            route.start_battle(&run).unwrap();
            route.complete_node(&mut run, |_| 0).unwrap();
        }
        route
            .finish_node(&mut run, NodeOutcome::TeaBreakClaimed, |_| 0)
            .unwrap();
        assert_eq!(run.wish_progress(), Some(after_reward));
        for _ in 0..200 {
            run.settle_wish(true);
        }
        assert_eq!(run.wish_progress().unwrap().required(), None);
        assert_eq!(run.pending_crystals().len(), 9);
    }
}
