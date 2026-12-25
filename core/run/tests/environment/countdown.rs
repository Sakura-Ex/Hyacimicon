use super::*;
use run_core::{CrystalQuality, EquipmentBoxKind};

fn cipher_before_boss(portal: u32, gift: u32) -> MatchSession {
    let mut setup = opening();
    std::sync::Arc::get_mut(&mut setup.catalog)
        .unwrap()
        .bind_s2_roles(&[100402, 111202, 120402, 110502, 121102, 140602])
        .unwrap();
    setup.lineup[2] = (setup.catalog.character_id(3, 0), Position::Field(4));
    setup.lineup[3] = (setup.catalog.character_id(1, 2), Position::Bench(0));
    let mut inputs = EnvironmentInputs::default();
    if gift > 0 {
        inputs.gift_contents = Some([run_core::CrystalReward::Coins(gift)].into());
    }
    let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(action(0, 0), &setup, &inputs, |_| 0)
        .unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    while game.route().current().id != "1-7" {
        advance(&mut game);
    }
    let fight = game.start_battle(|| 57).unwrap();
    game.finish_battle(fight.id, NodeResult::Win, 99., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.route().current().id, "1-8");
    let income = game
        .run()
        .preview_node(
            run_core::CompletedNode::Reward(game.route().current()),
            u32::MAX,
        )
        .gold
        .total();
    game.preparation()
        .unwrap()
        .set_coins(u32::MAX - income - gift);
    game
}

#[test]
fn cipher_checks_new_charge_before_consuming_the_attempt_or_gift() {
    for (portal, gift, error) in [
        (105, 0, FinishNodeError::BalanceOverflow),
        (134, 50, FinishNodeError::GiftBalanceOverflow),
    ] {
        let mut game = cipher_before_boss(portal, gift);
        let balance = game.run().coins();
        let wait = game.run().gift_wait();
        let fight = game.start_battle(|| 58).unwrap();
        let route = game.route().clone();
        let mut drops = vec![run_core::CrystalDrop {
            quality: CrystalQuality::Blue,
            contents: [run_core::CrystalReward::Coins(1)].into(),
        }];
        let counters = run_core::session::BattleCounters {
            cipher_coins: 15,
            ..Default::default()
        };
        assert_eq!(
            game.finish_battle_with_counters(
                fight.id,
                NodeResult::Win,
                100.,
                counters,
                &mut drops,
                |_| unreachable!()
            ),
            Err(error)
        );
        assert_eq!(*game.route(), route);
        assert_eq!(game.run().coins(), balance);
        assert_eq!(game.run().cipher_coins(), 0);
        assert_eq!(game.run().gift_wait(), wait);
        assert_eq!(drops.len(), 1);
        game.finish_battle(fight.id, NodeResult::Win, 100., &mut drops, |_| 0)
            .unwrap();
        assert_eq!(game.route().current().id, "1-9");
        assert_eq!(game.run().coins(), u32::MAX);
        assert_eq!(game.run().gift_wait(), wait.map(|_| 0));
        assert!(drops.is_empty());
    }
}

#[test]
fn cipher_checks_extra_supply_before_grant_and_pays_once_on_entry() {
    let mut game = cipher_before_boss(107, 0);
    let fight = game.start_battle(|| 58).unwrap();
    let counters = run_core::session::BattleCounters {
        cipher_coins: 15,
        ..Default::default()
    };
    game.finish_battle_with_counters(
        fight.id,
        NodeResult::Win,
        100.,
        counters,
        &mut vec![],
        |_| 0,
    )
    .unwrap();
    assert_eq!(game.route().stage(), RouteStage::SupplyChoice);
    assert_eq!(game.run().coins(), u32::MAX);
    let mut run = game.run().clone();
    let mut route = game.route().clone();
    let options = [SupplyOption {
        character: run.catalog().character_id(2, 0),
        equipment: &[19],
    }];
    assert_eq!(
        route.take_supply(&mut run, &options, 0, |_| unreachable!()),
        Err(run_core::TakeSupplyError::BalanceOverflow)
    );
    assert_eq!(
        route
            .complete_supply(&mut run, |_| unreachable!())
            .unwrap_err()
            .actual,
        RouteStage::BalanceOverflow
    );
    assert_eq!(&route, game.route());
    assert_eq!(run.bench(), game.run().bench());
    assert_eq!(run.equipment(), game.run().equipment());
    assert_eq!(run.coins(), u32::MAX);
    run.set_coins(u32::MAX - 1);
    route.take_supply(&mut run, &options, 0, |_| 0).unwrap();
    assert_eq!(route.current().kind, run_core::route::NodeKind::Boss);
    assert_eq!(run.coins(), u32::MAX);
}

fn hero_game() -> MatchSession {
    let start = StandardOpening {
        catalog: CharacterCatalog::new(
            [3, 2, 1, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]),
        )
        .into(),
        ..opening()
    };
    let mut inputs = EnvironmentInputs::default();
    let mut selection = EnvironmentSelection::new(91, 2, [133, 101, 102]).unwrap();
    assert_eq!(
        selection
            .choose(action(0, 0), &start, &inputs, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::MissingHero
    );
    let wrong = start.catalog.character_id(4, 0);
    inputs.hero = Some(wrong);
    assert_eq!(
        selection
            .choose(action(0, 0), &start, &inputs, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::InvalidHero(wrong)
    );
    inputs.hero = Some(start.catalog.character_id(5, 0));
    let (run, route) = selection
        .choose(action(0, 0), &start, &inputs, |_| 0)
        .unwrap();
    MatchSession::new(run, route).unwrap()
}

#[test]
fn hero_wait_counts_only_completed_nodes_and_perfect_wins_not_retries() {
    use run_core::PositionError::WaitingForDebut;
    let mut game = hero_game();
    let hero = game.run().bench()[1].unwrap().unit().unwrap();
    let character = game.run().unit(hero).character;
    assert_eq!(game.run().unit(hero).stars, 2);
    assert_eq!(game.run().card_pool().unwrap().remaining(character), 6);
    assert_eq!(game.run().hero_wait(), Some((hero, 19)));
    assert_eq!(
        game.reposition(Position::Bench(1), Position::Field(0)),
        Err(WaitingForDebut)
    );
    let stale = game.start_battle(|| 11).unwrap();
    let retry = game.restart_battle().unwrap();
    assert_eq!(
        game.finish_battle(
            stale.id,
            NodeResult::Win,
            100.,
            &mut vec![],
            |_| unreachable!()
        ),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(
        game.finish_battle(
            retry.id,
            NodeResult::Win,
            f64::NAN,
            &mut vec![],
            |_| unreachable!()
        ),
        Err(FinishNodeError::InvalidProgress)
    );
    assert_eq!(game.run().hero_wait(), Some((hero, 19)));
    game.finish_battle(retry.id, NodeResult::Loss, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().hero_wait(), Some((hero, 18)));
    let next = game.start_battle(|| 15).unwrap();
    game.finish_battle(next.id, NodeResult::Win, 99.99, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().hero_wait(), Some((hero, 17)));
    assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
    advance(&mut game);
    assert_eq!(game.run().hero_wait(), Some((hero, 17)));
    let mut left = 17_u8;
    while left > 0 {
        if game.route().stage() == RouteStage::NodeEntered {
            assert_eq!(
                game.reposition(Position::Bench(1), Position::Field(0)),
                Err(WaitingForDebut)
            );
            left = left.saturating_sub(2);
        }
        advance(&mut game);
        assert_eq!(game.run().hero_wait(), Some((hero, left)));
    }
    while game.route().stage() != RouteStage::NodeEntered {
        advance(&mut game);
    }
    game.reposition(Position::Bench(1), Position::Field(0))
        .unwrap();
    assert_eq!(game.run().field()[0], Some(hero));
}

#[test]
fn a_sold_hero_does_not_lock_another_copy_of_the_same_character() {
    let mut game = hero_game();
    let run = game.preparation().unwrap();
    let (hero, _) = run.hero_wait().unwrap();
    let character = run.unit(hero).character;
    run.set_position(Position::Bench(1), None).unwrap();
    run.set_position(Position::Field(0), None).unwrap();
    assert_eq!(
        run.set_position(Position::Field(0), Some(hero)),
        Err(run_core::PositionError::WaitingForDebut)
    );
    run.set_position(Position::Bench(1), Some(hero)).unwrap();
    assert_eq!(run.sell_unit(hero), 14);
    assert_eq!(run.hero_wait(), None);
    let other = run.insert_unit(run_core::Unit {
        character,
        stars: 1,
    });
    run.set_position(Position::Field(0), Some(other)).unwrap();
    assert_eq!(run.hero_wait(), None);
}

#[test]
fn gift_rejects_unresolved_or_invalid_contents_without_closing_selection() {
    use run_core::{CrystalDrop, CrystalReward::*};
    let mut choice = EnvironmentSelection::new(91, 2, [134, 150, 101]).unwrap();
    let mut inputs = box_inputs();
    let start = opening();
    let other =
        CharacterCatalog::new([5, 2, 1, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]))
            .character_id(5, 0);
    assert_eq!(
        choice
            .choose(action(0, 0), &start, &inputs, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::MissingGift
    );
    for invalid in [
        vec![],
        vec![Coins(0)],
        vec![Coins(u32::MAX)],
        vec![Coins(u32::MAX - 5), Coins(1)],
        vec![Coins(1), Coins(u32::MAX)],
        vec![Character(other)],
        vec![Equipment(9001)],
        vec![Box(EquipmentBoxKind::Advanced)],
        vec![Crystal(CrystalDrop {
            quality: CrystalQuality::Blue,
            contents: [Character(other)].into(),
        })],
    ] {
        inputs.gift_contents = Some(invalid.into());
        assert_eq!(
            choice
                .choose(action(0, 0), &start, &inputs, |_| unreachable!())
                .unwrap_err(),
            EnvironmentError::InvalidGift
        );
        assert_eq!(choice.revision(), 0);
    }
}

#[test]
fn gift_reserves_only_mandatory_income_and_keeps_nested_coins_separate() {
    use run_core::{CrystalDrop, CrystalReward::*};
    let mut inputs = box_inputs();
    inputs.gift_contents = Some(
        [
            Coins(u32::MAX - 5),
            Crystal(CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: [Coins(u32::MAX)].into(),
            }),
        ]
        .into(),
    );
    assert_eq!(start(134, &inputs).run().gift_wait(), Some(12));
}

#[test]
fn gift_opens_once_on_valid_settlement_with_or_without_perfect_acceleration() {
    use run_core::{CrystalDrop, CrystalReward::*};
    let mut inputs = box_inputs();
    inputs.gift_contents = Some(
        [
            Equipment(12),
            Coins(21),
            Crystal(CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: [Coins(7)].into(),
            }),
        ]
        .into(),
    );
    let mut game = start(134, &inputs);
    assert_eq!(game.run().gift_wait(), Some(12));
    while game.route().current().id != "1-7" {
        advance(&mut game);
        assert!(game.run().equipment().is_empty());
    }
    assert_eq!(game.run().gift_wait(), Some(2));
    let mut branch = game.clone();
    let first = game.start_battle(|| 21).unwrap();
    let last = game.restart_battle().unwrap();
    for (attempt, progress, error) in [
        (first, 100., FinishNodeError::StaleAttempt),
        (last, f64::NAN, FinishNodeError::InvalidProgress),
    ] {
        assert_eq!(
            game.finish_battle(
                attempt.id,
                NodeResult::Win,
                progress,
                &mut vec![],
                |_| unreachable!()
            ),
            Err(error)
        );
        assert_eq!(game.run().gift_wait(), Some(2));
    }
    let before = game.run().coins();
    let (settlement, _) = game
        .finish_battle(last.id, NodeResult::Win, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().gift_wait(), Some(0));
    assert_eq!(game.run().coins(), before + settlement.gold.total() + 21);
    assert_eq!(game.run().equipment()[0].definition_id, 12);
    let (child, quality) = game.run().pending_crystals().next().unwrap();
    assert_eq!(quality, CrystalQuality::Gold);
    assert_eq!(&*game.open_crystal(child).unwrap(), &[Coins(7)]);
    advance(&mut game);
    assert_eq!(game.run().equipment().len(), 1);
    assert_eq!(game.run().pending_crystals().len(), 0);
    let fight = branch.start_battle(|| 21).unwrap();
    branch
        .finish_battle(fight.id, NodeResult::Win, 99., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(branch.run().gift_wait(), Some(1));
    assert!(branch.run().equipment().is_empty());
    branch.claim_tea_break(&mut vec![], |_| 0).unwrap();
    assert_eq!(branch.run().gift_wait(), Some(0));
    assert_eq!(branch.run().equipment().len(), 1);
}

#[test]
fn gift_overflow_leaves_health_drops_and_the_final_attempt_untouched() {
    use run_core::{CrystalDrop, CrystalReward::*};
    let mut inputs = box_inputs();
    inputs.gift_contents = Some([Equipment(12), Coins(50)].into());
    let mut game = start(134, &inputs);
    while game.route().current().id != "1-7" {
        advance(&mut game);
    }
    let balance = u32::MAX - 40;
    game.preparation().unwrap().set_coins(balance);
    let fight = game.start_battle(|| 57).unwrap();
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: [Coins(1)].into(),
    }];
    let route = game.route().clone();
    let health = game.run().health();
    assert_eq!(
        game.finish_battle(
            fight.id,
            NodeResult::Win,
            100.,
            &mut drops,
            |_| unreachable!()
        ),
        Err(FinishNodeError::GiftBalanceOverflow)
    );
    assert_eq!(*game.route(), route);
    assert_eq!(game.run().health(), health);
    assert_eq!(game.run().coins(), balance);
    assert!(game.run().equipment().is_empty());
    assert_eq!(game.run().gift_wait(), Some(2));
    assert_eq!(drops.len(), 1);
    game.finish_battle(fight.id, NodeResult::Win, 99., &mut drops, |_| 0)
        .unwrap();
    assert!(drops.is_empty());
    assert_eq!(game.run().gift_wait(), Some(1));
}

#[test]
fn final_gift_step_can_be_replayed_from_preparation_with_a_corrected_balance() {
    let inputs = EnvironmentInputs {
        gift_contents: Some([run_core::CrystalReward::Coins(50)].into()),
        ..Default::default()
    };
    let mut game = start(134, &inputs);
    while game.route().current().id != "1-7" {
        advance(&mut game);
    }
    let win = |game: &mut MatchSession, id| {
        game.finish_battle(id, NodeResult::Win, 99., &mut vec![], |_| 0)
    };
    let fight = game.start_battle(|| 57).unwrap();
    win(&mut game, fight.id).unwrap();
    assert_eq!(game.route().current().id, "1-8");
    assert_eq!(game.run().gift_wait(), Some(1));

    game.preparation().unwrap().set_coins(u32::MAX - 40);
    let mut checkpoint = game.clone();
    let fight = game.start_battle(|| 58).unwrap();
    let overflow = Err(FinishNodeError::GiftBalanceOverflow);
    assert_eq!(win(&mut game, fight.id), overflow);
    let retry = game.restart_battle().unwrap();
    assert_eq!(win(&mut game, retry.id), overflow);
    game.leave_battle().unwrap();
    let reentry = game.reenter_battle(|| 59).unwrap();
    assert_eq!(win(&mut game, reentry.id), overflow);
    assert_eq!(game.run().coins(), u32::MAX - 40);
    assert_eq!(game.run().gift_wait(), Some(1));

    checkpoint.preparation().unwrap().set_coins(30);
    let replay = checkpoint.start_battle(|| 58).unwrap();
    win(&mut checkpoint, replay.id).unwrap();
    assert_eq!(checkpoint.route().current().id, "1-9");
    assert_eq!(checkpoint.run().gift_wait(), Some(0));
    // 1-8 保留四连胜，基础收入 5、利息 3、连胜 2，另发礼物 50。
    assert_eq!(checkpoint.run().coins(), 30 + 5 + 3 + 2 + 50);
}

#[test]
fn a_full_bench_does_not_block_the_automatic_gift() {
    use run_core::CrystalReward::{Box, Coins};
    let mut input = box_inputs();
    input.gift_contents = Some([Box(EquipmentBoxKind::Basic), Coins(7)].into());
    input.blue_ocean_result = Some(134);
    let mut game = start(113, &input);
    while game.route().current().id != "1-7" {
        advance(&mut game);
    }
    let run = game.preparation().unwrap();
    let capacity = run.bench().iter().filter(|entry| entry.is_none()).count();
    let crystal = run.add_crystal(
        CrystalQuality::Blue,
        vec![Box(EquipmentBoxKind::Basic); capacity],
    );
    run.open_crystal(crystal).unwrap();
    assert!(!run.bench().contains(&None));
    let coins = run.coins();
    let fight = game.start_battle(|| 8).unwrap();
    let (paid, _) = game
        .finish_battle(fight.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().coins(), coins + paid.gold.total() + 7);
    assert!(game.run().overflow().iter().any(Option::is_some));
    assert_eq!(game.run().gift_wait(), Some(0));
}

#[test]
fn pending_gift_contents_are_not_visible_in_the_session_diagnostics() {
    let mut input = EnvironmentInputs {
        gift_contents: Some([run_core::CrystalReward::Coins(47)].into()),
        ..Default::default()
    };
    let a = start(134, &input);
    input.gift_contents = Some([run_core::CrystalReward::Coins(59)].into());
    let b = start(134, &input);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}
