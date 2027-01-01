//! 通过公开接口回放同一局的各类选择。战果、账号权限、候选权重和光环数值都是确定的测试输入。
use super::*;
use run_core::route::session::{Offer, Reroll};
use run_core::{
    effect::EffectSource,
    environment::InvestmentQuality::{Gold, Prismatic, Silver},
    route::{
        InvestmentId, NodeKind, ROUTE,
        session::{
            Action, ActionResult, BattleReport, Decision, DecisionSession, EncounterPool,
            MemberBonuses,
        },
    },
    spotlight::{SpotlightMode, SpotlightOption, SpotlightRules},
};

fn step(game: &mut DecisionSession, action: Action<'_>) -> ActionResult {
    game.step(game.decision().0, action, |_| 0).unwrap()
}

fn session() -> DecisionSession {
    let mut start = opening();
    std::sync::Arc::get_mut(&mut start.catalog)
        .unwrap()
        .bind_s2_roles(&[100402, 111202, 120402, 110502, 121102, 120302])
        .unwrap();
    let mut environment = EnvironmentSelection::new(91, 2, [135, 101, 102]).unwrap();
    let (mut run, route) = environment
        .choose(action(0, 0), &start, &box_inputs(), |_| 0)
        .unwrap();
    assert!(run.enable_spotlights(SpotlightRules {
        extended_discount: false,
        reselection: false,
        great_victory: true,
    }));
    MatchSession::new(run, route).unwrap().into_decisions(|_| 0)
}

fn investment(game: &mut DecisionSession, plane: u8) {
    let chosen = [100101, 100102, 100301][usize::from(plane - 1)];
    let options = game
        .draw_investments(
            Gold,
            |id| usize::from(id.quality() != Silver || id.id() == chosen),
            |_| 0,
        )
        .unwrap();
    assert_eq!(
        options.map(InvestmentId::quality),
        [Silver, Gold, Prismatic]
    );
    step(
        game,
        Action::Offer(Offer::InvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        }),
    );
    let next = game.draw_investment_replacement(1, |_| 1, |_| 0).unwrap();
    step(
        game,
        Action::Reroll(Reroll::InvestmentSlot {
            index: 1,
            replacement: next,
        }),
    );
    step(game, Action::ReturnToPreparation);
    step(game, Action::ReturnToSelection);
    assert_eq!(
        game.decision().1,
        Decision::InvestmentSlots {
            options: [options[0], next, options[2]],
            refreshes: [3, 2, 3]
        }
    );
    step(game, Action::Choose(0));
    assert_eq!(
        game.session().run().investments().last().unwrap().id(),
        chosen
    );
}

fn supply(game: &mut DecisionSession) {
    let group = |i| SupplyOption {
        character: game.session().run().catalog().character_id(1, i),
        equipment: &[11],
    };
    let options = [group(2), group(0), group(1)];
    let next = [
        group(1),
        group(0),
        SupplyOption {
            equipment: &[12],
            ..group(2)
        },
    ];
    step(
        game,
        Action::Offer(Offer::Supply {
            options: &options,
            refreshable: true,
        }),
    );
    step(game, Action::Reroll(Reroll::Supply(&next)));
    step(game, Action::Choose(2));
}

fn spotlight(game: &mut DecisionSession, plane: u8) {
    let target = game.session().run().board().field()[0].unwrap();
    let option = |offset| SpotlightOption {
        id: u32::from(plane) * 10 + offset,
        difficulty: plane,
        bonuses: MemberBonuses {
            speed: u16::from(plane) * 5,
            ..Default::default()
        },
    };
    let mode = SpotlightMode::Boss;
    let pool = [0, 1, 2].map(|i| (option(i), 1));
    let options = game.draw_spotlights(mode, pool, |_| 0).unwrap();
    step(game, Action::Offer(Offer::Spotlights { mode, options }));
    let before = game.session().run().economy().coins();
    let replacement = game.draw_spotlight_replacement(0, pool, |n| n - 1).unwrap();
    step(
        game,
        Action::Reroll(Reroll::Spotlight {
            index: 0,
            replacement,
        }),
    );
    step(
        game,
        Action::ChooseSpotlight {
            index: 0,
            unit: target,
        },
    );
    assert_eq!(game.session().run().economy().coins(), before - 1);
}

fn at_node(game: &mut MatchSession, id: &str) {
    while game.route().current().id != id || game.route().stage() != RouteStage::NodeEntered {
        advance(game);
    }
}
#[test]
fn truce_waits_for_early_spotlight_before_skipping_and_keeps_the_charge() {
    let mut game = start(149, &EnvironmentInputs::default());
    at_node(&mut game, "1-6");
    let mut decisions = game.into_decisions(|_| 0);
    spotlight(&mut decisions, 1);
    game = decisions.session().clone();
    while game.route().current().id != "2-2" {
        advance(&mut game);
    }
    game.take_investment(
        [151301, 100102, 100301].map(|id| InvestmentId::from_id(id).unwrap()),
        0,
        |_| 0,
    )
    .unwrap();
    assert!(game.can_skip_battle());
    game.skip_battle(|_| 0).unwrap();
    at_node(&mut game, "2-4");
    assert!(game.can_offer_spotlights(SpotlightMode::Boss));
    assert!(!game.can_skip_battle());
    let mut d = game.into_decisions(|_| 0);
    let id = d.decision().0;
    for action in [Action::SkipBattle, Action::Start { seed: 5 }] {
        assert!(matches!(
            d.step(id, action, |_| panic!("rejected action drew randomness")),
            Err(run_core::route::session::ActionError::Start(
                run_core::route::StartBattleError::MissingSpotlight
            ))
        ));
        assert_eq!(d.decision().0, id);
        assert_eq!(d.session().run().effects().remaining_battle_skips(), 1);
    }
    spotlight(&mut d, 2);
    assert!(d.session().can_skip_battle());
    step(&mut d, Action::SkipBattle);
    assert_eq!(d.session().run().effects().remaining_battle_skips(), 0);
    let mut game = d.session().clone();
    at_node(&mut game, "2-7");
    assert!(!game.can_offer_spotlights(SpotlightMode::Boss));
    assert_eq!(game.run().spotlights().owned().count(), 2);
    game.start_battle(|| 1).unwrap();
}

#[test]
fn early_spotlights_move_both_choices_and_leave_bosses_clear() {
    for portal in [149, 113] {
        let mut game = start(
            portal,
            &EnvironmentInputs {
                blue_ocean_result: Some(149),
                ..Default::default()
            },
        );
        for (plane, due, boss) in [(1, "1-6", "1-9"), (2, "2-4", "2-7")] {
            at_node(&mut game, due);
            assert!(game.can_offer_spotlights(SpotlightMode::Boss));
            assert!(matches!(
                game.start_battle(|| panic!()),
                Err(run_core::route::StartBattleError::MissingSpotlight)
            ));
            let mut decisions = game.into_decisions(|_| 0);
            spotlight(&mut decisions, plane);
            game = decisions.session().clone();
            assert!(!game.can_offer_spotlights(SpotlightMode::Boss));
            at_node(&mut game, boss);
            assert!(!game.can_offer_spotlights(SpotlightMode::Boss));
            advance(&mut game);
        }
        assert_eq!(game.run().spotlights().history().len(), 2);
    }
}
#[test]
fn purchase_gives_six_free_refreshes_each_round_including_reselection() {
    let mut game = start(151, &Default::default());
    game.preparation()
        .unwrap()
        .enable_spotlights(SpotlightRules {
            reselection: true,
            great_victory: true,
            ..Default::default()
        });
    at_node(&mut game, "1-9");
    let mut game = game.into_decisions(|_| 0);
    let option = |id| SpotlightOption {
        id,
        difficulty: 1,
        bonuses: Default::default(),
    };
    let offer = |mode| {
        Action::Offer(Offer::Spotlights {
            mode,
            options: [option(1), option(2)],
        })
    };
    let refresh = |id| {
        Action::Reroll(Reroll::Spotlight {
            index: 0,
            replacement: option(id),
        })
    };
    step(&mut game, offer(SpotlightMode::Boss));
    let unit = game.session().run().board().field()[0].unwrap();
    let coins = game.session().run().economy().coins();
    assert!(
        game.step(game.decision().0, refresh(2), |_| panic!())
            .is_err()
    );
    let check_round = |game: &mut DecisionSession| {
        let before = game.session().run().economy().coins();
        for used in 0..9 {
            assert!(
                matches!(game.decision().1,Decision::Spotlights{price,used:shown,..} if shown==used && price==u32::from(used>=6))
            );
            step(
                game,
                Action::Reroll(Reroll::Spotlight {
                    index: (used % 2) as usize,
                    replacement: option(used + 3),
                }),
            );
        }
        assert_eq!(game.session().run().economy().coins(), before - 3);
    };
    assert_eq!(game.session().run().economy().coins(), coins);
    check_round(&mut game);
    step(&mut game, Action::ChooseSpotlight { index: 0, unit });
    let handle = game.session().run().spotlights().history()[0].handle;
    let mut session = game.session().clone();
    at_node(&mut session, "2-1");
    let mut game = session.into_decisions(|_| 0);
    step(&mut game, offer(SpotlightMode::Reselect(handle)));
    check_round(&mut game);
    step(&mut game, Action::CancelSpotlightReselection);
    let mut session = game.session().clone();
    at_node(&mut session, "2-7");
    let mut game = session.into_decisions(|_| 0);
    step(&mut game, offer(SpotlightMode::Boss));
    check_round(&mut game);
}

#[test]
fn mixed_investments_supply_encounters_and_spotlights_share_one_three_plane_run() {
    let mut game = session();
    let mut speed = 0;
    let mut difficulty = 0;
    for node in ROUTE {
        assert_eq!(game.session().route().current().id, node.id);
        let plane = game.session().route().plane();
        if node.investment_on_entry {
            assert!(
                matches!(game.decision().1, Decision::NeedInvestments {plane: current, ..} if current == plane)
            );
            investment(&mut game, plane);
        }
        if node.kind == NodeKind::Supply {
            supply(&mut game);
            continue;
        }
        if node.kind == NodeKind::Boss && plane <= 2 {
            spotlight(&mut game, plane);
            speed = u16::from(plane) * 5;
            difficulty += i16::from(plane);
        }
        let seed = u64::from(plane);
        let start = if node.kind == NodeKind::Encounter {
            step(
                &mut game,
                Action::Offer(Offer::Encounters {
                    options: [1, 3],
                    pool: EncounterPool::Standard,
                    refreshable: true,
                }),
            );
            step(&mut game, Action::Reroll(Reroll::Encounters([2, 3])));
            Action::ChooseEncounter { index: 1, seed }
        } else {
            Action::Start { seed }
        };
        let ActionResult::Battle(battle) = step(&mut game, start) else {
            panic!()
        };
        assert_eq!(
            battle.encounter_difficulty,
            (node.kind == NodeKind::Encounter).then_some(3)
        );
        let branch = if node.kind == NodeKind::Encounter {
            20
        } else {
            0
        };
        assert_eq!(battle.enemy_difficulty_delta, difficulty + branch);
        let roster = game.session().battle_roster(battle.id).unwrap();
        assert_eq!(roster.members[0].investment.speed, speed);
        assert_eq!(roster.members[1].investment.speed, 0);
        step(
            &mut game,
            Action::Finish {
                attempt: battle.id,
                result: NodeResult::Win,
                progress: 100.0,
                report: BattleReport::default(),
                drops: &mut vec![],
            },
        );
    }
    assert_eq!(game.decision().1, Decision::Finished);
    let run = game.session().run();
    assert_eq!(
        run.investments()
            .iter()
            .copied()
            .map(InvestmentId::id)
            .collect::<Vec<_>>(),
        [100101, 100102, 100301]
    );
    assert_eq!(run.spotlights().history().len(), 2);
    assert_eq!(
        run.effects()
            .records()
            .filter(|r| r.active && matches!(r.source, EffectSource::Spotlight(_)))
            .count(),
        1
    );
    assert_eq!(
        run.items()
            .equipment()
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        [12; 3]
    );
    assert_eq!(game.session().route().entered_nodes(), 20);
}
