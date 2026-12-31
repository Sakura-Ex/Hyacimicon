use super::*;

fn investment_session(
    effect: u32,
    environment: crate::route::EnvironmentRoute,
    index: usize,
) -> DecisionSession {
    use crate::companion::CompanionRoll;
    let mut run = crate::simulation::s2_fixture();
    let mut route = RouteProgress {
        index,
        environment,
        ..RouteProgress::default()
    };
    let mut plan = crate::opponents::Plan::draw(false, |_| 0);
    plan.companion = CompanionRoll::fixture(effect);
    route.reveal_opponents(&mut run, plan.into());
    route.sync_version(&run);
    let mut g = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    g.session.route.advance(&mut g.session.run, |_| 0);
    g
}

fn rabbit(mixed: bool) -> DecisionSession {
    use crate::route::EnvironmentRoute;
    let env = if mixed {
        EnvironmentRoute::Quality(crate::environment::QualityRule::Mixed)
    } else {
        EnvironmentRoute::Standard
    };
    let g = investment_session(107005, env, 1);
    assert!(g.session.run.investment_refresh_upgrade());
    g
}

#[test]
fn bubble_overrides_regular_rounds_but_preserves_environment_rerolls_and_the_account_gate() {
    use crate::{
        environment::{InvestmentQuality::*, QualityRule},
        route::EnvironmentRoute::*,
    };
    for (env, amount) in [
        (Standard, 1),
        (Quality(QualityRule::Always(Prismatic)), 1),
        (Quality(QualityRule::Mixed), 3),
        (StrategyMaster, 1),
    ] {
        for index in [1, 9, 16] {
            let mut g = investment_session(111005, env, index);
            let initial = g.draw_investments(Silver, |_| 1, |_| 0).unwrap();
            assert_eq!(initial.map(InvestmentId::quality), [Prismatic, Gold, Gold]);
            let mut wrong = initial;
            wrong.swap(0, 1);
            assert!(
                g.step(
                    g.decision().0,
                    Action::OfferInvestmentSlots {
                        options: wrong,
                        base_refreshes_per_slot: 1
                    },
                    |_| panic!()
                )
                .is_err()
            );
            let mut locked = g.clone();
            submit(
                &mut locked,
                Action::OfferInvestmentSlots {
                    options: initial,
                    base_refreshes_per_slot: 0,
                },
            );
            assert!(matches!(
                locked.decision().1,
                Decision::InvestmentSlots {
                    refreshes: [0, 0, 0],
                    ..
                }
            ));
            submit(
                &mut g,
                Action::OfferInvestmentSlots {
                    options: initial,
                    base_refreshes_per_slot: 1,
                },
            );
            let Decision::InvestmentSlots { refreshes, .. } = g.decision().1 else {
                panic!()
            };
            assert_eq!(refreshes, [amount; 3]);
            for (i, q) in [Prismatic, Gold, Gold].into_iter().enumerate() {
                assert_eq!(replace(&mut g, i).quality(), q);
            }
            submit(&mut g, Action::Choose(1));
            let r = &g.session.run;
            assert_eq!(r.investments().len(), 1);
            assert_eq!(
                r.battle_effects.quality_increase,
                r.difficulty().investment_difficulty_rate()
            );
        }
    }
}

#[test]
fn bubble_keeps_scheduled_gold_and_master_extra_picks_separate() {
    use crate::{environment::InvestmentQuality::*, route::EnvironmentRoute::StrategyMaster};
    let mut g = investment_session(111005, StrategyMaster, 1);
    let mut initial = g.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    initial[0] = InvestmentId::from_id(302201).unwrap();
    let before = g.session.run.coins();
    submit(
        &mut g,
        Action::OfferInvestmentSlots {
            options: initial,
            base_refreshes_per_slot: 1,
        },
    );
    submit(&mut g, Action::Choose(0));
    assert_eq!(g.session.run.coins(), before + 2);
    let extra = g.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    assert_eq!(extra.map(InvestmentId::quality), [Gold; 3]);
    assert_eq!(g.session.route.fixed_investment_refreshes(), Some([3; 3]));
    submit(
        &mut g,
        Action::OfferInvestmentSlots {
            options: extra,
            base_refreshes_per_slot: 1,
        },
    );
    submit(&mut g, Action::Choose(0));
    assert_eq!(g.session.route.master_owned, 2);
    let r = &g.session.run;
    assert_eq!(
        r.battle_effects.quality_increase,
        2 * r.difficulty().investment_difficulty_rate()
    );
    let g = investment_session(111005, StrategyMaster, 19);
    let extra = g.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    assert_eq!(g.session.route.current().key, crate::route::NodeId(3, 5));
    assert_eq!(extra.map(InvestmentId::quality), [Silver; 3]);
}

fn replace(g: &mut DecisionSession, index: usize) -> InvestmentId {
    let replacement = g.draw_investment_replacement(index, |_| 1, |_| 0).unwrap();
    submit(g, Action::RefreshInvestmentSlot { index, replacement });
    replacement
}

#[test]
fn first_slot_reroll_per_plane_promotes_only_that_slot_in_a_fixed_menu() {
    use crate::environment::InvestmentQuality::*;
    let mut g = rabbit(true);
    let mut direct = g.session().clone();
    let initial = g.draw_investments(Prismatic, |_| 1, |_| 0).unwrap();
    assert_eq!(
        initial.map(InvestmentId::quality),
        [Silver, Gold, Prismatic]
    );
    submit(
        &mut g,
        Action::OfferInvestmentSlots {
            options: initial,
            base_refreshes_per_slot: 1,
        },
    );
    let id = g.decision().0;
    let old = g.decision().1;
    let replacement = g.draw_investment_replacement(0, |_| 1, |_| 0).unwrap();
    assert_eq!(replacement.quality(), Gold);
    assert_eq!(old, g.decision().1);
    let mut cap = g.clone();
    assert_eq!(replace(&mut cap, 2).quality(), Prismatic);
    assert!(!cap.session.run.investment_refresh_upgrade());
    assert_eq!(replace(&mut cap, 0).quality(), Silver);
    for bad in [initial[0], initial[1]] {
        assert!(
            g.step(
                id,
                Action::RefreshInvestmentSlot {
                    index: 0,
                    replacement: bad
                },
                |_| panic!()
            )
            .is_err()
        );
        assert!(g.session.run.investment_refresh_upgrade());
    }
    assert_eq!(replace(&mut g, 0), replacement);
    let Decision::InvestmentSlots { options, refreshes } = g.decision().1 else {
        panic!()
    };
    assert_eq!(options, [replacement, initial[1], initial[2]]);
    // 直接提交缺少菇菇兔刷新动作，固定三格仍按首屏品质核对。
    assert_eq!(
        direct.take_investment(options, 0, |_| unreachable!()),
        Err(crate::environment::InvestmentChoiceError::WrongQuality {
            index: 0,
            expected: Silver,
            actual: Gold
        })
    );
    assert!(direct.run().investment_refresh_upgrade());
    assert_eq!(refreshes, [2, 3, 3]);
    assert!(!g.session.run.investment_refresh_upgrade());
    assert_eq!(replace(&mut g, 0).quality(), Gold);
    assert_eq!(replace(&mut g, 1).quality(), Gold);
    g.session.run.companion.set_plane(1);
    assert!(!g.session.run.investment_refresh_upgrade());
    submit(&mut g, Action::Choose(0));
    assert_eq!(
        g.session.run.battle_effects.quality_increase,
        g.session.run.difficulty().investment_difficulty_rate()
    );
    g.session.route.index = 8;
    g.session.route.advance(&mut g.session.run, |_| 0);
    assert!(g.session.run.investment_refresh_upgrade());
}

#[test]
fn bonus_and_regular_investments_share_upgrade_but_keep_distinct_difficulty_and_budgets() {
    use crate::environment::InvestmentQuality::*;
    let mut g = rabbit(false);
    let options = [302201, 100101, 100201].map(|n| InvestmentId::from_id(n).unwrap());
    submit(
        &mut g,
        Action::OfferInvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        },
    );
    submit(&mut g, Action::Choose(0));
    let points = g.session.run.battle_effects.quality_increase;
    let bonus = g.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    assert_eq!(bonus.map(InvestmentId::quality), [Gold; 3]);
    let mut locked = g.clone();
    submit(
        &mut locked,
        Action::OfferInvestmentSlots {
            options: bonus,
            base_refreshes_per_slot: 0,
        },
    );
    assert!(
        locked
            .draw_investment_replacement(1, |_| panic!(), |_| panic!())
            .is_err()
    );
    assert!(locked.session.run.investment_refresh_upgrade());
    submit(
        &mut g,
        Action::OfferInvestmentSlots {
            options: bonus,
            base_refreshes_per_slot: 1,
        },
    );
    assert_eq!(replace(&mut g, 1).quality(), Prismatic);
    assert_eq!(
        g.session.route.fixed_investment_refreshes(),
        Some([3, 2, 3])
    );
    assert_eq!(replace(&mut g, 0).quality(), Gold);
    submit(&mut g, Action::Choose(1));
    assert_eq!(g.session.run.battle_effects.quality_increase, points);
}

#[test]
fn partner_promotion_follows_investment_upgrade_and_preserves_legacy_group_replay() {
    use crate::environment::InvestmentQuality::*;
    let mut g = rabbit(true);
    let mut initial = g.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    initial[0] = InvestmentId::from_id(104201).unwrap();
    submit(
        &mut g,
        Action::OfferInvestmentSlots {
            options: initial,
            base_refreshes_per_slot: 1,
        },
    );
    submit(&mut g, Action::Choose(0));
    g.session.route.index = 8;
    for _ in 0..2 {
        g.session.route.advance(&mut g.session.run, |_| 0);
    }
    let screen = g.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    assert_eq!(
        screen.map(InvestmentId::quality),
        [Gold, Prismatic, Prismatic]
    );
    submit(
        &mut g,
        Action::OfferInvestmentSlots {
            options: screen,
            base_refreshes_per_slot: 1,
        },
    );
    assert_eq!(replace(&mut g, 0).quality(), Prismatic);
    let mut group = rabbit(false);
    let options = group.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    submit(
        &mut group,
        Action::OfferInvestments {
            options,
            refreshes: 2,
        },
    );
    let refresh = group.draw_investment_group(|_| 1, |_| 0).unwrap();
    assert_eq!(refresh.map(InvestmentId::quality), [Gold; 3]);
    submit(&mut group, Action::RefreshInvestments(refresh));
    assert!(!group.session.run.investment_refresh_upgrade());
    let again = group.draw_investment_group(|_| 1, |_| 0).unwrap();
    assert_eq!(again.map(InvestmentId::quality), [Gold; 3]);
}

#[test]
fn generated_choices_use_current_eligibility_and_require_a_separate_commit() {
    use crate::choice::PoolError;
    use crate::environment::InvestmentQuality::Prismatic;
    let mut game = after_battle(16);
    let id = game.decision().0;
    let only_two = |id: InvestmentId| usize::from(matches!(id.id(), 302901 | 303001 | 302501));
    assert_eq!(
        game.draw_investments(Prismatic, only_two, |_| panic!()),
        Err(InvestmentDrawError::Pool {
            quality: Prismatic,
            cause: PoolError::Insufficient {
                required: 3,
                available: 2
            }
        })
    );
    let options = game.draw_investments(Prismatic, |_| 1, |_| 0).unwrap();
    assert_eq!(game.decision().0, id);
    assert_eq!(
        game.clone().draw_investments(Prismatic, |_| 1, |_| 0),
        Ok(options)
    );
    submit(
        &mut game,
        Action::OfferInvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        },
    );
    let ticket = game.decision().0;
    let replacement = game.draw_investment_replacement(1, |_| 1, |_| 0).unwrap();
    assert!(!options.contains(&replacement));
    assert_eq!(replacement.quality(), Prismatic);
    assert_eq!(game.decision().0, ticket);
    submit(
        &mut game,
        Action::RefreshInvestmentSlot {
            index: 1,
            replacement,
        },
    );
    assert_eq!(
        game.draw_investment_replacement(1, |_| panic!(), |_| panic!()),
        Err(InvestmentDrawError::SlotUnavailable)
    );
    submit(&mut game, Action::Choose(1));
    assert_eq!(game.session().run().investments(), &[replacement]);
}

#[test]
fn mixed_quality_preflights_every_pool_and_draws_in_slot_order() {
    use crate::{
        choice::PoolError,
        environment::{InvestmentQuality::*, QualityRule},
        route::EnvironmentRoute,
    };
    let mut run = state();
    place_front(&mut run);
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    let route = RouteProgress {
        index: 16,
        environment: EnvironmentRoute::Quality(QualityRule::Mixed),
        ..Default::default()
    };
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    let ActionResult::Battle(start) = submit(&mut game, Action::Start { seed: 22 }) else {
        panic!()
    };
    submit(&mut game, win(start.id, &mut vec![]));
    assert_eq!(
        game.draw_investments(
            Gold,
            |id| usize::from(id.quality() != Prismatic),
            |_| panic!()
        ),
        Err(InvestmentDrawError::Pool {
            quality: Prismatic,
            cause: PoolError::Insufficient {
                required: 1,
                available: 0
            }
        })
    );
    let options = game.draw_investments(Gold, |_| 1, |max| max - 1).unwrap();
    assert_eq!(options.map(|id| id.quality()), [Silver, Gold, Prismatic]);
    for (base, expected) in [(0, 0), (u8::MAX - 1, u8::MAX)] {
        let mut boundary = game.clone();
        submit(
            &mut boundary,
            Action::OfferInvestmentSlots {
                options,
                base_refreshes_per_slot: base,
            },
        );
        assert_eq!(
            boundary.decision().1,
            Decision::InvestmentSlots {
                options,
                refreshes: [expected; 3]
            }
        );
    }
    let ticket = game.decision().0;
    assert_eq!(
        game.step(
            ticket,
            Action::OfferInvestments {
                options,
                refreshes: 2
            },
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::RefreshUnavailable
    );
    submit(
        &mut game,
        Action::OfferInvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        },
    );
    for remaining in [2, 1, 0] {
        let replacement = game.draw_investment_replacement(1, |_| 1, |_| 0).unwrap();
        submit(
            &mut game,
            Action::RefreshInvestmentSlot {
                index: 1,
                replacement,
            },
        );
        assert_eq!(
            game.decision().1,
            Decision::InvestmentSlots {
                options: [options[0], replacement, options[2]],
                refreshes: [3, remaining, 3]
            }
        );
    }
    assert_eq!(
        game.draw_investment_replacement(1, |_| panic!(), |_| panic!()),
        Err(InvestmentDrawError::SlotUnavailable)
    );
    // 普通整组回放保留每格的品质。
    let mut game = after_battle(16);
    submit(
        &mut game,
        Action::OfferInvestments {
            options,
            refreshes: 2,
        },
    );
    let id = game.decision().0;
    let reroll = game.draw_investment_group(|_| 1, |_| 0).unwrap();
    assert!(reroll.iter().all(|id| !options.contains(id)));
    assert_eq!(reroll.map(|id| id.quality()), [Silver, Gold, Prismatic]);
    assert_eq!(
        game.decision(),
        (
            id,
            Decision::Investments {
                options,
                refreshes: 2
            }
        )
    );
    submit(&mut game, Action::RefreshInvestments(reroll));
    assert_eq!(
        game.decision().1,
        Decision::Investments {
            options: reroll,
            refreshes: 1
        }
    );
}

use crate::choice::ChoiceError;

fn after_battle(index: usize) -> DecisionSession {
    let mut run = state();
    place_front(&mut run);
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    let route = RouteProgress {
        index,
        ..Default::default()
    };
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    let ActionResult::Battle(start) = submit(&mut game, Action::Start { seed: 12 }) else {
        panic!()
    };
    submit(&mut game, win(start.id, &mut vec![]));
    game
}

#[test]
fn replay_rejects_duplicate_options_before_choosing_another_slot() {
    let game = after_battle(1);
    let mut replay = game.session().clone();
    let before = replay.run().coins();
    let [first, second, third] =
        [100201, 100101, 100501].map(|id| InvestmentId::from_id(id).unwrap());
    assert_eq!(
        replay.take_investment([first, second, second], 0, |_| panic!()),
        Err(InvestmentChoiceError::Duplicate(second))
    );
    assert_eq!(replay.run().coins(), before);
    assert!(replay.run().investments().is_empty());
    replay
        .take_investment([first, second, third], 0, |_| 0)
        .unwrap();
    assert_eq!(replay.run().investments(), [first]);
}

#[test]
fn replacement_draw_requires_the_two_unchanged_slots_to_remain_eligible() {
    let mut game = after_battle(16);
    game.session.run.set_coins(0);
    // 合成目录中没有四费角色。开矿后大规模招聘要实际招聘一人，故无法领取。
    let crystal = game.session.run.add_crystal(
        crate::CrystalQuality::White,
        vec![crate::CrystalReward::Coins(4)],
    );
    let options = [203101, 201302, 202201].map(|n| InvestmentId::from_id(n).unwrap());
    submit(
        &mut game,
        Action::OfferInvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        },
    );
    assert!(game.draw_investment_replacement(1, |_| 1, |_| 0).is_ok());
    submit(&mut game, Action::ReturnToPreparation);
    submit(&mut game, Action::OpenCrystal(crystal));
    submit(&mut game, Action::ReturnToSelection);
    let id = game.decision().0;
    assert_eq!(
        game.draw_investment_replacement(1, |_| panic!(), |_| panic!()),
        Err(InvestmentDrawError::SlotUnavailable)
    );
    let replacement = game.draw_investment_replacement(0, |_| 1, |_| 0).unwrap();
    assert_eq!(
        game.step(
            id,
            Action::RefreshInvestmentSlot {
                index: 1,
                replacement
            },
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::Investment(InvestmentChoiceError::NoRecruit(4))
    );
    assert_eq!(
        game.decision(),
        (
            id,
            Decision::InvestmentSlots {
                options,
                refreshes: [1; 3]
            }
        )
    );
    submit(
        &mut game,
        Action::RefreshInvestmentSlot {
            index: 0,
            replacement,
        },
    );
    assert!(game.draw_investment_replacement(1, |_| 1, |_| 0).is_ok());
}

#[test]
fn slots_keep_quality_and_reject_stale_or_group_actions() {
    let mut game = after_battle(16);
    let [a, b, c, d] = [302901, 100301, 303001, 302701].map(|n| InvestmentId::from_id(n).unwrap());
    let options = [a, b, c];
    submit(
        &mut game,
        Action::OfferInvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        },
    );
    let held = game.decision().0;
    submit(&mut game, Action::ReturnToPreparation);
    assert_eq!(
        game.decision().1,
        Decision::ChoicePreparation {
            can_move: false,
            can_open_crystal: true
        }
    );
    let view = game.decision().0;
    assert_eq!(
        game.step(
            view,
            Action::Swap(Position::Field(0), Position::Bench(0)),
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::UnexpectedAction
    );
    submit(&mut game, Action::ReturnToSelection);
    assert_eq!(
        game.step(held, Action::Choose(1), |_| panic!())
            .unwrap_err(),
        ActionError::StaleDecision
    );
    let id = game.decision().0;
    let change = |index, replacement| Action::RefreshInvestmentSlot { index, replacement };
    for (action, expected) in [
        (change(3, d), ActionError::InvalidChoice),
        (
            change(0, b),
            ActionError::Investment(InvestmentChoiceError::WrongQuality {
                index: 0,
                expected: a.quality(),
                actual: b.quality(),
            }),
        ),
        (
            change(2, a),
            ActionError::Investment(InvestmentChoiceError::Duplicate(a)),
        ),
        (
            Action::RefreshInvestments([d, b, c]),
            ActionError::UnexpectedAction,
        ),
    ] {
        assert_eq!(game.step(id, action, |_| panic!()).unwrap_err(), expected);
        assert_eq!(
            game.decision(),
            (
                id,
                Decision::InvestmentSlots {
                    options,
                    refreshes: [1; 3]
                }
            )
        );
    }
    submit(&mut game, change(0, d));
    assert_eq!(
        game.step(id, change(1, b), |_| panic!()).unwrap_err(),
        ActionError::StaleDecision
    );
    let id = game.decision().0;
    assert_eq!(
        game.step(id, change(0, a), |_| panic!()).unwrap_err(),
        ActionError::RefreshUnavailable
    );
    assert_eq!(
        game.decision(),
        (
            id,
            Decision::InvestmentSlots {
                options: [d, b, c],
                refreshes: [0, 1, 1]
            }
        )
    );
    let mut fork = game.clone();
    let ticket = fork.decision().0;
    assert_eq!(
        fork.step(ticket, change(2, a), |_| panic!()).unwrap_err(),
        ActionError::Investment(InvestmentChoiceError::Duplicate(a))
    );
    assert_eq!(fork.decision().0, ticket);
    let fresh = fork
        .draw_investment_replacement(
            2,
            |id| {
                assert_ne!(id, a);
                1
            },
            |_| 0,
        )
        .unwrap();
    submit(&mut fork, change(2, fresh));
    assert_eq!(
        fork.decision().1,
        Decision::InvestmentSlots {
            options: [d, b, fresh],
            refreshes: [0, 1, 0]
        }
    );
    submit(&mut game, Action::Choose(1));
    assert_eq!(game.session().run().investments(), &[b]);
}

#[test]
fn supply_refresh_validates_all_groups_before_spending() {
    let mut game = after_battle(17);
    let [a, b] = [0, 1].map(|i| game.session().run().catalog().character_id(1, i));
    let group = |character| SupplyOption {
        character,
        equipment: &[],
    };
    let groups = [group(a), group(b), group(a)];
    submit(&mut game, Action::OfferRefreshableSupply(&groups));
    let id = game.decision().0;
    let bad = [
        group(b),
        group(a),
        SupplyOption {
            character: a,
            equipment: &[u32::MAX],
        },
    ];
    assert_eq!(
        game.step(id, Action::RefreshSupply(&bad), |_| panic!())
            .unwrap_err(),
        ActionError::Supply(TakeSupplyError::UnknownEquipment(u32::MAX))
    );
    assert_eq!(
        game.step(id, Action::RefreshSupply(&groups[..2]), |_| panic!())
            .unwrap_err(),
        ActionError::Choice(ChoiceError::WrongLength)
    );
    assert!(matches!(game.decision().1,Decision::RefreshableSupply(g) if g[0].character==a));
    let mut fork = game.clone();
    let next = [group(b), group(a), group(b)];
    submit(&mut game, Action::RefreshSupply(&next));
    assert!(matches!(game.decision().1,Decision::Supply(g) if g[0].character==b));
    let id = game.decision().0;
    assert_eq!(
        game.step(id, Action::RefreshSupply(&groups), |_| panic!())
            .unwrap_err(),
        ActionError::RefreshUnavailable
    );
    submit(&mut fork, Action::Choose(0));
    submit(&mut game, Action::Choose(0));
    assert_eq!(game.session().route().current().id, "3-4");
    assert_eq!(
        game.session()
            .run()
            .units()
            .filter(|(_, u)| u.character == b)
            .count(),
        fork.session()
            .run()
            .units()
            .filter(|(_, u)| u.character == b)
            .count()
            + 1
    );
}
