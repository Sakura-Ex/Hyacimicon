use super::*;

#[test]
fn evolution_tracks_instances_on_both_rows_only_at_formal_entry() {
    use run_core::environment::EvolutionBoost;
    let mut game = start(145, &Default::default());
    let first = game.run().board().field()[0].unwrap();
    let other = game.run().board().field()[1].unwrap();
    let bench = game.run().board().bench()[0].unwrap().unit().unwrap();
    let count = |game: &MatchSession, unit| game.run().evolution_boost(unit).unwrap().stacks;
    assert_eq!((count(&game, first), count(&game, bench)), (1, 0));
    let branch = game.clone();
    game.reposition(Position::Field(0), Position::Bench(0))
        .unwrap();
    game.reposition(Position::Field(1), Position::Field(4))
        .unwrap();
    let first_attempt = game.start_battle(|| 2).unwrap();
    let retry = game.restart_battle().unwrap();
    assert_eq!(
        game.finish_battle(
            first_attempt.id,
            NodeResult::Win,
            100.,
            &mut vec![],
            |_| unreachable!()
        ),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(count(&game, other), 1);
    game.finish_battle(retry.id, NodeResult::Win, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(
        game.run().evolution_boost(other),
        Some(EvolutionBoost {
            stacks: 2,
            front_and_back_percent: 8,
            damage_reduction_percent: 4
        })
    );
    assert_eq!((count(&game, first), count(&game, bench)), (1, 1));
    advance(&mut game);
    assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
    assert_eq!(count(&game, other), 3);
    advance(&mut game);
    assert_eq!(count(&game, other), 3);
    let run = game.preparation().unwrap();
    let copy = *run.unit(first);
    run.sell_unit(first);
    assert_eq!(run.evolution_boost(first), None);
    let new = run.insert_unit(copy);
    run.set_position(Position::Bench(0), Some(new)).unwrap();
    assert_eq!(count(&game, new), 0);
    assert_eq!(count(&branch, other), 1);
    while game.route().stage() != RouteStage::Finished {
        advance(&mut game);
    }
    assert_eq!(count(&game, other), 20);
    assert_eq!(count(&game, new), 0);
}

#[test]
fn only_the_active_environment_can_grant_evolution_stacks() {
    let mut direct = start(145, &Default::default());
    let mut via = start(
        113,
        &EnvironmentInputs {
            blue_ocean_result: Some(145),
            ..Default::default()
        },
    );
    let control = start(150, &inputs(UnusedRefreshes::Carry));
    assert_eq!(
        control
            .run()
            .evolution_boost(control.run().board().field()[0].unwrap()),
        None
    );
    for game in [&mut direct, &mut via] {
        let unit = game.run().board().field()[0].unwrap();
        while game.route().stage() != RouteStage::Finished {
            let stacks = game.run().evolution_boost(unit).unwrap().stacks;
            assert_eq!(usize::from(stacks), game.route().entered_nodes());
            advance(game);
        }
    }
}
