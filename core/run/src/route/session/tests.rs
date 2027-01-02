use super::*;
use crate::items::{CrystalQuality, CrystalReward};
use Position::*;

#[test]
fn temporary_reduction_selects_the_table_before_battle() {
    for (progress, reduction, expected) in [(181, 0, 301), (181, 1, 300), (1, 80, 0)] {
        let mut run = crate::tests::battle_state();
        assert!(run.set_difficulty_stage(crate::Difficulty::A8.stage(progress).unwrap()));
        run.battle_effects.reduction = reduction;
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let first = game.start_battle(|| 42).unwrap();
        assert_eq!(first.enemy_difficulty, expected);
        assert_eq!(
            first.enemy_stats,
            crate::route::EnemyDifficultyStats::for_plane(1, expected)
        );
        assert_eq!(
            game.restart_battle().unwrap().enemy_stats,
            first.enemy_stats
        );
    }
}

#[test]
fn extended_a8_level_reaches_battle_and_restart() {
    let mut run = crate::tests::battle_state();
    let stage = crate::Difficulty::A8
        .stage(21)
        .expect("valid extended stage");
    assert!(run.set_difficulty_stage(stage));
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let first = game.start_battle(|| 42).unwrap();
    assert_eq!(first.base_enemy_difficulty, 93);
    assert_eq!(first.enemy_difficulty_delta, 0);
    let restart = game.restart_battle().unwrap();
    assert_eq!(restart.base_enemy_difficulty, 93);
    game.set_base_enemy_difficulty(Some(301));
    assert_eq!(game.restart_battle().unwrap().enemy_difficulty, 301);
    game.leave_battle().unwrap();
    game.set_base_enemy_difficulty(Some(300));
    let retry = game.reenter_battle(|| 43).unwrap();
    assert_eq!(
        retry.enemy_stats,
        crate::route::EnemyDifficultyStats::for_plane(1, 300)
    );
    game.finish_battle(retry.id, NodeResult::Win, 1.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.start_battle(|| 44).unwrap().base_enemy_difficulty, 93);
}

#[test]
fn restart_and_reentry_only_settle_the_final_attempt() {
    let mut run = crate::tests::battle_state();
    run.set_coins(29);
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let old = game.start_battle(|| 42).unwrap();
    assert!(game.preparation().is_err());
    assert_eq!(
        game.reposition(Field(0), Bench(0)),
        Err(PositionError::MovementLocked)
    );
    let restart = game.restart_battle().unwrap();
    assert_eq!(old.seed, restart.seed);
    assert_ne!(old.id, restart.id);
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: [CrystalReward::Coins(3)].into(),
    }];
    let stale = |game: &mut MatchSession, id, drops: &mut Vec<CrystalDrop>| {
        assert_eq!(
            game.finish_battle(id, NodeResult::Loss, 0.0, drops, |_| unreachable!()),
            Err(FinishNodeError::StaleAttempt)
        );
        assert_eq!(drops.len(), 1);
    };
    stale(&mut game, old.id, &mut drops);
    game.leave_battle().unwrap();
    stale(&mut game, restart.id, &mut drops);
    assert!(game.preparation().is_err());
    assert_eq!(
        game.reposition(Field(0), Bench(0)),
        Err(PositionError::MovementLocked)
    );
    let current = game.reenter_battle(|| 88).unwrap();
    assert_eq!(current.seed, 88);
    stale(&mut game, restart.id, &mut drops);
    assert_eq!(
        game.finish_battle(current.id, NodeResult::Win, 101.0, &mut drops, |_| 0),
        Err(FinishNodeError::InvalidProgress)
    );
    assert_eq!(game.route().stage(), RouteStage::BattleStarted);
    assert_eq!(game.run().economy.coins(), 29);
    assert_eq!(game.run().crystals.pending().len(), 0);
    let mut final_drops = vec![CrystalDrop {
        quality: CrystalQuality::Gold,
        contents: [CrystalReward::Coins(7)].into(),
    }];
    let (paid, _) = game
        .finish_battle(current.id, NodeResult::Win, 100.0, &mut final_drops, |_| 0)
        .unwrap();
    assert_eq!(paid.gold.interest, 2);
    assert!(final_drops.is_empty());
    stale(&mut game, current.id, &mut drops);
    let (id, quality) = game.run().crystals.pending().next().unwrap();
    assert_eq!(quality, CrystalQuality::Gold);
    let second = game.start_battle(|| 3).unwrap();
    assert!(game.open_crystal(id).is_none());
    game.finish_battle(second.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
    let before = game.run().economy.coins();
    game.open_crystal(id).unwrap();
    assert_eq!(game.run().economy.coins(), before + 7);
    game.complete_investment(|_| 0).unwrap();
    let first = game.start_battle(|| 5).unwrap();
    let retry = game.restart_battle().unwrap();
    stale(&mut game, first.id, &mut drops);
    assert_eq!(game.run().health().current, 100);
    game.finish_battle(retry.id, NodeResult::Loss, 50.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().health().current, 90);
    assert_eq!(game.route().current().id, "1-4");
    game.preparation().unwrap().set_shop_locked(true);
    let battle = game.start_battle(|| 9).unwrap();
    game.finish_battle(
        battle.id,
        NodeResult::Win,
        100.0,
        &mut vec![],
        |_| unreachable!(),
    )
    .unwrap();
    assert_eq!(game.route().stage(), RouteStage::SupplyChoice);
    assert!(game.run().shop.locked());
    assert!(game.preparation().is_err());
    let supply = SupplyOption {
        character: crate::tests::character(0),
        equipment: &[10],
    };
    game.take_supply(&[supply], 0, |_| unreachable!()).unwrap();
    assert_eq!(game.route().current().id, "1-6");
    assert!(!game.run().shop.locked());
    assert_eq!(game.run().items.equipment()[0].definition_id, 10);
    assert!(game.preparation().is_ok());
}

#[test]
fn restarting_every_battle_grants_one_drop_per_battle_across_three_planes() {
    let run = crate::tests::battle_state();
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let supply = [SupplyOption {
        character: crate::tests::character(0),
        equipment: &[10],
    }];
    for node in crate::route::ROUTE {
        assert_eq!(game.route().current(), node);
        match game.route().stage() {
            RouteStage::SupplyChoice => {
                game.take_supply(&supply, 0, |_| 0).unwrap();
                continue;
            }
            RouteStage::InvestmentChoice => {
                game.complete_investment(|_| 0).unwrap();
            }
            stage => assert_eq!(stage, RouteStage::NodeEntered),
        }
        let first = game.start_battle(|| 42).unwrap();
        let retry = game.restart_battle().unwrap();
        let mut drops = vec![CrystalDrop {
            quality: CrystalQuality::Blue,
            contents: [CrystalReward::Coins(1)].into(),
        }];
        assert_eq!(
            game.finish_battle(
                first.id,
                NodeResult::Loss,
                0.0,
                &mut drops,
                |_| unreachable!()
            ),
            Err(FinishNodeError::StaleAttempt)
        );
        game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut drops, |_| 0)
            .unwrap();
    }
    assert_eq!(game.route().stage(), RouteStage::Finished);
    assert_eq!(game.run().health().current, 100);
    assert_eq!(game.run().crystals.pending().len(), 20);
}
