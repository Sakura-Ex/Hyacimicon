use super::*;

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
