use super::*;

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
