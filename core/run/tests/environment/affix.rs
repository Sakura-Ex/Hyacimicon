use super::*;
use run_core::environment::DisabledAffix;

fn affixes(ids: &[u32], disabled: u32) -> EnvironmentInputs {
    EnvironmentInputs {
        enemy_affixes: Some(ids.into()),
        disabled_affix: Some(disabled),
        blue_ocean_result: Some(146),
        ..Default::default()
    }
}

#[test]
fn sabotage_rejects_ambiguous_or_missing_results_before_any_draw_and_can_retry() {
    use EnvironmentError::*;
    let mut choice = EnvironmentSelection::new(91, 2, [146, 113, 120]).unwrap();
    let before = *choice.options().unwrap();
    let mut missing_list = affixes(&[], 1001);
    missing_list.enemy_affixes = None;
    let mut missing_result = affixes(&[1001], 1001);
    missing_result.disabled_affix = None;
    for (input, expected) in [
        (missing_list, MissingEnemyAffixes),
        (missing_result, MissingDisabledAffix),
        (affixes(&[], 1001), AffixNotGenerated(1001)),
        (affixes(&[1006, 2002], 1001), AffixNotGenerated(1001)),
        (affixes(&[1001], 35301001), UnknownEnemyAffix(35301001)),
        (affixes(&[1001, 4004], 1001), UnknownEnemyAffix(4004)),
        (
            affixes(&[1001, 2002, 1001], 1001),
            DuplicateEnemyAffix(1001),
        ),
        (
            affixes(&[1001, 2002, 2002], 1001),
            DuplicateEnemyAffix(2002),
        ),
    ] {
        for slot in [0, 1] {
            assert_eq!(
                choice
                    .choose(action(0, slot), &opening(), &input, |_| unreachable!())
                    .unwrap_err(),
                expected
            );
            assert_eq!(choice.revision(), 0);
            assert_eq!(choice.options(), Some(&before));
        }
    }
    let (run, route) = choice
        .choose(action(0, 1), &opening(), &affixes(&[4013], 4013), |_| 0)
        .unwrap();
    assert_eq!(run.selected_environment(), Some(id(113)));
    assert_eq!(run.environment(), Some(id(146)));
    assert_eq!(run.coins(), 9);
    assert_eq!(
        run.disabled_enemy_affix(),
        Some(DisabledAffix { id: 4013, slot: 0 })
    );
    assert_eq!(run.enemy_affixes(), Some([].as_slice()));
    let mut game = MatchSession::new(run, route).unwrap();
    let attempt = game.start_battle(|| 1).unwrap();
    assert_eq!(game.battle_affixes(attempt.id), Ok(Some([].as_slice())));
}

#[test]
fn shared_rule_and_empty_rule_ids_stay_distinct_and_keep_their_order() {
    // 人工并列同参数词缀，检查按 ID 失效，不推断实机生成资格。
    let ids = [4015, 1006, 4013, 1001];
    let play = |portal, disabled| {
        let input = affixes(&ids, disabled);
        let mut draws = Vec::new();
        let mut choice = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
        let (run, _) = choice
            .choose(action(0, 0), &opening(), &input, |n| {
                draws.push(n);
                0
            })
            .unwrap();
        assert_eq!(input.enemy_affixes.as_deref(), Some(ids.as_slice()));
        (run, draws)
    };
    let (ordinary, baseline) = play(120, u32::MAX);
    assert_eq!(ordinary.disabled_enemy_affix(), None);
    assert_eq!(ordinary.enemy_affixes(), Some(ids.as_slice()));
    for (slot, &id) in ids.iter().enumerate() {
        let (run, draws) = play(146, id);
        assert_eq!(draws, baseline);
        assert_eq!(run.offers(), ordinary.offers());
        assert_eq!(run.disabled_enemy_affix(), Some(DisabledAffix { id, slot }));
        let mut expected = ids.to_vec();
        expected.remove(slot);
        assert_eq!(run.enemy_affixes(), Some(expected.as_slice()));
    }
    let mut missing = start(120, &Default::default());
    let attempt = missing.start_battle(|| 1).unwrap();
    assert_eq!(missing.battle_affixes(attempt.id), Ok(None));
    let empty = start(120, &affixes(&[], 1001));
    assert_eq!(empty.run().enemy_affixes(), Some([].as_slice()));
    assert_eq!(empty.run().disabled_enemy_affix(), None);
}

#[test]
fn only_the_current_attempt_can_read_the_remaining_ids_across_all_three_planes() {
    let input = affixes(&[3007, 2002, 1006, 4013], 2002);
    let mut game = start(146, &input);
    let mut other = EnvironmentSelection::new(92, 2, [146, 101, 102]).unwrap();
    let (run, route) = other
        .choose(
            EnvironmentAction {
                selection_id: 92,
                ..action(0, 0)
            },
            &opening(),
            &input,
            |_| 0,
        )
        .unwrap();
    let mut other = MatchSession::new(run, route).unwrap();
    let foreign = other.start_battle(|| 10).unwrap();
    let expected = [3007, 1006, 4013];
    let stale = Err(FinishNodeError::StaleAttempt);
    let mut count = 0;
    while game.route().stage() != RouteStage::Finished {
        if game.route().stage() != RouteStage::NodeEntered {
            advance(&mut game);
            continue;
        }
        let first = game.start_battle(|| 10).unwrap();
        assert_eq!(game.battle_affixes(foreign.id), stale);
        assert_eq!(game.battle_affixes(first.id), Ok(Some(expected.as_slice())));
        let retry = game.restart_battle().unwrap();
        assert_eq!(game.battle_affixes(first.id), stale);
        assert_eq!(game.battle_affixes(retry.id), Ok(Some(expected.as_slice())));
        game.leave_battle().unwrap();
        assert_eq!(game.battle_affixes(retry.id), stale);
        let last = game.reenter_battle(|| 11).unwrap();
        assert_eq!(game.battle_affixes(last.id), Ok(Some(expected.as_slice())));
        game.finish_battle(last.id, NodeResult::Win, 100., &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.battle_affixes(last.id), stale);
        count += 1;
    }
    assert_eq!(count, 20);
}
