use super::*;

#[test]
fn blue_ocean_replays_one_resolved_environment_without_redrawing_or_double_granting() {
    use EnvironmentError::*;
    let mut selection = EnvironmentSelection::new(91, 2, [113, 150, 101]).unwrap();
    let mut inputs = box_inputs();
    for (resolved, error) in [
        (None, Missing(RequiredInput::BlueOceanResult)),
        (Some(113), Replay(ReplayError::RecursiveBlueOcean)),
        (
            Some(2106),
            Selection(SelectionError::OutsideSeason(id(2106))),
        ),
        (Some(1015), Unsupported(id(1015))),
    ] {
        let before = *selection.options().unwrap();
        inputs.blue_ocean_result = resolved;
        assert_eq!(
            selection
                .choose(action(0, 0), &opening(), &inputs, |_| unreachable!())
                .unwrap_err(),
            error
        );
        assert_eq!(selection.revision(), 0);
        assert_eq!(*selection.options().unwrap(), before);
    }
    inputs.blue_ocean_result = Some(150);
    let mut draws = vec![];
    let (run, route) = selection
        .choose(action(0, 0), &opening(), &inputs, |n| {
            draws.push(n);
            0
        })
        .unwrap();
    assert_eq!(draws, [100, 88, 100, 87, 100, 86, 100, 85, 100, 84]);
    assert_eq!(run.environment().map(|env| env.selected), Some(id(113)));
    assert_eq!(run.environment().map(|env| env.id), Some(id(150)));
    assert_eq!((run.economy().coins(), run.free_shop_refreshes()), (9, 2));
    assert_eq!(
        selection
            .choose(action(0, 0), &opening(), &inputs, |_| unreachable!())
            .unwrap_err(),
        Selection(SelectionError::AlreadyConfirmed)
    );
    let mut game = MatchSession::new(run, route).unwrap();
    advance(&mut game);
    assert_eq!(
        (
            game.run().economy().coins(),
            game.run().free_shop_refreshes()
        ),
        (12, 2)
    );
    inputs.blue_ocean_result = Some(101);
    let boxes_game = start(113, &inputs);
    assert_eq!(boxes(boxes_game.run()), [EquipmentBoxKind::Basic; 2]);
    assert_eq!(boxes_game.run().economy().coins(), 9);
    let direct = start(150, &inputs);
    assert_eq!(
        direct.run().environment().map(|env| env.selected),
        Some(id(150))
    );
    assert_eq!(direct.run().economy().coins(), 3);
}

#[test]
fn chosen_and_resolved_environments_both_identify_the_opening() {
    let mut input = box_inputs();
    input.blue_ocean_result = Some(150);
    let mut blue = start(113, &input);
    let mut direct = start(150, &input);
    input.blue_ocean_result = Some(102);
    let mut other = start(113, &input);
    for misplaced in [&direct, &other] {
        let error = MatchSession::new(blue.run().clone(), misplaced.route().clone()).unwrap_err();
        assert_eq!(error.actual, RouteStage::Stale);
    }
    let current = blue.start_battle(|| 17).unwrap();
    for misplaced in [&mut direct, &mut other] {
        let stale = misplaced.start_battle(|| 17).unwrap();
        assert_eq!(
            blue.finish_battle(stale.id, NodeResult::Win, 100.0, &mut vec![], |_| 0),
            Err(FinishNodeError::StaleAttempt)
        );
    }
    blue.finish_battle(current.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(blue.route().current().id, "1-2");
}
