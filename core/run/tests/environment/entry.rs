use super::*;
use run_core::items::CrystalQuality;

#[test]
fn coin_crystals_wait_to_open_and_never_replace_the_blessing() {
    use CrystalQuality::*;
    use run_core::items::GrantedCrystalReward;
    let mut selection = EnvironmentSelection::new(91, 2, [103, 150, 102]).unwrap();
    let mut start = opening();
    start.bonuses = OpeningBonuses {
        coin_blessing_unlocked: true,
        cleared_first_plane_last_run: true,
    };
    assert_eq!(
        selection
            .choose(
                action(0, 0),
                &start,
                &Default::default(),
                |_| unreachable!()
            )
            .unwrap_err(),
        EnvironmentError::Missing(RequiredInput::CrystalQualities)
    );
    assert_eq!(selection.revision(), 0);
    let inputs = EnvironmentInputs {
        crystal_qualities: Some([Blue, Gold, Rainbow]),
        ..Default::default()
    };
    let (run, route) = selection
        .choose(action(0, 0), &start, &inputs, |_| 0)
        .unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    assert_eq!(game.run().economy().coins(), 3);
    for (node, quality, amount) in [("1-1", Blue, 6), ("2-1", Gold, 8), ("3-1", Rainbow, 12)] {
        while game.route().current().id != node {
            assert_eq!(game.run().crystals().pending().len(), 0);
            advance(&mut game);
        }
        let before = game.run().economy().coins();
        let drops = game.run().crystals().pending().collect::<Vec<_>>();
        assert_eq!(drops.len(), 2);
        assert_eq!((drops[0].1, drops[1].1), (White, quality));
        for (crystal, gold) in [(drops[1].0, amount), (drops[0].0, 2)] {
            assert_eq!(
                &*game.open_crystal(crystal).unwrap(),
                &[GrantedCrystalReward::Coins(gold)]
            );
            assert_eq!(game.open_crystal(crystal), None);
        }
        assert_eq!(game.run().economy().coins(), before + amount + 2);
    }
}

#[test]
fn disabling_a_source_skips_its_plane_without_reclaiming_earlier_crystals() {
    use CrystalQuality::*;
    let inputs = EnvironmentInputs {
        crystal_qualities: Some([Blue, Gold, Rainbow]),
        ..Default::default()
    };
    let mut game = start(103, &inputs);
    let source = game
        .run()
        .effects()
        .records()
        .find(|r| r.source == run_core::effect::EffectSource::Environment(id(103)))
        .unwrap();
    assert!(
        game.preparation()
            .unwrap()
            .set_effect_active(source.handle, false)
    );
    while game.route().current().id != "2-1" {
        advance(&mut game);
    }
    let visible = |game: &MatchSession| {
        game.run()
            .crystals()
            .pending()
            .map(|(_, q)| q)
            .collect::<Vec<_>>()
    };
    assert_eq!(visible(&game), [Blue]);
    assert!(
        game.preparation()
            .unwrap()
            .set_effect_active(source.handle, true)
    );
    while game.route().current().id != "3-1" {
        advance(&mut game);
    }
    assert_eq!(visible(&game), [Blue, Rainbow]);
}

#[test]
fn session_diagnostics_hide_future_crystal_qualities() {
    use CrystalQuality::*;
    let mut inputs = EnvironmentInputs {
        crystal_qualities: Some([Blue, Gold, Rainbow]),
        ..Default::default()
    };
    let first = start(103, &inputs);
    inputs.crystal_qualities = Some([Blue, White, White]);
    let second = start(103, &inputs);
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
    assert_eq!(format!("{first:#?}"), format!("{second:#?}"));

    let pending = |game: &MatchSession| {
        game.run()
            .crystals()
            .pending()
            .map(|(_, quality)| quality)
            .collect::<Vec<_>>()
    };
    for (mut game, next) in [(first, Gold), (second, White)] {
        assert_eq!(pending(&game), [Blue]);
        while game.route().current().id != "2-1" {
            advance(&mut game);
        }
        assert_eq!(pending(&game), [Blue, next]);
    }
}

#[test]
fn experience_follows_the_next_three_formal_entries_including_the_one_after_level_up() {
    let mut game = start(138, &Default::default());
    assert!(game.preparation().unwrap().set_shop_progress(7, 50));
    for (node, stage, xp) in [
        ("1-2", RouteStage::NodeEntered, 12),
        ("1-3", RouteStage::InvestmentChoice, 26),
        ("1-3", RouteStage::NodeEntered, 26),
        ("1-4", RouteStage::NodeEntered, 40),
        ("1-5", RouteStage::SupplyChoice, 42),
        ("1-6", RouteStage::NodeEntered, 42),
        ("1-7", RouteStage::NodeEntered, 44),
    ] {
        advance(&mut game);
        assert_eq!(
            (game.route().current().id, game.route().stage()),
            (node, stage)
        );
        assert_eq!(
            (
                game.run().economy().level(),
                game.run().economy().experience()
            ),
            (8, xp)
        );
    }
    let mut extra = start(138, &Default::default());
    let run = extra.preparation().unwrap();
    assert!(run.set_shop_progress(7, 48));
    assert_eq!(run.buy_shop_xp_at(0).unwrap(), (8, 0));
    advance(&mut extra);
    assert_eq!(extra.run().economy().experience(), 14);
}

#[test]
fn an_unopened_crystal_survives_restart_and_can_be_collected_during_a_choice() {
    let input = EnvironmentInputs {
        crystal_qualities: Some([CrystalQuality::White; 3]),
        ..Default::default()
    };
    let mut game = start(103, &input);
    let crystal = game.run().crystals().pending().next().unwrap().0;
    let first = game.start_battle(|| 42).unwrap();
    let current = game.restart_battle().unwrap();
    assert!(game.open_crystal(crystal).is_none());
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
    game.finish_battle(current.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    advance(&mut game);
    assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
    let before = game.run().economy().coins();
    assert_eq!(game.run().crystals().pending().len(), 1);
    assert!(game.open_crystal(crystal).is_some());
    assert_eq!(game.run().economy().coins(), before + 6);
    advance(&mut game);
    assert_eq!(game.run().crystals().pending().len(), 0);
}

#[test]
fn entry_experience_levels_before_dealing_and_survives_session_takeover() {
    let mut game = start(138, &Default::default());
    assert!(game.preparation().unwrap().set_shop_progress(8, 58));
    let first = game.start_battle(|| 42).unwrap();
    // 同一张第 16 号票在八级落在一费，九级落在二费。
    let mut first_ticket = Some(15);
    game.finish_battle(first.id, NodeResult::Win, 100.0, &mut vec![], |_| {
        first_ticket.take().unwrap_or(0)
    })
    .unwrap();
    assert_eq!(
        game.run().shop().offers()[0],
        Some(game.run().catalog().character_id(2, 0))
    );
    assert_eq!(
        (
            game.run().economy().level(),
            game.run().economy().experience()
        ),
        (9, 0)
    );
    let mut resumed = MatchSession::new(game.run().clone(), game.route().clone()).unwrap();
    for expected in [14, 14, 28, 30, 30] {
        advance(&mut resumed);
        assert_eq!(resumed.run().economy().experience(), expected);
    }
}

#[test]
fn reaching_level_eight_before_supply_waits_until_the_next_formal_entry() {
    let mut game = start(138, &Default::default());
    assert!(game.preparation().unwrap().set_shop_progress(7, 44));
    while game.route().stage() != RouteStage::SupplyChoice {
        advance(&mut game);
    }
    assert_eq!(game.route().current().id, "1-5");
    assert_eq!(
        (
            game.run().economy().level(),
            game.run().economy().experience()
        ),
        (8, 0)
    );
    assert!(game.take_supply(&[], 0, |_| unreachable!()).is_err());
    assert_eq!(game.run().economy().experience(), 0);
    advance(&mut game);
    assert_eq!(game.route().current().id, "1-6");
    assert_eq!(game.run().economy().experience(), 12);
}

#[test]
fn plane_crystal_at_coin_cap_is_collected_once() {
    use run_core::items::{CrystalDrop, CrystalReward};
    let input = EnvironmentInputs {
        crystal_qualities: Some([CrystalQuality::White; 3]),
        ..Default::default()
    };
    let mut game = start(103, &input);
    let plane = game.run().crystals().pending().next().unwrap();
    let first = game.start_battle(|| 42).unwrap();
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: [CrystalReward::Coins(u32::MAX - 11)].into(),
    }];
    game.finish_battle(first.id, NodeResult::Win, 100.0, &mut drops, |_| 0)
        .unwrap();
    let loot = game.run().crystals().pending().last().unwrap().0;
    game.open_crystal(loot).unwrap();
    assert_eq!(game.run().economy().coins(), u32::MAX - 5);
    game.open_crystal(plane.0).unwrap();
    assert_eq!(game.run().economy().coins(), u32::MAX);
    assert!(game.open_crystal(plane.0).is_none());
}
