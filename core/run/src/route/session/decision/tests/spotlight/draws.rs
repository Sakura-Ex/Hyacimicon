use super::*;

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
