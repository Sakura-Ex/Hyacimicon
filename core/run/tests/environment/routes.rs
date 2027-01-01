use super::*;
use run_core::{
    Health,
    items::{CrystalDrop, CrystalQuality, CrystalReward},
    route::{
        NodeKind, ROUTE, RouteChange, StartBattleError, TakeSupplyError, WrongRouteStage,
        session::Offer,
    },
};

fn reach(game: &mut MatchSession, id: &str) {
    while game.route().current().id != id {
        advance(game);
    }
}

#[test]
fn all_three_extra_supplies_wait_before_the_corresponding_boss() {
    let mut game = start(107, &Default::default());
    for (regular, reward, boss, entered) in [
        ("1-5", "1-8", "1-9", 7),
        ("2-3", "2-6", "2-7", 13),
        ("3-3", "3-6", "3-7", 19),
    ] {
        reach(&mut game, regular);
        assert_eq!(game.route().stage(), RouteStage::SupplyChoice);
        reach(&mut game, reward);
        game.preparation().unwrap().set_shop_locked(true);
        let offers = game.run().shop().offers().to_vec();
        let battle = game.start_battle(|| 42).unwrap();
        let (_, change) = game
            .finish_battle(
                battle.id,
                NodeResult::Win,
                100.0,
                &mut vec![],
                |_| unreachable!(),
            )
            .unwrap();
        let node = game.route().current();
        assert_eq!((node.id, node.kind), (boss, NodeKind::Supply));
        assert_eq!(
            change,
            RouteChange::ChoiceRequired {
                node,
                stage: RouteStage::SupplyChoice
            }
        );
        assert_eq!(game.route().entered_nodes(), entered);
        assert!(game.run().shop().locked());
        assert_eq!(
            game.start_battle(|| unreachable!()),
            Err(StartBattleError::WrongStage(WrongRouteStage {
                expected: RouteStage::NodeEntered,
                actual: RouteStage::SupplyChoice,
            }))
        );

        let choice = SupplyOption {
            character: game.run().catalog().character_id(1, 2),
            equipment: &[17],
        };
        let items = game.run().items().equipment().len();
        let change = game.take_supply(&[choice], 0, |_| unreachable!()).unwrap();
        assert_eq!(change, RouteChange::Entered(game.route().current()));
        assert_eq!(game.route().current().id, boss);
        assert_eq!(game.route().current().kind, NodeKind::Boss);
        assert_eq!(game.route().entered_nodes(), entered + 1);
        assert!(!game.run().shop().locked());
        assert_eq!(game.run().shop().offers(), offers);
        assert!(matches!(
            game.take_supply(&[choice], 0, |_| unreachable!()),
            Err(TakeSupplyError::WrongStage(_))
        ));
        assert_eq!(game.run().items().equipment().len(), items + 1);

        let first = game.start_battle(|| 43).unwrap();
        game.leave_battle().unwrap();
        let last = game.reenter_battle(|| 44).unwrap();
        assert_eq!(
            game.finish_battle(
                first.id,
                NodeResult::Win,
                100.0,
                &mut vec![],
                |_| unreachable!()
            ),
            Err(FinishNodeError::StaleAttempt)
        );
        game.finish_battle(last.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
    }
    assert_eq!(game.route().stage(), RouteStage::Finished);
    assert_eq!(game.route().entered_nodes(), 20);
}

#[test]
fn completing_an_external_grant_enters_the_final_boss_and_invalidates_the_old_step() {
    let mut game = start(107, &Default::default());
    reach(&mut game, "3-7");
    let mut route = game.route().clone();
    let mut stale = route.clone();
    let mut run = game.run().clone();
    run.add_equipment(19);
    let items = run.items().equipment().to_vec();
    let change = route.complete_supply(&mut run, |_| 0).unwrap();
    assert_eq!(change, RouteChange::Entered(route.current()));
    assert_eq!(route.current().kind, NodeKind::Boss);
    assert_eq!(route.entered_nodes(), 20);
    let option = SupplyOption {
        character: run.catalog().character_id(1, 2),
        equipment: &[19],
    };
    let error = WrongRouteStage {
        expected: RouteStage::SupplyChoice,
        actual: RouteStage::Stale,
    };
    assert_eq!(
        stale.complete_supply(&mut run, |_| unreachable!()),
        Err(error)
    );
    assert_eq!(
        stale.take_supply(&mut run, &[option], 0, |_| unreachable!()),
        Err(TakeSupplyError::WrongStage(error))
    );
    assert_eq!(run.items().equipment(), items);
    let mut game = MatchSession::new(run, route).unwrap();
    advance(&mut game);
    assert_eq!(game.route().stage(), RouteStage::Finished);
}

#[test]
fn invalid_supply_options_preserve_the_choice_stock_and_items_for_retry() {
    let other =
        CharacterCatalog::new([7, 0, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let unknown = other.character_id(1, 6);
    let mut game = start(107, &Default::default());
    for id in ["1-5", "1-9"] {
        reach(&mut game, id);
        let before = game.route().clone();
        let bench = game.run().board().bench().to_vec();
        let offers = game.run().shop().offers().to_vec();
        let items = game.run().items().equipment().len();
        let character = game.run().catalog().character_id(1, 2);
        let stock = game.run().card_pool().unwrap().remaining(character);
        let invalid = SupplyOption {
            character: unknown,
            equipment: &[21],
        };
        assert_eq!(
            game.take_supply(&[invalid], 1, |_| unreachable!()),
            Err(TakeSupplyError::InvalidChoice)
        );
        assert_eq!(
            game.take_supply(&[invalid], 0, |_| unreachable!()),
            Err(TakeSupplyError::UnknownCharacter(unknown))
        );
        assert_eq!(*game.route(), before);
        assert_eq!(game.run().board().bench(), bench);
        assert_eq!(game.run().shop().offers(), offers);
        assert_eq!(game.run().items().equipment().len(), items);
        assert_eq!(game.run().card_pool().unwrap().remaining(character), stock);
        game.take_supply(
            &[SupplyOption {
                character,
                ..invalid
            }],
            0,
            |_| 0,
        )
        .unwrap();
        assert_eq!(game.run().items().equipment().len(), items + 1);
    }
}

#[test]
fn only_third_plane_battles_change_and_the_second_node_keeps_its_investment() {
    let mut game = start(117, &Default::default());
    for mut expected in ROUTE {
        if matches!(expected.id, "3-1" | "3-2" | "3-4") {
            expected.kind = NodeKind::Encounter;
        }
        assert_eq!(game.route().current(), expected);
        if expected.investment_on_entry {
            assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
            let change = game.complete_investment(|_| 0).unwrap();
            assert_eq!(change, RouteChange::Entered(expected));
            assert_eq!(game.route().current(), expected);
        }
        if expected.id == "3-2" {
            assert_eq!(game.route().entered_nodes(), 16);
        }
        advance(&mut game);
    }
    assert_eq!(game.route().stage(), RouteStage::Finished);
    assert_eq!(game.route().entered_nodes(), 20);
}

#[test]
fn encounter_loss_uses_final_progress_and_the_choice_reports_the_converted_node() {
    for (portal, progress, loss) in [
        (138, 20.0, 31),
        (117, 20.0, 62),
        (117, 24.99, 60),
        (117, 25.0, 30),
    ] {
        let mut game = start(portal, &Default::default());
        reach(&mut game, "3-1");
        let hp = game.run().health().current;
        let old = game.start_battle(|| 15).unwrap();
        let retry = game.restart_battle().unwrap();
        assert_eq!(
            game.finish_battle(
                old.id,
                NodeResult::Loss,
                0.0,
                &mut vec![],
                |_| unreachable!()
            ),
            Err(FinishNodeError::StaleAttempt)
        );
        assert_eq!(game.run().health().current, hp);
        let (_, change) = game
            .finish_battle(
                retry.id,
                NodeResult::Loss,
                progress,
                &mut vec![],
                |_| unreachable!(),
            )
            .unwrap();
        assert_eq!(game.run().health().current, hp - loss);
        let node = game.route().current();
        assert_eq!(node.id, "3-2");
        assert!(node.investment_on_entry);
        assert_eq!(
            change,
            RouteChange::ChoiceRequired {
                node,
                stage: RouteStage::InvestmentChoice
            }
        );
        assert_eq!(game.route().entered_nodes(), 16);
        assert!(game.start_battle(|| unreachable!()).is_err());
    }
}

#[test]
fn lethal_encounter_settles_only_the_current_battle_without_dealing_again() {
    let mut game = start(117, &Default::default());
    reach(&mut game, "3-4");
    game.preparation().unwrap().set_health(Health {
        current: 62,
        maximum: 80,
    });
    let offers = game.run().shop().offers().to_vec();
    let coins = game.run().economy().coins();
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: [CrystalReward::Coins(3)].into(),
    }];
    let battle = game.start_battle(|| 3).unwrap();
    let (payout, change) = game
        .finish_battle(
            battle.id,
            NodeResult::Loss,
            20.0,
            &mut drops,
            |_| unreachable!(),
        )
        .unwrap();
    assert_eq!(change, RouteChange::Finished);
    assert_eq!(game.run().health().current, 0);
    assert_eq!(game.route().entered_nodes(), 17);
    assert_eq!(game.route().current().id, "3-4");
    assert_eq!(game.run().shop().offers(), offers);
    assert_eq!(game.run().economy().coins(), coins + payout.gold.total());
    assert!(drops.is_empty());
    assert_eq!(game.run().crystals().pending().len(), 1);
}

#[test]
fn supply_must_have_two_items_before_any_reward_can_be_taken() {
    use run_core::route::TakeSupplyError;
    let mut game = start(108, &Default::default());
    assert_eq!(game.route().required_supply_equipment(), Some(2));
    for next in ["1-6", "2-4", "3-4"] {
        while game.route().stage() != RouteStage::SupplyChoice {
            advance(&mut game);
        }
        let character = game.run().catalog().character_id(1, 2);
        let before = game.run().card_pool().unwrap().remaining(character);
        let items = game.run().items().equipment().len();
        for equipment in [&[][..], &[1], &[1, 2, 3]] {
            let option = SupplyOption {
                character,
                equipment,
            };
            assert_eq!(
                game.take_supply(&[option], 0, |_| unreachable!()),
                Err(TakeSupplyError::InvalidEquipmentCount {
                    index: 0,
                    expected: 2,
                    actual: equipment.len()
                })
            );
            assert_eq!(game.run().card_pool().unwrap().remaining(character), before);
            assert_eq!(game.run().items().equipment().len(), items);
            assert_eq!(game.route().stage(), RouteStage::SupplyChoice);
        }
        let chosen = SupplyOption {
            character,
            equipment: &[16, 32],
        };
        let malformed = SupplyOption {
            character,
            equipment: &[11],
        };
        assert_eq!(
            game.take_supply(&[chosen, malformed], 0, |_| unreachable!()),
            Err(TakeSupplyError::InvalidEquipmentCount {
                index: 1,
                expected: 2,
                actual: 1
            })
        );
        assert_eq!(game.run().items().equipment().len(), items);
        assert_eq!(game.run().card_pool().unwrap().remaining(character), before);
        let other = SupplyOption {
            character,
            equipment: &[71, 72],
        };
        game.take_supply(&[other, chosen], 1, |_| 0).unwrap();
        assert_eq!(game.route().current().id, next);
        assert_eq!(game.run().items().equipment().len(), items + 2);
        assert_eq!(game.run().items().equipment()[items].definition_id, 16);
        assert_eq!(game.run().items().equipment()[items + 1].definition_id, 32);
    }
}

#[test]
fn extra_strategy_follows_reward_entry_and_precedes_the_tea_break() {
    let mut game = start(122, &Default::default());
    let mut choices = vec![];
    while game.route().stage() != RouteStage::Finished {
        if game.route().stage() == RouteStage::InvestmentChoice {
            choices.push(game.route().current().id);
            if game.route().current().id == "2-6" {
                assert_eq!(game.route().entered_nodes(), 13);
                assert!(game.start_battle(|| unreachable!()).is_err());
                assert!(
                    game.claim_tea_break(&mut vec![], |_| unreachable!())
                        .is_err()
                );
                game.complete_investment(|_| 0).unwrap();
                assert_eq!(game.route().entered_nodes(), 13);
                assert_eq!(
                    game.route().current().kind,
                    run_core::route::NodeKind::Reward
                );
                assert!(game.complete_investment(|_| unreachable!()).is_err());
                assert_eq!(game.run().environment().map(|env| env.id), Some(id(122)));
                game.claim_tea_break(&mut vec![], |_| 0).unwrap();
                assert_eq!(game.route().current().id, "2-7");
                continue;
            }
        }
        advance(&mut game);
    }
    assert_eq!(choices, ["1-3", "2-2", "2-6", "3-2"]);
    assert_eq!(game.route().entered_nodes(), 20);
}

#[test]
fn strategy_master_offers_a_fourth_choice_before_the_last_encounter() {
    use run_core::{
        environment::InvestmentQuality::{Gold, Prismatic, Silver},
        route::{
            InvestmentId,
            session::{Action, Decision},
        },
    };
    let mut game = start(147, &Default::default());
    for count in 1..=3 {
        while game.route().stage() != RouteStage::InvestmentGrant {
            advance(&mut game);
        }
        game.complete_counted_investment(count, |_| 0).unwrap();
    }
    while game.route().current().id != "3-5" {
        advance(&mut game);
    }
    let mut game = game.into_decisions(|_| 0);
    let (ticket, decision) = game.decision();
    assert!(matches!(
        decision,
        Decision::NeedInvestments {
            plane: 3,
            fixed_refreshes: None,
            ..
        }
    ));
    let before = game.session().run().economy().coins();

    for quality in [Silver, Gold, Prismatic] {
        let offers = game.draw_investments(quality, |_| 1, |_| 0).unwrap();
        assert_eq!(offers.map(InvestmentId::quality), [quality; 3]);
    }
    let target = InvestmentId::from_id(100301).unwrap();
    let options = game.draw_investments(Silver, |_| 1, |_| 0).unwrap();
    let chosen = options.iter().position(|&id| id == target).unwrap();
    game.step(
        ticket,
        Action::Offer(Offer::InvestmentSlots {
            options,
            base_refreshes_per_slot: 1,
        }),
        |_| panic!(),
    )
    .unwrap();
    assert_eq!(game.session().run().economy().coins(), before);
    game.step(game.decision().0, Action::Choose(chosen), |_| 0)
        .unwrap();
    assert_eq!(game.session().run().economy().coins(), before + 8);
    assert_eq!(game.session().route().current().kind, NodeKind::Encounter);
    assert_eq!(game.decision().1, Decision::Preparation);
}

#[test]
fn strategy_master_uses_supplied_holdings_and_requires_an_extra_grant_at_three_five() {
    let mut ordinary = start(122, &Default::default());
    advance(&mut ordinary);
    advance(&mut ordinary);
    assert!(
        ordinary
            .complete_counted_investment(1, |_| unreachable!())
            .is_err()
    );

    let mut game = start(147, &Default::default());
    let mut counts = [0, 3, 2, 5].into_iter();
    let mut nodes = vec![];
    while game.route().stage() != RouteStage::Finished {
        if game.route().stage() != RouteStage::InvestmentGrant {
            advance(&mut game);
            continue;
        }
        let current = game.route().current();
        nodes.push(current.id);
        assert!(current.investment_on_entry);
        let before = game.route().clone();
        let coins = game.run().economy().coins();
        assert_eq!(game.route().investment_requirements(), None);
        if current.id == "3-5" {
            assert_eq!(current.kind, NodeKind::Encounter);
        }
        assert!(game.complete_investment(|_| unreachable!()).is_err());
        assert!(game.start_battle(|| unreachable!()).is_err());
        let count = counts.next().unwrap();
        game.complete_counted_investment(count, |_| 0).unwrap();
        assert_eq!(game.run().economy().coins(), coins + 2 * count);
        assert_eq!(game.route().current(), current);
        assert_eq!(game.route().entered_nodes(), before.entered_nodes());
        assert!(
            game.complete_counted_investment(count, |_| unreachable!())
                .is_err()
        );
        let mut stale = before;
        let mut run = game.run().clone();
        assert!(matches!(
            stale.complete_counted_investment(&mut run, count, |_| unreachable!()),
            Err(run_core::route::WrongRouteStage {
                actual: RouteStage::Stale,
                ..
            })
        ));
        assert_eq!(run.economy().coins(), coins + 2 * count);
    }
    assert_eq!(nodes, ["1-3", "2-2", "3-2", "3-5"]);
    assert_eq!(game.route().entered_nodes(), 20);
}
