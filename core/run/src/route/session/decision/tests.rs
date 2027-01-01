use crate::route::session::{Offer, Reroll};
mod encounter;
mod refresh;
mod spotlight;
mod spotlight_catalog;
mod tea;

use super::*;
use crate::{
    Health,
    items::CrystalReward,
    route::RouteProgress,
    tests::{place_front, state},
};

fn submit(game: &mut DecisionSession, action: Action<'_>) -> ActionResult {
    game.step(game.decision().0, action, |_| 0).unwrap()
}

fn win(attempt: AttemptId, drops: &mut Vec<CrystalDrop>) -> Action<'_> {
    Action::Finish {
        attempt,
        result: NodeResult::Win,
        progress: 100.0,
        report: BattleReport::default(),
        drops,
    }
}

#[test]
fn replay_third_plane_with_reroll_gift_and_supply() {
    let mut run = state();
    place_front(&mut run);
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    let route = RouteProgress {
        index: 16,
        ..RouteProgress::default()
    };
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    assert_eq!(game.session().route().current().id, "3-1");
    let ActionResult::Battle(old) = submit(&mut game, Action::Start { seed: 42 }) else {
        panic!()
    };
    submit(&mut game, Action::EnemyDifficulty(Some(301)));
    let ActionResult::Battle(start) = submit(&mut game, Action::Restart) else {
        panic!()
    };
    assert_eq!((start.seed, start.base_enemy_difficulty), (42, 301));
    let (id, battle) = game.decision();
    assert_eq!(battle, Decision::Battle(start.id));
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::White,
        contents: Box::new([CrystalReward::Coins(1)]),
    }];
    assert_eq!(
        game.step(id, win(old.id, &mut drops), |_| panic!())
            .unwrap_err(),
        ActionError::Finish(FinishNodeError::StaleAttempt)
    );
    assert_eq!(drops.len(), 1);
    submit(&mut game, win(start.id, &mut drops));
    assert!(drops.is_empty());
    assert!(matches!(
        game.decision().1,
        Decision::NeedInvestments { plane: 3, .. }
    ));
    let options = [302901, 100301, 303001].map(|id| InvestmentId::from_id(id).unwrap());
    submit(
        &mut game,
        Action::Offer(Offer::Investments {
            options,
            refreshes: 1,
        }),
    );
    let id = game.decision().0;
    let mut reroll = options;
    reroll[0] = InvestmentId::from_id(302501).unwrap();
    assert_eq!(
        game.step(
            id,
            Action::Reroll(Reroll::Investments(reroll)),
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::Investment(InvestmentChoiceError::MissingPeppy)
    );
    assert_eq!(
        game.decision(),
        (
            id,
            Decision::Investments {
                options,
                refreshes: 1
            }
        )
    );
    reroll[0] = InvestmentId::from_id(302701).unwrap();
    submit(&mut game, Action::Reroll(Reroll::Investments(reroll)));
    assert_eq!(
        game.step(id, Action::Choose(0), |_| panic!()).unwrap_err(),
        ActionError::StaleDecision
    );
    let mut fork = game.clone();
    let current = game.decision().0;
    assert_eq!(
        fork.step(current, Action::Choose(0), |_| panic!())
            .unwrap_err(),
        ActionError::StaleDecision
    );
    submit(&mut fork, Action::Choose(1));
    assert!(matches!(fork.decision().1, Decision::Preparation));
    assert_eq!(
        game.decision().1,
        Decision::Investments {
            options: reroll,
            refreshes: 0
        }
    );
    submit(&mut game, Action::Choose(0));
    let id = game.decision().0;
    assert_eq!(
        game.decision().1,
        Decision::InvestmentCrystal(InvestmentCrystal {
            quality: CrystalQuality::Rainbow,
            orb_id: Some(121011)
        })
    );
    let coins = game.session().run().economy.coins();
    let reward = |quality| {
        Action::Drop(CrystalDrop {
            quality,
            contents: Box::new([CrystalReward::Coins(12)]),
        })
    };
    assert_eq!(
        game.step(id, reward(CrystalQuality::Gold), |_| panic!())
            .unwrap_err(),
        ActionError::InvalidDrop
    );
    assert_eq!(
        game.step(id, Action::Start { seed: 9 }, |_| panic!())
            .unwrap_err(),
        ActionError::UnexpectedAction
    );
    let ActionResult::Crystal(crystal) = submit(&mut game, reward(CrystalQuality::Rainbow)) else {
        panic!()
    };
    assert_eq!(game.session().run().economy.coins(), coins);
    submit(&mut game, Action::OpenCrystal(crystal));
    assert_eq!(game.session().run().economy.coins(), coins + 12);
    let ActionResult::Battle(next) = submit(&mut game, Action::Start { seed: 9 }) else {
        panic!()
    };
    submit(&mut game, win(next.id, &mut drops));
    assert!(matches!(game.decision().1, Decision::NeedSupply { .. }));
    let character = game.session().run().catalog().character_id(1, 0);
    let choices = [SupplyOption {
        character,
        equipment: &[],
    }];
    submit(
        &mut game,
        Action::Offer(Offer::Supply {
            options: &choices,
            refreshable: false,
        }),
    );
    assert!(matches!(game.decision().1, Decision::Supply([group]) if group.character == character));
    submit(&mut game, Action::Choose(0));
    assert_eq!(game.session().route().current().id, "3-4");
    assert_eq!(game.session().run().investments(), &[reroll[0]]);
    assert_eq!(fork.session().run().investments(), &[options[1]]);
}

#[test]
fn strategy_master_grant_resumes_after_nested_gold_choice() {
    let mut run = state();
    place_front(&mut run);
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    let route = RouteProgress {
        index: 1,
        environment: crate::route::EnvironmentRoute::StrategyMaster,
        ..RouteProgress::default()
    };
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    let ActionResult::Battle(start) = submit(&mut game, Action::Start { seed: 7 }) else {
        panic!()
    };
    submit(&mut game, win(start.id, &mut vec![]));
    assert!(matches!(
        game.decision().1,
        Decision::NeedInvestments {
            fixed_refreshes: None,
            ..
        }
    ));
    let gold = game.session().run().economy.coins();
    let id = InvestmentId::from_id(302201).unwrap();
    let offers = [
        id,
        InvestmentId::from_id(100101).unwrap(),
        InvestmentId::from_id(100201).unwrap(),
    ];
    submit(
        &mut game,
        Action::Offer(Offer::InvestmentSlots {
            options: offers,
            base_refreshes_per_slot: 1,
        }),
    );
    let ticket = game.decision().0;
    submit(&mut game, Action::Choose(0));
    assert_eq!(
        game.step(ticket, Action::Choose(0), |_| panic!())
            .unwrap_err(),
        ActionError::StaleDecision
    );
    assert_eq!(game.session().run().economy.coins(), gold + 2);
    assert!(matches!(
        game.decision().1,
        Decision::NeedInvestments {
            fixed_refreshes: Some([3, 3, 3]),
            ..
        }
    ));
    let options = [200301, 200601, 201201].map(|id| InvestmentId::from_id(id).unwrap());
    let ticket = game.decision().0;
    assert_eq!(
        game.step(
            ticket,
            Action::Offer(Offer::Investments {
                options,
                refreshes: 3
            }),
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::RefreshUnavailable
    );
    let mut locked = game.clone();
    submit(
        &mut locked,
        Action::Offer(Offer::InvestmentSlots {
            options,
            base_refreshes_per_slot: 0,
        }),
    );
    assert_eq!(
        locked.decision().1,
        Decision::InvestmentSlots {
            options,
            refreshes: [0; 3]
        }
    );
    assert!(locked.session().route().investment_refresh_locked());
    assert_eq!(
        locked.draw_investment_replacement(0, |_| panic!(), |_| panic!()),
        Err(InvestmentDrawError::SlotUnavailable)
    );
    submit(
        &mut game,
        Action::Offer(Offer::InvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        }),
    );
    let mut next = options;
    next[1] = InvestmentId::from_id(200801).unwrap();
    submit(
        &mut game,
        Action::Reroll(Reroll::InvestmentSlot {
            index: 1,
            replacement: next[1],
        }),
    );
    let before = game.decision().0;
    assert_eq!(
        game.step(
            before,
            Action::Reroll(Reroll::InvestmentSlot {
                index: 0,
                replacement: options[1]
            }),
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::Investment(InvestmentChoiceError::Duplicate(options[1]))
    );
    assert_eq!(
        game.decision(),
        (
            before,
            Decision::InvestmentSlots {
                options: next,
                refreshes: [3, 2, 3]
            }
        )
    );
    let mut fork = game.clone();
    for index in [1, 1, 0, 0, 0, 2, 2, 2] {
        let replacement = fork
            .draw_investment_replacement(index, |_| 1, |_| 0)
            .unwrap();
        assert!(!options.contains(&replacement));
        submit(
            &mut fork,
            Action::Reroll(Reroll::InvestmentSlot { index, replacement }),
        );
    }
    assert!(fork.session().route().investment_refresh_locked());
    assert_eq!(
        fork.draw_investment_replacement(1, |_| panic!(), |_| panic!()),
        Err(InvestmentDrawError::SlotUnavailable)
    );
    assert_eq!(
        game.session().route().fixed_investment_refreshes(),
        Some([3, 2, 3])
    );
    submit(&mut game, Action::Choose(2));
    assert_eq!(game.session().run().investments(), &[id, next[2]]);
    assert_eq!(game.session().route().current().id, "1-3");
    assert_eq!(game.decision().1, Decision::Preparation);
    assert_eq!(game.session().run().economy.coins(), gold + 6);
}
