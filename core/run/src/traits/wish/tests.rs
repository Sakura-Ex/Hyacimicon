use crate::{
    board::CharacterSpec,
    items::CrystalReward,
    route::*,
    traits::{TraitKind, WishProgress},
    *,
};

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
        crate::tests::place_unit(&mut run, Position::Field(i), character, 1);
    }
    let rewards =
        std::array::from_fn(|i| Box::<[CrystalReward]>::from([CrystalReward::Coins(i as u32 + 3)]));
    assert!(!run.enable_wish(other, Default::default()));
    assert!(run.enable_wish(id, rewards));
    run
}

#[test]
fn full_progress_reward_battle_requires_victory_for_double_wish() {
    let mut game = session::MatchSession::new(wish_run(3), RouteProgress::default()).unwrap();
    for (result, total) in [(NodeResult::Loss, 3), (NodeResult::Win, 9)] {
        let battle = game.start_battle(|| 0).unwrap();
        game.finish_battle(battle.id, result, 100.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.run().traits.wish_progress().unwrap().points, total);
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
    assert_eq!(run.traits.wish_progress().unwrap().points, 0);
    route
        .finish_combat_node(&mut run, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    let earned = WishProgress {
        level: 5,
        points: 0,
    };
    assert_eq!(run.traits.wish_progress(), Some(earned));
    let pending: Vec<_> = run.crystals.pending().collect();
    assert_eq!(
        [pending[0].1, pending[1].1],
        [CrystalQuality::White, CrystalQuality::Blue]
    );
    for i in 1..9 {
        run.swap_positions(Position::Field(i), Position::Bench(i))
            .unwrap();
    }
    run.settle_wish(true);
    assert_eq!(run.traits.wish_progress(), Some(earned));
    for i in 1..5 {
        run.swap_positions(Position::Field(i), Position::Bench(i))
            .unwrap();
    }
    route.start_battle(&run).unwrap();
    route
        .finish_combat_node(&mut run, NodeResult::Win, 99.99, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(run.traits.wish_progress().unwrap().points, 10);
    let coins = run.economy.coins();
    run.open_crystal(pending[0].0).unwrap();
    assert_eq!(run.economy.coins(), coins + 3);
    // 在同一份愿力进度上补演两场奖励战，再回原来的补给节点。
    let mut rewards_route = RouteProgress::default();
    rewards_route.sync_version(&run);
    rewards_route
        .finish_reward_battle(&mut run, 0, 99.99, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(run.traits.wish_progress().unwrap().points, 20);
    rewards_route
        .finish_reward_battle(&mut run, 0, 100.0, &mut vec![], |_| 0)
        .unwrap();
    let after_reward = WishProgress {
        level: 6,
        points: 0,
    };
    assert_eq!(run.traits.wish_progress(), Some(after_reward));
    route.sync_version(&run);
    route.complete_supply(&mut run, |_| 0).unwrap();
    for _ in 0..2 {
        route.start_battle(&run).unwrap();
        route.complete_node(&mut run, |_| 0).unwrap();
    }
    route
        .finish_node(&mut run, NodeOutcome::TeaBreakClaimed, |_| 0)
        .unwrap();
    assert_eq!(run.traits.wish_progress(), Some(after_reward));
    for _ in 0..200 {
        run.settle_wish(true);
    }
    assert_eq!(run.traits.wish_progress().unwrap().required(), None);
    assert_eq!(run.crystals.pending().len(), 9);
}
