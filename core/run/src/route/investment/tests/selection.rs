use super::*;

#[test]
fn only_the_three_regular_investments_raise_difficulty() {
    use crate::{Difficulty, environment::QualityRule, route::EnvironmentRoute};
    use InvestmentQuality::{Gold, Prismatic, Silver};
    for (difficulty, rate) in [
        (Difficulty::A0, 0),
        (Difficulty::A1, 1),
        (Difficulty::A6, 1),
        (Difficulty::A7, 3),
        (Difficulty::A8, 3),
    ] {
        let mut run = state();
        assert!(run.set_difficulty(difficulty));
        for (index, q, total) in [(2, Gold, 1), (10, Prismatic, 3), (17, Silver, 3)] {
            let mut route = RouteProgress {
                index,
                stage: RouteStage::QualityInvestmentChoice,
                environment: EnvironmentRoute::Quality(QualityRule::Always(q)),
                ..Default::default()
            };
            route.sync_version(&run);
            assert!(
                route
                    .complete_quality_investment(&mut run, [q; 3], 3, |_| 0)
                    .is_err()
            );
            route
                .complete_quality_investment(&mut run, [q; 3], 0, |_| 0)
                .unwrap();
            assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), rate * total);
        }
        for index in [14, 20] {
            let mut route = RouteProgress {
                index,
                stage: RouteStage::QualityInvestmentChoice,
                environment: EnvironmentRoute::Quality(QualityRule::Always(Prismatic)),
                ..Default::default()
            };
            route.sync_version(&run);
            route
                .complete_quality_investment(&mut run, [Prismatic; 3], 0, |_| 0)
                .unwrap();
            assert_eq!(run.enemy_difficulty_delta(NodeKind::Encounter), rate * 3);
        }
    }
}

#[test]
fn rejected_selections_leave_draws_and_stale_routes_untouched() {
    use crate::{
        Layout,
        environment::InvestmentChoiceError,
        route::{FinishNodeError, WrongRouteStage},
    };
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 5,
            offers: 1,
        },
        crate::tests::catalog([2, 2, 0, 0, 0], 3),
    );
    let mut route = RouteProgress {
        index: 2,
        stage: RouteStage::InvestmentChoice,
        ..RouteProgress::default()
    };
    let mut draws = 0;
    let ids = [102401, 100101, 100201].map(|id| InvestmentId::from_id(id).unwrap());
    assert_eq!(
        route.take_investment(&mut run, ids, 0, |_| {
            draws += 1;
            0
        }),
        Err(InvestmentChoiceError::NoRecruit(3))
    );
    assert_eq!(draws, 0);
    assert!(run.investments().is_empty());

    let mut run = state();
    let mut route = RouteProgress::default();
    let mut old = route.clone();
    route
        .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
        .unwrap();
    assert!(matches!(
        old.finish_reward_node(&mut run, 0, &mut vec![], |_| 0),
        Err(FinishNodeError::WrongStage(WrongRouteStage {
            actual: RouteStage::Stale,
            ..
        }))
    ));
}

#[test]
fn futures_skip_supply_and_resume_the_original_choice() {
    let mut run = state();
    let mut route = pick(&mut run, 2, [101101, 100101, 100201]);
    for _ in 0..5 {
        assert!(!route.investment_refresh_locked());
        route.advance(&mut run, |_| 0);
        if route.stage() == RouteStage::SupplyChoice {
            route.complete_supply(&mut run, |_| 0).unwrap();
        }
    }
    assert_eq!(route.current().id, "1-9");
    assert!(route.investment_refresh_locked());
    let gold = [InvestmentQuality::Gold; 3];
    assert_eq!(route.investment_requirements().unwrap().qualities, gold);
    assert!(
        route
            .complete_quality_investment(&mut run, [InvestmentQuality::Silver; 3], 0, |_| 0)
            .is_err()
    );
    let entered = route.entered_nodes();
    route
        .complete_quality_investment(&mut run, gold, 0, |_| 0)
        .unwrap();
    assert_eq!(route.entered_nodes(), entered);
    assert!(!route.investment_refresh_locked());
    route.scheduled_choices.push(crate::route::ScheduledChoice {
        due: route.entered_nodes() + 2,
        quality: InvestmentQuality::Gold,
        refreshes: [crate::choice::RefreshBudget::new(0); 3],
    });
    for _ in 0..2 {
        route.advance(&mut run, |_| 0);
    }
    assert!(route.investment_refresh_locked());
    route
        .complete_quality_investment(&mut run, gold, 1, |_| 0)
        .unwrap();
    assert_eq!(route.stage(), RouteStage::InvestmentChoice);
}

#[test]
fn rewards_use_the_visible_supply_and_grant_before_entry() {
    let mut run = state();
    let mut route = pick(&mut run, 2, [100701, 100401, 100501]);
    route.index = 3;
    route.advance(&mut run, |_| 0);
    let options = [0, 1, 2].map(|i| SupplyOption {
        character: run.catalog().character_id(1, i),
        equipment: &[10, 11, 12][i..=i],
    });
    route.take_supply(&mut run, &options, 1, |n| n - 1).unwrap();
    assert_eq!(
        run.items
            .equipment()
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        [11, 12]
    );
    let mut route = pick(&mut run, 10, [100601, 100102, 100301]);
    route.index = 17;
    let balance = run.economy.coins();
    route.advance(&mut run, |_| 0);
    assert_eq!(route.stage(), RouteStage::SupplyChoice);
    assert_eq!(run.economy.coins(), balance + 30);

    let mut route = pick(&mut run, 10, [203501, 100102, 100301]);
    for expected in [&[11, 10, 12][..], &[11, 10, 12], &[11, 12]] {
        route.index = 10;
        route.advance(&mut run, |_| 0);
        let start = run.items.equipment().len();
        assert!(
            route
                .take_supply(&mut run, &[options[0]; 4], 0, |_| panic!())
                .is_err()
        );
        assert!(
            route
                .take_supply(&mut run, &options, 3, |_| panic!())
                .is_err()
        );
        route.take_supply(&mut run, &options, 1, |n| n - 1).unwrap();
        assert!(
            run.items.equipment()[start..]
                .iter()
                .map(|e| e.definition_id)
                .eq(expected.iter().copied())
        );
    }
}

#[test]
fn golden_investment_overrides_prismatic_environment_for_both_bonus_choices() {
    use crate::{environment::QualityRule, route::EnvironmentRoute};

    let mut run = state();
    let mut route = RouteProgress {
        index: 2,
        stage: RouteStage::QualityInvestmentChoice,
        environment: EnvironmentRoute::Quality(QualityRule::Always(InvestmentQuality::Prismatic)),
        ..Default::default()
    };
    let options = [302201, 300101, 300201].map(|id| InvestmentId::from_id(id).unwrap());
    route.take_investment(&mut run, options, 0, |_| 0).unwrap();
    for round in 0..2 {
        assert_eq!(
            route.investment_requirements().unwrap().qualities,
            [InvestmentQuality::Gold; 3]
        );
        route
            .complete_quality_investment(&mut run, [InvestmentQuality::Gold; 3], 0, |_| 0)
            .unwrap();
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Battle), 2);
        if round == 0 {
            for _ in 0..3 {
                route.advance(&mut run, |_| 0);
                if route.stage() == RouteStage::SupplyChoice {
                    route.complete_supply(&mut run, |_| 0).unwrap();
                }
            }
        }
    }
}

#[test]
fn repeated_choices_have_independent_refresh_budgets_and_resume_the_node() {
    let mut run = state();
    let mut route = pick(&mut run, 2, [203201, 100101, 100201]);
    for round in 0..2 {
        assert_eq!(route.stage(), RouteStage::QualityInvestmentChoice);
        let required = route.investment_requirements().unwrap();
        assert_eq!(required.qualities, [InvestmentQuality::Silver; 3]);
        assert_eq!(route.fixed_investment_refreshes(), Some([3; 3]));
        assert!(!route.spend_investment_refresh(3));
        for index in 0..3 {
            assert!(!route.investment_refresh_locked());
            for _ in 0..3 {
                assert!(route.spend_investment_refresh(index));
            }
            assert!(!route.spend_investment_refresh(index));
        }
        assert!(route.investment_refresh_locked());
        let before = route.entered_nodes();
        route
            .complete_quality_investment(&mut run, required.qualities, 0, |_| 0)
            .unwrap();
        assert_eq!(route.entered_nodes(), before);
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Battle), 1);
        if round == 0 {
            for _ in 0..3 {
                route.advance(&mut run, |_| 0);
                if route.stage() == RouteStage::SupplyChoice {
                    route.complete_supply(&mut run, |_| 0).unwrap();
                }
            }
            assert_eq!(route.entered_nodes(), before + 3);
        }
    }
    assert_eq!(route.stage(), RouteStage::NodeEntered);
}

#[test]
fn deferred_principal_and_capped_stats_are_applied_once() {
    let mut run = state();
    run.set_coins(500);
    let mut route = pick(&mut run, 10, [202501, 100102, 100301]);
    assert_eq!(run.economy.coins(), 0);
    for _ in 0..5 {
        route.advance(&mut run, |_| 0);
        if route.stage() == RouteStage::SupplyChoice {
            route.complete_supply(&mut run, |_| 0).unwrap();
        }
    }
    assert_eq!(run.economy.coins(), 570);
    pick(&mut run, 2, [202801, 100101, 100201]);
    pick(&mut run, 2, [203001, 100101, 100201]);
    let stats = crate::route::session::BattleStats {
        peak_power: 500,
        remaining_av: 150,
        ..Default::default()
    };
    assert!(run.required_battle_stats().peak_power);
    assert_eq!(run.effects.stats_rewards(stats).gold, 34);
    run.effects.commit_stats(stats);
    assert!(!run.required_battle_stats().peak_power);
    assert!(run.required_battle_stats().remaining_av);
    assert_eq!(run.effects.stats_rewards(stats).gold, 4);
}

#[test]
fn reward_route_starts_after_valid_battle_and_preserves_boss_and_supply() {
    use crate::{
        Health,
        route::{NodeResult, StartBattleError},
    };
    let mut run = state();
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    pick(&mut run, 2, [302401, 100101, 100201]);
    let mut route = pick(&mut run, 2, [302301, 100101, 100201]);
    run.set_coins(180);
    assert_eq!(route.start_battle(&run), Err(StartBattleError::EmptyFront));
    assert_eq!(route.next_entry().unwrap().kind, NodeKind::Battle);
    crate::tests::place_front(&mut run);
    route.start_battle(&run).unwrap();
    assert_eq!(route.current().kind, NodeKind::Battle);
    let (payout, _) = route
        .finish_combat_node(&mut run, NodeResult::Win, 90., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!((payout.gold.streak_gold, run.health().current), (3, 88));
    assert_eq!(route.current().kind, NodeKind::Reward);
    // 两次构造的常规棱彩选择各加 2，连胜再加 1。
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Reward), 2 + 2 + 1);
    run.set_coins(0);
    route.advance(&mut run, |_| 0);
    assert_eq!(route.stage(), RouteStage::SupplyChoice);
    route.complete_supply(&mut run, |_| 0).unwrap();
    for kind in [
        NodeKind::Reward,
        NodeKind::Reward,
        NodeKind::Reward,
        NodeKind::Boss,
        NodeKind::Reward,
    ] {
        assert_eq!(route.current().kind, kind);
        route.advance(&mut run, |_| 0);
    }
}

#[test]
fn endorsement_finishes_the_choice_before_dealing_and_only_replaces_new_rewards() {
    use crate::{
        Position,
        items::EquipmentBoxKind,
        route::{
            NodeResult,
            session::{Action, ActionError, Decision, MatchSession},
        },
    };
    let mut run = investment_run();
    let old = run.add_equipment(350202);
    let route = RouteProgress {
        index: 1,
        entered_nodes: 2,
        ..Default::default()
    };
    let mut game = MatchSession::new(run, route).unwrap();
    let battle = game.start_battle(|| 1).unwrap();
    game.finish_battle(battle.id, NodeResult::Win, 100., &mut vec![], |_| panic!())
        .unwrap();
    let mut game = game.into_decisions(|_| panic!());
    let options = [331401, 300101, 300201].map(|id| InvestmentId::from_id(id).unwrap());
    game.step(
        game.decision().0,
        Action::Offer(Offer::Investments {
            options,
            refreshes: 0,
        }),
        |_| panic!(),
    )
    .unwrap();
    game.step(game.decision().0, Action::Choose(0), |_| 0)
        .unwrap();
    let step = game.decision().0;
    let view = Decision::Endorsement {
        options: [35030104, 35030203, 35030204],
    };
    assert_eq!(game.decision(), (step, view));
    assert_eq!(game.session().route().entered_nodes(), 3);
    assert!(
        game.session()
            .run()
            .shop
            .offers()
            .iter()
            .all(Option::is_none)
    );
    assert_eq!(
        game.step(step, Action::Choose(3), |_| panic!())
            .unwrap_err(),
        ActionError::InvalidChoice
    );
    assert_eq!(game.decision(), (step, view));
    game.step(step, Action::Choose(1), |_| 0).unwrap();
    assert_eq!(game.decision().1, Decision::Preparation);
    assert_eq!(game.session().route().entered_nodes(), 3);
    let mut run = game.session().run().clone();
    assert!(run.shop.offers().iter().all(Option::is_some));
    assert_eq!(run.items.equipment()[0].instance_id, old);
    assert_eq!(run.items.equipment()[0].definition_id, 350202);
    run.grant_equipment(350202);
    run.grant_reward_box(EquipmentBoxKind::Basic);
    let pos = Position::Bench(0);
    assert_eq!(run.view_equipment_box(pos, |_| 0).unwrap()[2], 350203);
    run.open_equipment_box(pos, 2).unwrap();
    assert_eq!(run.items.equipment().len(), 4);
    assert!(
        run.items.equipment()[1..]
            .iter()
            .all(|item| item.definition_id == 35030203)
    );
}
