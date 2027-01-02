use super::*;

#[test]
fn blessing_follows_final_drops_on_every_plane_and_pays_only_on_open() {
    use crate::{
        Health,
        items::{CrystalDrop, CrystalQuality},
        route::OpeningBonuses,
    };
    for unlocked in [false, true] {
        for cleared in [false, true] {
            let mut run = crate::tests::state();
            run.set_health(Health {
                current: 100,
                maximum: 100,
            });
            crate::tests::place_unit(
                &mut run,
                crate::Position::Field(0),
                crate::tests::character(0),
                1,
            );
            let mut route = RouteProgress::opening(
                &mut run,
                OpeningBonuses {
                    coin_blessing_unlocked: unlocked,
                    cleared_first_plane_last_run: cleared,
                },
                |_| 0,
            );
            for index in [0, 9, 16] {
                if index > 0 {
                    route.index = index - 1;
                    route.stage = RouteStage::BattleStarted;
                    let mut drops = vec![CrystalDrop {
                        quality: CrystalQuality::Gold,
                        contents: Box::default(),
                    }];
                    route
                        .finish_combat_node(&mut run, NodeResult::Win, 100.0, &mut drops, |_| 0)
                        .unwrap();
                    let (id, quality) = run.crystals.pending().next().unwrap();
                    assert_eq!(quality, CrystalQuality::Gold);
                    run.open_crystal(id).unwrap();
                }
                assert_eq!(route.current(), ROUTE[index]);
                assert_eq!(
                    run.crystals.pending().len(),
                    usize::from(unlocked && cleared)
                );
                if unlocked && cleared {
                    let before = run.economy.coins();
                    let (id, quality) = run.crystals.pending().next().unwrap();
                    assert_eq!(quality, CrystalQuality::White);
                    run.open_crystal(id).unwrap();
                    assert_eq!(run.economy.coins(), before + 2);
                }
                if route.current().is_combat() {
                    route.start_battle(&run).unwrap();
                }
                route.complete_node(&mut run, |_| 0).unwrap();
                assert_eq!(run.crystals.pending().len(), 0);
            }
        }
    }
}

#[test]
fn combat_drops_wait_for_success_and_remain_unopened() {
    use crate::{
        Health,
        items::{CrystalDrop, CrystalQuality, CrystalReward},
    };

    for (index, result, progress) in [
        (2, NodeResult::Win, 100.0),
        (6, NodeResult::Loss, 50.0),
        (8, NodeResult::Loss, 0.0),
    ] {
        let mut run = crate::tests::state();
        run.set_health(Health {
            current: 20,
            maximum: 100,
        });
        crate::tests::place_front(&mut run);
        let mut route = RouteProgress {
            index,
            ..Default::default()
        };
        let prior = run.add_crystal(CrystalQuality::White, []);
        let mut drops = vec![
            CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: [CrystalReward::Coins(12)].into(),
            },
            CrystalDrop {
                quality: CrystalQuality::Blue,
                contents: [CrystalReward::Equipment(7)].into(),
            },
        ];
        let expected = drops.clone();
        assert!(matches!(
            route.finish_combat_node(&mut run, result, progress, &mut drops, |_| 0),
            Err(FinishNodeError::WrongStage(_))
        ));
        route.start_battle(&run).unwrap();
        assert_eq!(
            route.finish_combat_node(&mut run, result, 101.0, &mut drops, |_| 0),
            Err(FinishNodeError::InvalidProgress)
        );
        assert_eq!(drops, expected);
        assert_eq!(run.crystals.pending().len(), 1);
        let (paid, change) = route
            .finish_combat_node(&mut run, result, progress, &mut drops, |_| 0)
            .unwrap();
        assert_eq!(change == RouteChange::Finished, index == 8);
        assert!(drops.is_empty());
        assert_eq!(run.economy.coins(), paid.gold.total());
        assert!(run.items.equipment().is_empty());
        let pending: Vec<_> = run.crystals.pending().collect();
        assert_eq!(pending[0], (prior, CrystalQuality::White));
        assert_eq!(
            pending.iter().map(|entry| entry.1).collect::<Vec<_>>(),
            [
                CrystalQuality::White,
                CrystalQuality::Gold,
                CrystalQuality::Blue
            ]
        );
        run.open_crystal(pending[1].0).unwrap();
        assert_eq!(run.economy.coins(), paid.gold.total() + 12);
    }
}

#[test]
fn reward_crystals_survive_rejected_settlement_and_wait_for_bench_space() {
    use crate::{
        Position, Unit,
        items::{CrystalDrop, CrystalQuality, CrystalReward},
    };
    let mut run = crate::tests::state();
    let mut route = RouteProgress::default();
    let unit = Unit {
        character: crate::tests::character(0),
        stars: 1,
    };
    let bench = [0, 1].map(|slot| {
        let id = run.insert_unit(unit);
        run.set_position(Position::Bench(slot), Some(id)).unwrap();
        id
    });
    let extra = run.insert_unit(unit);
    let pos = run.board.reward_position();
    run.set_position(pos, Some(extra)).unwrap();
    let mut drops = vec![
        CrystalDrop {
            quality: CrystalQuality::Blue,
            contents: [CrystalReward::Coins(9)].into(),
        },
        CrystalDrop {
            quality: CrystalQuality::Gold,
            contents: [CrystalReward::Equipment(3)].into(),
        },
    ];
    let expected = drops.clone();
    assert_eq!(
        route.finish_reward_node(&mut run, 0, &mut drops, |_| 0),
        Err(FinishNodeError::OverflowOccupied)
    );
    assert_eq!(drops, expected);
    assert_eq!(run.crystals.pending().len(), 0);
    assert_eq!(route.current().id, "1-1");
    run.sell_unit(extra);
    let coins = run.economy.coins();
    let (_, next) = route
        .finish_reward_node(&mut run, coins, &mut drops, |_| 0)
        .unwrap();
    assert_eq!(next, RouteChange::Entered(ROUTE[1]));
    assert!(drops.is_empty());
    assert_eq!(run.economy.coins(), coins + 3);
    let minerals: Vec<_> = run.crystals.pending().collect();
    assert_eq!(
        minerals
            .iter()
            .map(|&(_, quality)| quality)
            .collect::<Vec<_>>(),
        [CrystalQuality::Blue, CrystalQuality::Gold]
    );
    assert!(run.open_crystal(minerals[0].0).is_none());
    route
        .finish_reward_node(&mut run, coins + 3, &mut drops, |_| 0)
        .unwrap();
    assert_eq!(run.crystals.pending().len(), 2);
    run.sell_unit(bench[0]);
    let before_open = run.economy.coins();
    run.open_crystal(minerals[0].0).unwrap();
    assert_eq!(run.economy.coins(), before_open + 9);
    assert!(run.open_crystal(minerals[0].0).is_none());
    assert!(run.items.equipment().is_empty());
    run.open_crystal(minerals[1].0).unwrap();
    assert_eq!(run.items.equipment()[0].definition_id, 3);
}

#[test]
fn tea_break_drops_are_granted_once_in_order_before_advancing() {
    use crate::{
        items::{
            CrystalDrop,
            CrystalQuality::{Blue, Gold},
        },
        route::session::MatchSession,
    };
    let mut run = crate::tests::state();
    crate::tests::place_front(&mut run);
    run.set_health(crate::Health {
        current: 80,
        maximum: 100,
    });
    let mut drops = vec![
        CrystalDrop {
            quality: Blue,
            contents: Box::default(),
        },
        CrystalDrop {
            quality: Gold,
            contents: Box::default(),
        },
    ];
    let mut route = RouteProgress::default();
    assert_eq!(
        route.claim_tea_break(&mut run, &mut drops, |_| unreachable!()),
        Err(FinishNodeError::InvalidOutcome)
    );
    assert_eq!(drops.len(), 2);
    route.index = 7;
    let mut game = MatchSession::new(run, route).unwrap();
    let base = game.run().shop.stage().enemy_difficulty();
    game.set_base_enemy_difficulty(Some(base + 55));
    let (paid, _) = game.claim_tea_break(&mut drops, |_| 0).unwrap();
    assert_eq!(paid.shop_xp, 0);
    assert_eq!(game.route().current().id, "1-9");
    assert_eq!(
        game.run()
            .crystals
            .pending()
            .map(|(_, q)| q)
            .collect::<Vec<_>>(),
        [Blue, Gold]
    );
    assert!(drops.is_empty());
    drops.push(CrystalDrop {
        quality: Blue,
        contents: Box::default(),
    });
    assert_eq!(
        game.start_battle(|| 17).unwrap().base_enemy_difficulty,
        base
    );
    assert!(matches!(
        game.claim_tea_break(&mut drops, |_| unreachable!()),
        Err(FinishNodeError::WrongStage(_))
    ));
    let mut later = game.route().clone();
    later.index = ROUTE.iter().position(|node| node.id == "2-6").unwrap();
    later.stage = RouteStage::NodeEntered;
    let mut later = MatchSession::new(game.run().clone(), later).unwrap();
    assert_eq!(
        later.claim_tea_break(&mut drops, |_| unreachable!()),
        Err(FinishNodeError::InvalidOutcome)
    );
    assert_eq!(drops.len(), 1);
    assert_eq!(later.run().crystals.pending().len(), 2);
}

#[test]
fn tea_break_pays_interest_on_current_balance_without_shop_xp() {
    let mut route = RouteProgress {
        index: 7,
        ..RouteProgress::default()
    };
    assert_eq!(route.current().id, "1-8");
    let mut run = crate::tests::state();
    run.set_coins(39);
    run.set_health(crate::Health {
        current: 100,
        maximum: 100,
    });
    let (paid, _) = route
        .finish_node(&mut run, NodeOutcome::TeaBreakClaimed, |_| 0)
        .unwrap();
    assert_eq!(paid.gold.interest, 3);
    assert_eq!(paid.shop_xp, 0);
    assert_eq!(run.economy.coins(), 39 + paid.gold.total());
}
