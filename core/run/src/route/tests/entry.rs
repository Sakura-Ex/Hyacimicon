use super::*;

#[test]
fn only_front_presence_is_required_within_the_shared_population_limit() {
    use crate::{Layout, Position::*, board::PositionError};
    let mut run = RunState::empty(
        Layout {
            field: 13,
            bench: 9,
            offers: 0,
        },
        crate::tests::fixtures(),
    );
    run.set_shop_progress(3, 0);
    assert_eq!((run.board.front().len(), run.board.back().len()), (4, 6));
    for i in 0..4 {
        crate::tests::place_unit(
            &mut run,
            if i < 3 { Field(i + 4) } else { Bench(0) },
            crate::tests::character(i),
            1,
        );
    }
    let mut route = RouteProgress {
        index: 2,
        ..Default::default()
    };
    assert_eq!(route.start_battle(&run), Err(StartBattleError::EmptyFront));
    assert_eq!(
        run.swap_positions(Bench(0), Field(0)),
        Err(PositionError::PopulationFull)
    );
    run.swap_positions(Field(4), Bench(0)).unwrap();
    run.swap_positions(Field(4), Field(0)).unwrap();
    assert_eq!(
        run.swap_positions(Field(0), Field(10)),
        Err(PositionError::LockedFieldSlot)
    );
    run.add_shop_xp(4);
    run.swap_positions(Bench(0), Field(4)).unwrap();
    assert!(run.set_extra_population(1));
    assert_eq!((run.population_limit(), run.board.back().len()), (5, 7));
    run.swap_positions(Field(4), Field(10)).unwrap();
    assert!(run.set_extra_population(0));
    assert_eq!(run.board.back().len(), 6);
    assert_eq!(run.board.field().iter().flatten().count(), 4);
    route.start_battle(&run).unwrap();
}

#[test]
fn combat_requires_empty_overflow_and_allows_a_full_bench() {
    use crate::{
        Position,
        board::BenchOccupant,
        items::{CrystalQuality, CrystalReward, EquipmentBoxKind},
    };
    let character = crate::tests::character(0);
    for excess in [
        CrystalReward::Character(character),
        CrystalReward::Box(EquipmentBoxKind::Basic),
    ] {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        let mut route = RouteProgress::default();
        assert_eq!(
            route.start_battle(&run),
            Err(StartBattleError::NotCombatNode)
        );
        route.complete_node(&mut run, |_| 0).unwrap();
        route.complete_node(&mut run, |_| 0).unwrap();
        route.complete_investment(&mut run, |_| 0).unwrap();
        let box_reward = CrystalReward::Box(EquipmentBoxKind::Basic);
        let crystal = run.add_crystal(
            CrystalQuality::Gold,
            [
                CrystalReward::Character(crate::tests::character(1)),
                box_reward,
                excess,
            ],
        );
        run.open_crystal(crystal).unwrap();
        assert_eq!(
            route.start_battle(&run),
            Err(StartBattleError::OverflowOccupied)
        );
        assert_eq!(route.stage(), RouteStage::NodeEntered);
        assert!(route.complete_node(&mut run, |_| 0).is_err());
        assert!(matches!(
            route.finish_node(
                &mut run,
                NodeOutcome::Combat {
                    result: NodeResult::Win,
                    progress_percent: 100.0,
                },
                |_| 0
            ),
            Err(FinishNodeError::WrongStage(_))
        ));
        match run.board.overflow()[0].unwrap() {
            BenchOccupant::Unit(id) => {
                run.sell_unit(id);
            }
            BenchOccupant::Box(_) => {
                let id = run.board.bench()[0].unwrap().unit().unwrap();
                run.swap_positions(Position::Overflow(0), Position::Bench(0))
                    .unwrap();
                run.sell_unit(id);
            }
        }
        assert!(run.board.bench().iter().all(Option::is_some));
        assert_eq!(route.start_battle(&run), Ok(()));
        assert_eq!(route.stage(), RouteStage::BattleStarted);
    }
}

#[test]
fn locked_partial_shop_keeps_empty_slots_across_supply() {
    use crate::{Health, Layout, Position, route::SupplyOption, shop::CardPool};
    let pool = CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
    let offered = pool.character_id(1, 0);
    let other = pool.character_id(1, 1);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        pool,
    );
    run.set_shop_progress(3, 0);
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    run.set_coins(20);
    crate::tests::place_unit(&mut run, Position::Field(0), other, 1);
    let mut route = RouteProgress {
        index: 3,
        ..Default::default()
    };
    run.refresh_shop(|_| 0);
    run.buy_shop_offer(0).unwrap();
    run.buy_shop_offer(3).unwrap();
    run.set_shop_locked(true);
    let expected = [None, Some(offered), Some(offered), None, Some(offered)];
    assert_eq!(run.shop.offers(), expected);
    route.start_battle(&run).unwrap();
    route
        .finish_combat_node(
            &mut run,
            NodeResult::Win,
            100.0,
            &mut vec![],
            |_| unreachable!(),
        )
        .unwrap();
    assert_eq!(route.current().id, "1-5");
    assert!(run.shop.locked());
    assert_eq!(run.shop.offers(), expected);
    let options = [SupplyOption {
        character: other,
        equipment: &[],
    }];
    route
        .take_supply(&mut run, &options, 0, |_| unreachable!())
        .unwrap();
    assert_eq!(route.current().id, "1-6");
    assert!(!run.shop.locked());
    assert_eq!(run.shop.offers(), expected);
    assert_eq!(run.card_pool().unwrap().remaining(offered), 25);
    assert_eq!(run.card_pool().unwrap().remaining(other), 28);
}

#[test]
fn shop_draws_once_on_entry_after_investment_or_supply() {
    use crate::{Layout, route::SupplyOption, shop::CardPool};
    for locked in [false, true] {
        let pool = CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
        let first = pool.character_id(1, 0);
        let last = pool.character_id(1, 1);
        let mut run = RunState::with_card_pool(
            Layout {
                field: 1,
                bench: 1,
                offers: 1,
            },
            pool,
        );
        run.set_health(crate::Health {
            current: 100,
            maximum: 100,
        });
        crate::tests::place_unit(&mut run, crate::Position::Field(0), first, 1);
        let mut route = RouteProgress::default();
        let mut draws = 0;
        route
            .finish_node(
                &mut run,
                NodeOutcome::RewardClaimed { opening_coins: 0 },
                |_| {
                    draws += 1;
                    0
                },
            )
            .unwrap();
        assert_eq!((route.current().id, draws), ("1-2", 2));
        route
            .finish_node(
                &mut run,
                NodeOutcome::RewardClaimed { opening_coins: 0 },
                |_| panic!("investment pending"),
            )
            .unwrap();
        route
            .complete_investment(&mut run, |_| {
                draws += 1;
                0
            })
            .unwrap();
        assert_eq!((route.current().id, draws), ("1-3", 4));
        let win = NodeOutcome::Combat {
            result: NodeResult::Win,
            progress_percent: 100.0,
        };
        route.start_battle(&run).unwrap();
        route
            .finish_node(&mut run, win, |_| {
                draws += 1;
                0
            })
            .unwrap();
        assert_eq!((route.current().id, draws), ("1-4", 6));
        run.set_shop_locked(locked);
        route.start_battle(&run).unwrap();
        route
            .finish_node(&mut run, win, |_| panic!("supply pending"))
            .unwrap();
        assert_eq!((route.current().id, run.shop.locked()), ("1-5", locked));
        assert_eq!(run.shop.offers(), &[Some(first)]);
        let coins = run.economy.coins();
        let option = SupplyOption {
            character: first,
            equipment: &[],
        };
        route
            .take_supply(&mut run, &[option], 0, |n| {
                draws += 1;
                n - 1
            })
            .unwrap();
        assert_eq!(
            (route.current().id, run.economy.coins(), run.shop.locked()),
            ("1-6", coins, false)
        );
        let (expected_draws, offer, last_stock) = if locked {
            (6, first, 30)
        } else {
            (8, last, 29)
        };
        assert_eq!(draws, expected_draws);
        assert_eq!(run.shop.offers(), &[Some(offer)]);
        assert_eq!(run.card_pool().unwrap().remaining(last), last_stock);
    }
}

#[test]
fn standard_route_settles_in_order() {
    let mut route = RouteProgress::default();
    let mut run = crate::tests::state();
    crate::tests::place_front(&mut run);
    run.set_coins(40);
    run.set_health(crate::Health {
        current: 100,
        maximum: 100,
    });
    for node in ROUTE {
        assert_eq!(route.current(), node);
        let before = (
            run.economy.coins(),
            run.economy.level(),
            run.economy.experience(),
            run.win_streak(),
        );
        if node.kind == NodeKind::Supply {
            assert_eq!(route.stage(), RouteStage::SupplyChoice);
            route.complete_supply(&mut run, |_| 0).unwrap();
            assert_eq!(
                (
                    run.economy.coins(),
                    run.economy.level(),
                    run.economy.experience(),
                    run.win_streak()
                ),
                before
            );
            continue;
        }
        if node.investment_on_entry {
            assert_eq!(route.stage(), RouteStage::InvestmentChoice);
            route.complete_investment(&mut run, |_| 0).unwrap();
        }
        if node.is_combat() {
            route.start_battle(&run).unwrap();
        }
        let original_route = route.clone();
        let outcome = match node.kind {
            NodeKind::Reward if node.id == "1-8" => NodeOutcome::TeaBreakClaimed,
            NodeKind::Reward => {
                assert_eq!(
                    route.finish_node(&mut run, NodeOutcome::TeaBreakClaimed, |_| 0),
                    Err(FinishNodeError::InvalidOutcome)
                );
                NodeOutcome::RewardClaimed {
                    opening_coins: run.economy.coins(),
                }
            }
            _ => NodeOutcome::Combat {
                result: NodeResult::Win,
                progress_percent: 100.0,
            },
        };
        let wrong = if node.kind == NodeKind::Reward {
            NodeOutcome::Combat {
                result: NodeResult::Loss,
                progress_percent: 0.0,
            }
        } else {
            NodeOutcome::RewardClaimed {
                opening_coins: run.economy.coins(),
            }
        };
        assert_eq!(
            route.finish_node(&mut run, wrong, |_| 0),
            Err(FinishNodeError::InvalidOutcome)
        );
        assert_eq!(route, original_route);
        assert_eq!(
            (
                run.economy.coins(),
                run.economy.level(),
                run.economy.experience(),
                run.win_streak()
            ),
            before
        );
        run.set_coins(0);
        let (paid, _) = route.finish_node(&mut run, outcome, |_| 0).unwrap();
        assert_eq!(paid.gold.interest, (before.0 / 10).min(5));
        assert_eq!(
            paid.shop_xp,
            if node.id == "1-8" {
                0
            } else if node.kind == NodeKind::Boss {
                12
            } else {
                2
            }
        );
        assert_eq!(run.economy.coins(), paid.gold.total());
        assert_eq!(
            run.win_streak(),
            before.3 + u32::from(node.kind != NodeKind::Reward)
        );
    }
    assert_eq!(route.stage(), RouteStage::Finished);
    assert_eq!((run.economy.level(), run.economy.experience()), (6, 34));
}
