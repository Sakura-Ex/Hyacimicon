use super::*;

#[test]
fn replay_rejects_a_changed_enemy_preview() {
    let game = RunSession::with_trace(21, true);
    let trace = game.trace().unwrap();
    let mut wrong = trace.clone();
    wrong.rivals[1].1 += 1;
    assert!(matches!(
        RunSession::replay(wrong),
        Err(Error::InvalidTrace)
    ));
    let mut wrong = trace.clone();
    wrong.affix_roll.swap(0, 1);
    assert!(matches!(
        RunSession::replay(wrong),
        Err(Error::InvalidTrace)
    ));
    let copy = RunSession::replay_all(trace.clone()).unwrap();
    assert_eq!(copy.rivals(), game.rivals());
    assert_eq!(copy.opening_affixes(), game.opening_affixes());
}

#[test]
fn trace_rejects_opposite_lock_without_consuming_step() {
    let mut game = RunSession::with_trace(42, true);
    step(&mut game, Op::Choose(0));
    step(&mut game, Op::Shop(ShopAction::Lock(true)));
    let mut replay = RunSession::replay(game.trace().unwrap().clone()).unwrap();
    step(&mut replay, Op::Choose(0));
    let input = replay.decision().0;
    assert!(matches!(
        replay.submit(input, Op::Shop(ShopAction::Lock(false))),
        Err(Error::ReplayMismatch { step: 2 })
    ));
    assert_eq!(input, replay.decision().0);
    assert!(!replay.game().unwrap().run().shop().locked());
    replay
        .submit(input, Op::Shop(ShopAction::Lock(true)))
        .unwrap();
    replay.verify_complete().unwrap();
}

#[test]
fn replay_binds_new_attempt_and_keeps_exact_rewards() {
    use run_core::items::{Consumable, CrystalDrop, CrystalQuality, CrystalReward};
    let mut g = opening(106);
    step(&mut g, Op::Start);
    step(&mut g, Op::Restart);
    step(&mut g, Op::Pause);
    let ActionResult::Battle(start) = step(&mut g, Op::Reenter) else {
        panic!()
    };
    let run = g.game().unwrap().run();
    let role = run
        .unit(*run.board().field().iter().flatten().next().unwrap())
        .character;
    let drops = vec![CrystalDrop {
        quality: CrystalQuality::White,
        contents: Box::new([
            CrystalReward::Coins(11),
            CrystalReward::Crystal(CrystalDrop {
                quality: CrystalQuality::Blue,
                contents: Box::new([
                    CrystalReward::Character(role),
                    CrystalReward::Item(Consumable::Furnace),
                ]),
            }),
        ]),
    }];
    let finish = |attempt, report, drops| Op::Finish {
        attempt,
        result: NodeResult::Win,
        progress: 100.0,
        report,
        drops,
    };
    let report = BattleReport {
        stats: Some(Default::default()),
        ..Default::default()
    };
    step(&mut g, finish(start.id, report, drops.clone()));
    for _ in 0..2 {
        let id = g
            .game()
            .unwrap()
            .run()
            .crystals()
            .pending()
            .next()
            .unwrap()
            .0;
        step(&mut g, Op::OpenCrystal(id));
    }
    let bytes = serde_json::to_vec(g.trace().unwrap()).unwrap();
    let mut replay = RunSession::replay(serde_json::from_slice(&bytes).unwrap()).unwrap();
    for _ in 0..5 {
        replay.replay_next().unwrap().unwrap();
    }
    let (id, View::Playing(Decision::Battle(attempt))) = replay.decision() else {
        panic!()
    };
    assert_ne!(start.id, attempt);
    for wrong in [
        finish(attempt, report, vec![]),
        finish(attempt, BattleReport::default(), drops),
    ] {
        assert!(matches!(
            replay.submit(id, wrong),
            Err(Error::ReplayMismatch { step: 6 })
        ));
        assert_eq!(replay.decision().0, id);
        assert_eq!(replay.game().unwrap().run().crystals().pending().len(), 0);
    }
    while replay.replay_next().unwrap().is_some() {}
    replay.verify_complete().unwrap();
    assert_eq!(replay.trace(), g.trace());
}

#[test]
fn corrupt_trace_is_retryable_and_a_fork_can_continue_recording() {
    use run_core::simulation::diagnostics::{OperationKind, UnitNumber};
    let mut g = RunSession::with_trace(42, true);
    step(&mut g, Op::Choose(0));
    step(&mut g, Op::Shop(ShopAction::Lock(true)));
    let mut old = g.trace().unwrap().clone();
    old.version = 2;
    assert!(matches!(RunSession::replay(old), Err(Error::InvalidTrace)));
    for corrupt_input in [false, true] {
        let mut bad = g.trace().unwrap().clone();
        if corrupt_input {
            bad.events[2].operation =
                OperationKind::Lineup(LineupAction::Sell(UnitNumber(usize::MAX)));
        } else {
            bad.events[2].snapshot.as_mut().unwrap().health = 0;
        }
        let mut replay = RunSession::replay(bad).unwrap();
        replay.replay_next().unwrap().unwrap();
        let id = replay.decision().0;
        let mut fork = replay.fork().unwrap();
        for _ in 0..2 {
            assert!(matches!(
                replay.replay_next(),
                Err(Error::ReplayMismatch { step: 2 })
            ));
            assert_eq!(replay.decision().0, id);
            assert!(!replay.game().unwrap().run().shop().locked());
        }
        fork.resume_recording().unwrap();
        fork.submit(id, Op::Shop(ShopAction::Lock(false))).unwrap();
        let fresh = RunSession::replay_all(fork.trace().unwrap().clone()).unwrap();
        assert!(!fresh.game().unwrap().run().shop().locked());
        assert_eq!(fresh.trace(), fork.trace());
    }
}

#[test]
fn trace_is_optional_and_replay_mismatch_is_retryable() {
    let mut g = RunSession::with_trace(92, true);
    let stage = run_core::Difficulty::A8.stage(21).unwrap();
    step(&mut g, Op::SetDifficulty(stage));
    assert!(RunSession::new(92).trace().is_none());
    step(&mut g, Op::Refresh);
    step(&mut g, Op::Choose(2));
    step(&mut g, Op::Start);
    let bytes = serde_json::to_vec(g.trace().unwrap()).unwrap();
    let mut replay = RunSession::replay(serde_json::from_slice(&bytes).unwrap()).unwrap();
    assert!(matches!(
        replay.submit(
            replay.decision().0,
            Op::SetDifficulty(run_core::Difficulty::A8.stage(1).unwrap())
        ),
        Err(Error::ReplayMismatch { step: 1 })
    ));
    step(&mut replay, Op::SetDifficulty(stage));
    step(&mut replay, Op::Refresh);
    let mut fork = replay.fork().unwrap();
    assert!(matches!(
        replay.submit(replay.decision().0, Op::Choose(1)),
        Err(Error::ReplayMismatch { step: 3 })
    ));
    assert!(replay.verify_complete().is_err());
    for game in [&mut replay, &mut fork] {
        step(game, Op::Choose(2));
        step(game, Op::Start);
        game.verify_complete().unwrap();
        assert_eq!(game.trace(), g.trace());
    }
}
