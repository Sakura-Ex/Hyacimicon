use super::*;
use crate::route::session::{LineupAction, Offer, Reroll, ShopAction};
use crate::{
    Unit,
    effect::EffectSource,
    route::{NodeKind, session::MemberBonuses},
    spotlight::SpotlightRules,
};
fn option(id: u32, speed: u16, difficulty: u8) -> SpotlightOption {
    SpotlightOption {
        id,
        difficulty,
        bonuses: MemberBonuses {
            speed,
            ..Default::default()
        },
    }
}

fn before_boss(extended_discount: bool, great_victory: bool) -> (DecisionSession, UnitId, UnitId) {
    let mut run = state();
    place_front(&mut run);
    let original = run.board.field()[0].unwrap();
    let other = run.insert_unit(Unit {
        character: run.catalog().character_id(1, 0),
        stars: 1,
    });
    run.set_position(Position::Bench(0), Some(other)).unwrap();
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    run.set_coins(10);
    assert!(run.enable_spotlights(SpotlightRules {
        extended_discount,
        reselection: true,
        great_victory,
    }));
    let route = RouteProgress {
        index: 8,
        ..Default::default()
    };
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    let id = game.decision().0;
    assert_eq!(
        game.step(id, Action::Start { seed: 11 }, |_| panic!())
            .unwrap_err(),
        ActionError::Start(StartBattleError::MissingSpotlight)
    );
    (game, original, other)
}

fn boss() -> (DecisionSession, UnitId, UnitId) {
    let (mut game, original, other) = before_boss(false, true);
    submit(
        &mut game,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options: [option(1, 5, 2), option(2, 7, 4)],
        }),
    );
    (game, original, other)
}

fn rejected(game: &mut DecisionSession, action: Action<'_>, error: ActionError) {
    let id = game.decision().0;
    assert_eq!(game.step(id, action, |_| panic!()).unwrap_err(), error);
    assert_eq!(game.decision().0, id);
}

#[test]
fn spotlight_follows_all_copies_even_after_selling_and_buying_back() {
    let pool = crate::shop::CardPool::new(crate::tests::fixtures());
    let character = pool.character_id(1, 0);
    let mut run = crate::RunState::with_card_pool(
        crate::Layout {
            offers: 2,
            field: 2,
            bench: 2,
        },
        pool,
    );
    run.set_coins(10);
    let purchase = |run: &mut crate::RunState| {
        run.set_offer(0, Some(character));
        run.buy_shop_offer(0).unwrap()
    };
    let first = purchase(&mut run);
    let swap = |run: &mut crate::RunState| {
        run.swap_positions(Position::Bench(0), Position::Field(0))
            .unwrap()
    };
    swap(&mut run);
    let second = purchase(&mut run);
    assert_ne!(first, second);
    assert!(run.enable_spotlights(SpotlightRules {
        extended_discount: false,
        reselection: false,
        great_victory: false
    }));
    let route = RouteProgress {
        index: 8,
        ..Default::default()
    };
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    submit(
        &mut game,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options: [option(1, 5, 2), option(2, 7, 4)],
        }),
    );
    submit(
        &mut game,
        Action::ChooseSpotlight {
            index: 0,
            unit: first,
        },
    );
    let run = &mut game.session.run;
    assert_eq!(run.member_investment_bonuses(first).unwrap().speed, 5);
    swap(run);
    assert_eq!(run.member_investment_bonuses(second).unwrap().speed, 5);
    assert!(run.sell_unit(first) > 0);
    assert!(run.sell_unit(second) > 0);
    let rebought = purchase(run);
    swap(run);
    assert_eq!(run.member_investment_bonuses(rebought).unwrap().speed, 5);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), 2);
}

#[test]
fn great_victory_tracks_the_last_twelve_in_display_order() {
    let (mut game, _, _) = boss();
    game.session.run.set_coins(50);
    for id in 3..=12 {
        submit(
            &mut game,
            Action::Reroll(Reroll::Spotlight {
                index: id as usize % 2,
                replacement: option(id, 1, 1),
            }),
        );
    }
    let duplicate = |id| {
        Action::Reroll(Reroll::Spotlight {
            index: 0,
            replacement: option(id, 1, 1),
        })
    };
    rejected(
        &mut game,
        duplicate(1),
        ActionError::Spotlight(SpotlightError::Duplicate(1)),
    );
    submit(&mut game, duplicate(13));
    rejected(
        &mut game,
        duplicate(2),
        ActionError::Spotlight(SpotlightError::Duplicate(2)),
    );
    let replacement = game
        .draw_spotlight_replacement(
            0,
            [(option(1, 1, 1), 1), (option(2, 1, 1), 1)],
            |_| panic!(),
        )
        .unwrap();
    assert_eq!(replacement.id, 1);
    submit(&mut game, duplicate(1));
    submit(&mut game, duplicate(2));
}

#[test]
fn preview_checks_menu_history_and_payment_before_drawing() {
    use crate::choice::{ChoiceError, PoolError};
    use SpotlightError::*;
    let (mut game, _, _) = before_boss(true, true);
    let mode = SpotlightMode::Boss;
    let a = option(1, 10, 1);
    let b = option(2, 20, 2);
    let c = option(3, 30, 3);
    let id = game.decision().0;
    assert!(game.can_offer_spotlights(mode));
    assert_eq!(
        game.draw_spotlights(mode, [(a, 1), (b, 0)], |_| panic!()),
        Err(Pool(PoolError::Insufficient {
            required: 2,
            available: 1
        }))
    );
    assert_eq!(
        game.draw_spotlights(mode, [(a, 1), (option(1, 80, 2), 2)], |_| panic!()),
        Err(Pool(PoolError::Duplicate))
    );
    let options = game
        .draw_spotlights(mode, [(a, 1), (b, 2)], |max| max - 1)
        .unwrap();
    assert_eq!(options, [b, a]);
    assert_eq!(game.decision().0, id);
    submit(
        &mut game,
        Action::Offer(Offer::Spotlights { mode, options }),
    );
    assert!(!game.can_offer_spotlights(mode));
    assert_eq!(
        game.draw_spotlights(mode, [], |_| panic!()),
        Err(Unavailable)
    );
    submit(&mut game, Action::ReturnToPreparation);
    assert!(!game.can_offer_spotlights(mode));
    assert_eq!(
        game.draw_spotlight_replacement(0, [], |_| panic!()),
        Err(Unavailable)
    );
    submit(&mut game, Action::ReturnToSelection);
    assert_eq!(
        game.draw_spotlight_replacement(2, [], |_| panic!()),
        Err(InvalidChoice)
    );

    let trial = [(a, 1), (b, 2), (c, 1)];
    let replacement = game
        .draw_spotlight_replacement(0, trial, |_| panic!())
        .unwrap();
    assert_eq!(replacement, c);
    assert_eq!(game.session().run().economy.coins(), 10);
    submit(
        &mut game,
        Action::Reroll(Reroll::Spotlight {
            index: 0,
            replacement,
        }),
    );
    // 首屏两项仍在最近 12 项内。
    assert_eq!(
        game.draw_spotlight_replacement(1, trial, |_| panic!()),
        Err(Pool(PoolError::Insufficient {
            required: 1,
            available: 0
        }))
    );
    submit(
        &mut game,
        Action::Reroll(Reroll::Spotlight {
            index: 1,
            replacement: option(4, 40, 4),
        }),
    );
    let replacement = game
        .draw_spotlight_replacement(1, [(b, 1), (c, 1), (option(11, 1, 1), 1)], |_| panic!())
        .unwrap();
    assert_eq!(replacement.id, 11);
    submit(
        &mut game,
        Action::Reroll(Reroll::Spotlight {
            index: 1,
            replacement,
        }),
    );
    for n in 4..=9 {
        let price = if n <= 8 { 1 } else { 2 };
        assert!(
            matches!(game.decision().1,Decision::Spotlights {price: shown, ..} if shown==price)
        );
        submit(
            &mut game,
            Action::Reroll(Reroll::Spotlight {
                index: 0,
                replacement: option(n + 1, 2, 1),
            }),
        );
    }
    assert_eq!(game.session().run().economy.coins(), 0);
    let id = game.decision().0;
    let err = Refresh(ChoiceError::InsufficientCoins {
        price: 2,
        balance: 0,
    });
    assert_eq!(
        game.draw_spotlight_replacement(0, trial, |_| panic!()),
        Err(err)
    );
    rejected(
        &mut game,
        Action::Reroll(Reroll::Spotlight {
            index: 0,
            replacement: a,
        }),
        ActionError::Spotlight(err),
    );
    assert_eq!(game.decision().0, id);
}

#[test]
fn spotlight_preserves_paid_progress_and_targets_through_preparation() {
    let (mut game, first, other) = boss();
    let crystal = game.session.run.add_crystal(
        CrystalQuality::White,
        [crate::items::CrystalReward::Coins(1)],
    );
    let swap = || Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0)));
    rejected(&mut game, swap(), ActionError::UnexpectedAction);
    for i in 0..6 {
        submit(
            &mut game,
            Action::Reroll(Reroll::Spotlight {
                index: i % 2,
                replacement: option(3 + i as u32, 10 + i as u16, 3),
            }),
        );
    }
    assert_eq!(game.session().run().economy.coins(), 4);
    rejected(
        &mut game,
        Action::Reroll(Reroll::Spotlight {
            index: 0,
            replacement: option(1, 5, 2),
        }),
        ActionError::Spotlight(SpotlightError::Duplicate(1)),
    );
    let old = game.decision().0;
    submit(&mut game, Action::ReturnToPreparation);
    assert_eq!(
        game.decision().1,
        Decision::ChoicePreparation {
            can_move: true,
            can_open_crystal: false
        }
    );
    rejected(
        &mut game,
        Action::OpenCrystal(crystal),
        ActionError::UnexpectedAction,
    );
    assert_eq!(game.session().run().crystals.pending().count(), 1);
    rejected(
        &mut game,
        Action::Shop(ShopAction::Refresh),
        ActionError::UnexpectedAction,
    );
    rejected(
        &mut game,
        Action::ChooseSpotlight {
            index: 0,
            unit: first,
        },
        ActionError::UnexpectedAction,
    );
    submit(&mut game, swap());
    submit(&mut game, Action::ReturnToSelection);
    assert_eq!(
        game.decision().1,
        Decision::Spotlights {
            mode: SpotlightMode::Boss,
            options: [option(7, 14, 3), option(8, 15, 3)],
            used: 6,
            price: 2
        }
    );
    assert_eq!(
        game.step(
            old,
            Action::ChooseSpotlight {
                index: 0,
                unit: other
            },
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::StaleDecision
    );
    rejected(
        &mut game,
        Action::ChooseSpotlight {
            index: 0,
            unit: first,
        },
        ActionError::Spotlight(SpotlightError::InvalidTarget),
    );
    submit(
        &mut game,
        Action::Reroll(Reroll::Spotlight {
            index: 1,
            replacement: option(9, 30, 3),
        }),
    );
    assert_eq!(game.session().run().economy.coins(), 2);
    submit(
        &mut game,
        Action::ChooseSpotlight {
            index: 1,
            unit: other,
        },
    );
    let run = game.session().run();
    assert_eq!(run.spotlights.history().len(), 1);
    assert_eq!(run.member_investment_bonuses(other).unwrap().speed, 30);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), 3);
    submit(&mut game, swap());
    assert_eq!(
        game.session()
            .run()
            .member_investment_bonuses(first)
            .unwrap()
            .speed,
        0
    );
    submit(&mut game, swap());
    assert_eq!(
        game.session()
            .run()
            .member_investment_bonuses(other)
            .unwrap()
            .speed,
        30
    );
}

#[test]
fn reselect_consumes_on_open_and_cancel_preserves_previous_binding() {
    let (mut game, first, _) = boss();
    submit(
        &mut game,
        Action::ChooseSpotlight {
            index: 0,
            unit: first,
        },
    );
    let handle = game.session().run().spotlights.history()[0].handle;
    let mode = SpotlightMode::Reselect(handle);
    let offer = || {
        Action::Offer(Offer::Spotlights {
            mode,
            options: [option(3, 11, 3), option(4, 15, 5)],
        })
    };
    rejected(
        &mut game,
        offer(),
        ActionError::Spotlight(SpotlightError::Unavailable),
    );
    let ActionResult::Battle(start) = submit(&mut game, Action::Start { seed: 14 }) else {
        panic!()
    };
    assert_eq!(start.enemy_difficulty_delta, 2);
    submit(&mut game, win(start.id, &mut vec![]));
    assert_eq!(game.session().route().current().id, "2-1");
    rejected(
        &mut game,
        Action::Offer(Offer::Spotlights {
            mode,
            options: [option(3, 11, 3); 2],
        }),
        ActionError::Spotlight(SpotlightError::Duplicate(3)),
    );
    assert!(game.can_offer_spotlights(mode));
    let preview = game
        .draw_spotlights(mode, [(option(3, 11, 3), 1), (option(4, 15, 5), 1)], |_| 0)
        .unwrap();
    assert_eq!(preview, [option(3, 11, 3), option(4, 15, 5)]);
    assert!(game.can_offer_spotlights(mode));
    submit(&mut game, offer());
    assert!(!game.session().can_offer_spotlights(mode));
    let mut fork = game.clone();
    submit(&mut fork, Action::CancelSpotlightReselection);
    rejected(
        &mut fork,
        offer(),
        ActionError::Spotlight(SpotlightError::Unavailable),
    );
    let original = fork.session().run();
    assert_eq!(original.spotlights.history().len(), 1);
    assert!(original.effects.active(handle));
    assert_eq!(original.member_investment_bonuses(first).unwrap().speed, 5);
    submit(
        &mut game,
        Action::ChooseSpotlight {
            index: 1,
            unit: first,
        },
    );
    let run = game.session().run();
    assert_eq!(run.spotlights.history().len(), 2);
    assert!(!run.effects.active(handle));
    let mut simulation = run.clone();
    assert!(!simulation.set_effect_active(handle, true));
    assert_eq!(
        simulation.member_investment_bonuses(first).unwrap().speed,
        15
    );
    assert_eq!(run.member_investment_bonuses(first).unwrap().speed, 15);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Battle), 5);
    assert_eq!(
        run.spotlights
            .owned()
            .map(|r| r.selected.id)
            .collect::<Vec<_>>(),
        [4]
    );
    assert_eq!(original.enemy_difficulty_delta(NodeKind::Battle), 2);
    assert_eq!(
        run.effects
            .records()
            .filter(|r| r.active)
            .map(|r| r.source)
            .collect::<Vec<_>>(),
        [EffectSource::Spotlight(4)]
    );
}

#[test]
fn second_boss_replaces_only_the_same_target_and_keeps_history() {
    let (mut game, first, other) = boss();
    submit(
        &mut game,
        Action::ChooseSpotlight {
            index: 1,
            unit: first,
        },
    );
    let ActionResult::Battle(start) = submit(&mut game, Action::Start { seed: 1 }) else {
        panic!()
    };
    submit(&mut game, win(start.id, &mut vec![]));
    // 在同一存档中定位第二位面首领，沿用原场上成员和历史。
    game.session.route.index = 15;
    let options = [option(3, 20, 6), option(4, 25, 10)];
    submit(
        &mut game,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options,
        }),
    );
    let mut fork = game.clone();
    // 同一成员的其他来源必须保留，替换只撤销旧光环。
    use crate::effect::{Effect, MemberRule, MemberTarget, Modifier};
    let gear = game.session.run.bind_effects(
        EffectSource::Equipment(1),
        &[Effect::Modify(Modifier::Member(MemberRule::Targeted {
            target: MemberTarget::Unit(first),
            bonuses: MemberBonuses {
                speed: 3,
                ..Default::default()
            },
        }))],
    );
    submit(
        &mut game,
        Action::ChooseSpotlight {
            index: 0,
            unit: first,
        },
    );
    assert_eq!(
        game.session()
            .run()
            .member_investment_bonuses(first)
            .unwrap()
            .speed,
        23
    );
    assert!(game.session().run().effects.active(gear));
    assert_eq!(game.session().run().spotlights.owned().count(), 2);
    assert_eq!(
        game.session().run().enemy_difficulty_delta(NodeKind::Boss),
        10
    );
    let mut moved = game.clone();
    let old = moved.session.run.spotlights.history()[0].handle;
    let latest = moved.session.run.spotlights.history()[1].handle;
    assert!(!moved.session.run.set_effect_active(old, true));
    submit(
        &mut moved,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Reselect(latest),
            options: [option(5, 31, 1), option(6, 32, 2)],
        }),
    );
    rejected(
        &mut moved,
        Action::ChooseSpotlight {
            index: 0,
            unit: other,
        },
        ActionError::Spotlight(SpotlightError::InvalidTarget),
    );
    submit(&mut moved, Action::ReturnToPreparation);
    submit(
        &mut moved,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    submit(&mut moved, Action::ReturnToSelection);
    submit(
        &mut moved,
        Action::ChooseSpotlight {
            index: 0,
            unit: other,
        },
    );
    let run = moved.session.run();
    assert_eq!(run.member_investment_bonuses(other).unwrap().speed, 31);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), 5);
    assert!(run.effects.active(old));
    assert!(!run.effects.active(latest));
    submit(
        &mut moved,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert_eq!(
        moved
            .session
            .run()
            .member_investment_bonuses(first)
            .unwrap()
            .speed,
        10
    );
    submit(&mut fork, Action::ReturnToPreparation);
    submit(
        &mut fork,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    submit(&mut fork, Action::ReturnToSelection);
    submit(
        &mut fork,
        Action::ChooseSpotlight {
            index: 0,
            unit: other,
        },
    );
    assert_eq!(
        fork.session()
            .run()
            .effects
            .records()
            .filter(|r| r.active)
            .count(),
        2
    );
    submit(
        &mut fork,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert_eq!(
        fork.session()
            .run()
            .member_investment_bonuses(first)
            .unwrap()
            .speed,
        7
    );
}

// 按固定图鉴的抽样顺序构造测试输入，直接走模拟器使用的抽取路径。
fn light_roll(wanted: u32, excluded: &[u32]) -> usize {
    crate::spotlight::lights()
        .filter(|(o, _)| !excluded.contains(&o.id))
        .position(|(o, _)| o.id == wanted)
        .unwrap()
}

#[test]
fn bubble_tea_changes_the_fixed_pool_and_all_held_difficulty() {
    use crate::companion::{CompanionRoll, TeaOption};
    let (mut g, unit, _) = before_boss(false, true);
    let mode = SpotlightMode::Boss;
    g.session
        .run
        .companion
        .init(CompanionRoll::fixture(111001).select(false));
    let mut old = g.clone();
    let mut normal = [(82, 6), (81, 0)].into_iter();
    let options = old
        .draw_s2_spotlights(mode, |n| {
            let (size, i) = normal.next().unwrap();
            assert_eq!(n, size);
            i
        })
        .unwrap();
    assert_eq!((options[0].id, options[0].difficulty), (100105, 5));
    submit(&mut old, Action::Offer(Offer::Spotlights { mode, options }));
    submit(&mut old, Action::ChooseSpotlight { unit, index: 0 });
    assert_eq!(old.session.run.enemy_difficulty_delta(NodeKind::Boss), 5);
    let mut heal = old.clone();
    heal.session
        .run
        .tea_event(TeaOption::Heal, &mut |_| panic!());
    assert_eq!(heal.session.run.enemy_difficulty_delta(NodeKind::Boss), 5);
    old.session
        .run
        .tea_event(TeaOption::Event, &mut |_| panic!());
    assert_eq!(old.session.run.enemy_difficulty_delta(NodeKind::Boss), 0);
    assert_eq!(
        old.session.run.spotlights.history()[0].selected.difficulty,
        5
    );

    g.session.run.tea_event(TeaOption::Event, &mut |_| panic!());
    for i in 6..=7 {
        let mut expected = [(107, i), (105, 0)].into_iter();
        let pair = g
            .draw_s2_spotlights(mode, |n| {
                let (size, slot) = expected.next().unwrap();
                assert_eq!(n, size);
                slot
            })
            .unwrap();
        assert_eq!(pair[0].id, 100105);
        assert_eq!(pair[0].difficulty, 0);
        assert_eq!(expected.next(), None);
    }
    let options = g.draw_s2_spotlights(mode, |_| 0).unwrap();
    submit(&mut g, Action::Offer(Offer::Spotlights { mode, options }));
    for i in 4..=5 {
        let replacement = g
            .draw_s2_spotlight_replacement(1, |n| {
                assert_eq!(n, 105);
                i
            })
            .unwrap();
        assert_eq!((replacement.id, replacement.difficulty), (100105, 0));
    }
    let replacement = g.draw_s2_spotlight_replacement(1, |_| 5).unwrap();
    submit(
        &mut g,
        Action::Reroll(Reroll::Spotlight {
            index: 1,
            replacement,
        }),
    );
    submit(&mut g, Action::ChooseSpotlight { unit, index: 1 });
    assert_eq!(g.session.run.enemy_difficulty_delta(NodeKind::Boss), 0);
}

#[test]
fn mandatory_spotlights_can_be_finished_without_refresh_money_and_replay_is_exact() {
    let (mut game, unit, _) = before_boss(false, true);
    let mode = SpotlightMode::Boss;
    game.session.run.set_coins(0);
    let blocked = [100111, 100800];
    let rolls = [
        light_roll(blocked[0], &[]),
        light_roll(blocked[1], &blocked[..1]),
    ];
    let mut raw = rolls.into_iter();
    let pair = game
        .draw_spotlights(mode, crate::spotlight::lights(), |_| raw.next().unwrap())
        .unwrap();
    assert_eq!(pair.map(|o| o.id), blocked);
    assert!(
        pair.iter()
            .all(|&o| game.session.run.validate_spotlight_pick(o, unit).is_err())
    );
    let mut paid = game.clone();
    paid.session.run.set_coins(1);
    let mut ordinary = rolls.into_iter();
    assert_eq!(
        paid.draw_s2_spotlights(mode, |_| ordinary.next().unwrap())
            .unwrap(),
        pair
    );
    let mut fixed = rolls.into_iter().chain([0]);
    let options = game
        .draw_s2_spotlights(mode, |_| fixed.next().unwrap())
        .unwrap();
    assert_eq!(options[0], pair[0]);
    assert_eq!(fixed.next(), None);
    assert_eq!(
        game.session.run.validate_spotlight_pick(options[1], unit),
        Ok(())
    );
    submit(
        &mut game,
        Action::Offer(Offer::Spotlights { mode, options }),
    );
    submit(&mut game, Action::ChooseSpotlight { index: 1, unit });
    assert_eq!(game.session.run.economy.coins(), 0);
}

#[test]
fn last_discounted_roll_preserves_history_and_a_playable_slot() {
    for (extended, count) in [(false, 6), (true, 8)] {
        let (mut game, unit, _) = before_boss(extended, true);
        game.session.run.set_coins(count + 1);
        let mut seen = vec![100111, 100000];
        let options = [100111, 100000].map(|id| SpotlightOption::s2(id).unwrap());
        submit(
            &mut game,
            Action::Offer(Offer::Spotlights {
                mode: SpotlightMode::Boss,
                options,
            }),
        );
        for n in 1..count {
            let id = 100000 + n;
            let replacement = SpotlightOption::s2(id).unwrap();
            submit(
                &mut game,
                Action::Reroll(Reroll::Spotlight {
                    index: 1,
                    replacement,
                }),
            );
            seen.push(id);
        }
        assert_eq!(game.session.run.economy.coins(), 2);
        let mut rolls = [light_roll(100800, &seen), 0].into_iter();
        let replacement = game
            .draw_s2_spotlight_replacement(1, |_| rolls.next().unwrap())
            .unwrap();
        assert!(!seen.contains(&replacement.id));
        assert_eq!(rolls.next(), None);
        submit(
            &mut game,
            Action::Reroll(Reroll::Spotlight {
                index: 1,
                replacement,
            }),
        );
        assert_eq!(game.session.run.economy.coins(), 1);
        assert!(matches!(
            game.decision().1,
            Decision::Spotlights { price: 2, .. }
        ));
        assert!(
            game.draw_s2_spotlight_replacement(0, |_| panic!("cannot pay"))
                .is_err()
        );
        submit(&mut game, Action::ChooseSpotlight { index: 1, unit });
    }
}

#[test]
fn last_free_purchase_roll_and_optional_reselection_use_different_guarantees() {
    use crate::simulation::{Operation, RunSession, View};
    let (mut g, unit, _) = before_boss(false, true);
    let mut paid = g.clone();
    let mut credited = g.clone();
    credited.session.run.set_coins(0);
    credited.session.run.spotlights.grant_credits(0, 2);
    let env = (0..512)
        .find_map(|seed| {
            let mut opening = RunSession::new(seed);
            let (step, View::Environments { options, .. }) = opening.decision() else {
                unreachable!()
            };
            let index = options.iter().position(|o| o.number() == 151)?;
            opening.submit(step, Operation::Choose(index)).unwrap();
            opening.game().unwrap().run().environment.clone()
        })
        .unwrap();
    let mut draws = [light_roll(100111, &[]), light_roll(100800, &[100111])].into_iter();
    let options = credited
        .draw_s2_spotlights(SpotlightMode::Boss, |_| draws.next().unwrap())
        .unwrap();
    assert_eq!(options.map(|o| o.id), [100111, 100800]);
    submit(
        &mut credited,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options,
        }),
    );
    assert_eq!(credited.session.run.spotlights.free_refreshes(), 2);
    g.session.run.environment = Some(env);
    g.session.run.set_coins(0);
    let options = [100111, 100000].map(|id| SpotlightOption::s2(id).unwrap());
    submit(
        &mut g,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options,
        }),
    );
    let mut seen = vec![100111, 100000];
    for id in 100001..=100005 {
        submit(
            &mut g,
            Action::Reroll(Reroll::Spotlight {
                index: 1,
                replacement: SpotlightOption::s2(id).unwrap(),
            }),
        );
        seen.push(id);
    }
    assert!(matches!(
        g.decision().1,
        Decision::Spotlights {
            price: 0,
            used: 5,
            ..
        }
    ));
    let mut rolls = [light_roll(100800, &seen), 0].into_iter();
    let replacement = g
        .draw_s2_spotlight_replacement(1, |_| rolls.next().unwrap())
        .unwrap();
    assert_eq!(rolls.next(), None);
    assert!(!seen.contains(&replacement.id));
    submit(
        &mut g,
        Action::Reroll(Reroll::Spotlight {
            index: 1,
            replacement,
        }),
    );
    assert!(matches!(
        g.decision().1,
        Decision::Spotlights {
            price: 1,
            used: 6,
            ..
        }
    ));
    submit(&mut g, Action::ChooseSpotlight { index: 1, unit });
    assert_eq!(g.session.run.economy.coins(), 0);

    submit(
        &mut paid,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options,
        }),
    );
    submit(&mut paid, Action::ChooseSpotlight { index: 1, unit });
    paid.session.route.index = 15;
    paid.session.run.set_coins(0);
    let h = paid.session.run.spotlights.history()[0].handle;
    let mode = SpotlightMode::Reselect(h);
    let mut draws = [light_roll(100111, &[]), light_roll(100800, &[100111])].into_iter();
    let options = paid
        .draw_s2_spotlights(mode, |_| draws.next().unwrap())
        .unwrap();
    assert_eq!(options.map(|opt| opt.id), [100111, 100800]);
    submit(
        &mut paid,
        Action::Offer(Offer::Spotlights { mode, options }),
    );
    submit(&mut paid, Action::CancelSpotlightReselection);
    assert!(paid.session.run.effects.active(h));
}

#[test]
fn no_spotlight_draw_or_spend_before_a_character_can_be_chosen() {
    let (mut g, _, _) = before_boss(false, true);
    let mode = SpotlightMode::Boss;
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(1))),
    );
    assert!(!g.can_offer_spotlights(mode));
    assert_eq!(
        g.draw_s2_spotlights(mode, |_| panic!()),
        Err(SpotlightError::Unavailable)
    );
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(1))),
    );
    assert!(g.can_offer_spotlights(mode));
}
