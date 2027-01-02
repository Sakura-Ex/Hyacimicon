use super::*;

#[test]
fn play_three_planes_with_player_operations() {
    let mut game = opening(135);
    let mut selected = Vec::new();
    #[cfg(feature = "diagnostics")]
    let mut checked_reselection = false;
    for node in ROUTE {
        assert_eq!(game.game().unwrap().route().current(), node);
        while matches!(
            game.decision().1,
            View::Playing(Decision::NeedInvestments { .. })
        ) {
            step(&mut game, Op::Reveal);
            step(&mut game, Op::Choose(0));
        }
        if node.kind == NodeKind::Supply {
            let size = game
                .game()
                .unwrap()
                .run()
                .effects()
                .supply_group_count(true);
            step(&mut game, Op::Reveal);
            assert!(
                matches!(game.decision().1, View::Playing(Decision::RefreshableSupply(groups)) if groups.len() == size)
            );
            step(&mut game, Op::Refresh);
            assert!(
                matches!(game.decision().1, View::Playing(Decision::Supply(groups)) if groups.len() == size)
            );
            step(&mut game, Op::Choose(0));
            continue;
        }
        clear_overflow(&mut game);
        #[cfg(feature = "diagnostics")]
        if !checked_reselection
            && let Some(record) = game.game().unwrap().run().spotlights().owned().next()
        {
            let mode = SpotlightMode::Reselect(record.handle);
            if game.game().unwrap().can_offer_spotlights(mode) {
                let mut fork = game.fork().unwrap();
                step(&mut fork, Op::OpenSpotlight(mode));
                step(&mut fork, Op::CancelSpotlightReselection);
                let replay = RunSession::replay_all(fork.trace().unwrap().clone()).unwrap();
                let new_handle = replay
                    .game()
                    .unwrap()
                    .run()
                    .spotlights()
                    .owned()
                    .next()
                    .unwrap()
                    .handle;
                assert_ne!(record.handle, new_handle);
                assert_eq!(replay.trace(), fork.trace());
                checked_reselection = true;
            }
        }
        if game.game().unwrap().can_skip_battle() {
            step(&mut game, Op::SkipBattle);
            continue;
        }
        if game
            .game()
            .unwrap()
            .can_offer_spotlights(SpotlightMode::Boss)
        {
            let unit = game
                .game()
                .unwrap()
                .run()
                .board()
                .field()
                .iter()
                .flatten()
                .next()
                .copied()
                .unwrap();
            let before = game.legal_actions();
            assert!(
                before
                    .operations
                    .contains(&Op::OpenSpotlight(SpotlightMode::Boss))
            );
            assert!(!before.operations.contains(&Op::Start));
            step(&mut game, Op::OpenSpotlight(SpotlightMode::Boss));
            let options = game.legal_actions();
            assert!(!options.operations.contains(&Op::CancelSpotlightReselection));
            step(&mut game, Op::ReturnToPreparation);
            let restricted = game.legal_actions();
            assert_eq!(restricted.parameterized, None);
            assert!(restricted.operations.contains(&Op::ReturnToSelection));
            assert!(
                restricted
                    .operations
                    .iter()
                    .any(|op| matches!(op, Op::Lineup(LineupAction::Swap(..))))
            );
            assert!(restricted.operations.iter().all(|op| matches!(
                op,
                Op::Lineup(LineupAction::Swap(..)) | Op::ReturnToSelection
            )));
            step(&mut game, Op::ReturnToSelection);
            assert_eq!(options.operations, game.legal_actions().operations);
            let View::Playing(Decision::Spotlights {
                options: initial, ..
            }) = game.decision().1
            else {
                panic!()
            };
            step(&mut game, Op::RefreshSlot(0));
            let View::Playing(Decision::Spotlights { options: after, .. }) = game.decision().1
            else {
                panic!()
            };
            assert_ne!(initial[0], after[0]);
            assert_eq!(initial[1], after[1]);
            selected.push(after[1]);
            step(&mut game, Op::ChooseSpotlight { index: 1, unit });
        }
        if game.game().unwrap().route().tea_due() {
            step(&mut game, Op::TeaBreak);
            continue;
        }
        if node.kind == NodeKind::Encounter {
            step(&mut game, Op::Reveal);
            if matches!(
                game.decision().1,
                View::Playing(Decision::Encounters {
                    refresh_available: true,
                    ..
                })
            ) {
                step(&mut game, Op::Refresh);
            }
            step(&mut game, Op::Choose(0));
        } else {
            step(&mut game, Op::Start);
        }
        win(&mut game);
    }
    assert_eq!(game.decision().1, View::Playing(Decision::Finished));
    assert!(matches!(game.fork(), Err(Error::Finished)));
    #[cfg(feature = "diagnostics")]
    assert!(checked_reselection);
    assert_eq!(selected.len(), 2);
    assert_eq!(
        game.game()
            .unwrap()
            .run()
            .spotlights()
            .history()
            .iter()
            .map(|r| r.selected)
            .collect::<Vec<_>>(),
        selected
    );
}
