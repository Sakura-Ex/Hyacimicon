use super::*;

#[test]
fn second_hand_reward_is_usable_from_the_same_session() {
    use run_core::items::{CrystalDrop, CrystalQuality, CrystalReward, ProjectorKind};
    let mut g = opening(106);
    let ActionResult::Battle(start) = step(&mut g, Op::Start) else {
        panic!()
    };
    step(
        &mut g,
        Op::Finish {
            attempt: start.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![CrystalDrop {
                quality: CrystalQuality::White,
                contents: Box::new([CrystalReward::Coins(45)]),
            }],
        },
    );
    let (id, _) = g.game().unwrap().run().crystals().pending().next().unwrap();
    step(&mut g, Op::OpenCrystal(id));
    for _ in 0..19 {
        step(&mut g, Op::Shop(ShopAction::Refresh));
    }
    assert_eq!(
        g.game()
            .unwrap()
            .run()
            .items()
            .projector_uses(run_core::items::ProjectorKind::Employee),
        0
    );
    step(&mut g, Op::Shop(ShopAction::Refresh));
    let run = g.game().unwrap().run();
    assert_eq!(
        run.items()
            .projector_uses(run_core::items::ProjectorKind::Employee),
        1
    );
    let target = run
        .board()
        .field()
        .iter()
        .flatten()
        .next()
        .copied()
        .unwrap();
    step(
        &mut g,
        Op::Gear(GearAction::UseProjector {
            kind: ProjectorKind::Employee,
            target,
        }),
    );
    assert_eq!(
        g.game()
            .unwrap()
            .run()
            .items()
            .projector_uses(run_core::items::ProjectorKind::Employee),
        0
    );
}

#[test]
fn first_slot_is_an_enhancement_and_preview_survives_refresh_and_difficulty_changes() {
    let mut seen = [false; 9];
    let mut drained = false;
    let mut filtered = false;
    for seed in 0..512 {
        let mut game = RunSession::new(seed);
        let first = game.opening_affixes().to_vec();
        step(
            &mut game,
            Op::SetDifficulty(run_core::Difficulty::A8.stage(1).unwrap()),
        );
        let four = game.opening_affixes().to_vec();
        assert_eq!(four.len(), 4);
        let lower: Vec<_> = four
            .iter()
            .copied()
            .filter(|&id| id != 4036)
            .take(3)
            .collect();
        filtered |= lower != four[..3];
        assert_eq!(first, lower[..2]);
        for (difficulty, expected) in [
            (run_core::Difficulty::A6, &lower[..]),
            (run_core::Difficulty::A7, &four[..3]),
            (run_core::Difficulty::A8, &four[..]),
        ] {
            step(&mut game, Op::SetDifficulty(difficulty.stage(1).unwrap()));
            assert_eq!(game.opening_affixes(), expected);
        }
        assert!((1001..=1009).contains(&four[0]));
        seen[(four[0] - 1001) as usize] = true;
        for i in 1..4 {
            assert!(four[i] >= 2002 && four[i] != 2004 && !four[..i].contains(&four[i]));
        }
        step(&mut game, Op::Refresh);
        assert_eq!(game.opening_affixes(), four);
        let (_, View::Environments { options, .. }) = game.decision() else {
            unreachable!()
        };
        let index = options
            .iter()
            .position(|id| !matches!(id.number(), 113 | 146))
            .unwrap();
        step(&mut game, Op::Choose(index));
        assert_eq!(game.opening_affixes(), four);
        let prefix = four.iter().position(|&id| id == 4041).unwrap_or(0);
        drained |= prefix > 0;
        assert_eq!(
            game.game().unwrap().run().enemy_affixes(),
            Some(&four[prefix..])
        );
    }
    assert!(filtered && drained && seen.into_iter().all(|s| s));
}

#[test]
fn default_stage_rolls_two_affixes_and_sabotage_disables_only_one() {
    for portal in [101, 146] {
        let mut game = opening(portal);
        let run = game.game().unwrap().run();
        assert_eq!(run.shop().stage().id(), Some(20601));
        let active = run.enemy_affixes().unwrap().to_vec();
        assert!(!active.contains(&2004));
        if portal == 146 {
            let disabled = run
                .environment()
                .and_then(|env| env.disabled_enemy_affix())
                .unwrap();
            assert_eq!(active.len(), 1);
            assert!(disabled.slot < 2 && disabled.id != 2004 && !active.contains(&disabled.id));
        } else {
            assert_eq!(active.len(), 2);
            assert_ne!(active[0], active[1]);
            assert!(
                run.environment()
                    .and_then(|env| env.disabled_enemy_affix())
                    .is_none()
            );
        }
        let mut fork = game.fork().unwrap();
        for g in [&mut game, &mut fork] {
            for op in [Op::Start, Op::Restart] {
                let ActionResult::Battle(b) = step(g, op) else {
                    panic!()
                };
                assert_eq!(
                    g.game().unwrap().battle_affixes(b.id).unwrap(),
                    Some(active.as_slice())
                );
            }
        }
    }
}

#[test]
fn choose_difficulty_before_confirming_environment() {
    use run_core::Difficulty;
    for level in 0..=8 {
        let stage = Difficulty::try_from(level)
            .unwrap()
            .stage(if level == 8 { 21 } else { 1 })
            .unwrap();
        let mut game = RunSession::new(42);
        let (_, View::Environments { options, .. }) = game.decision() else {
            panic!()
        };
        step(&mut game, Op::SetDifficulty(stage));
        assert_eq!(game.difficulty_stage(), stage);
        assert!(matches!(game.decision().1,View::Environments{options:after,..} if after==options));
        let index = options
            .iter()
            .position(|p| !matches!(p.number(), 113 | 146))
            .unwrap();
        step(&mut game, Op::Choose(index));
        assert_eq!(game.difficulty_stage(), stage);
        assert_eq!(
            game.game().unwrap().run().enemy_affixes().unwrap().len(),
            usize::from(level / 2)
                - game
                    .game()
                    .unwrap()
                    .run()
                    .environment()
                    .map(|env| env.absorbed_enemy_affixes())
                    .unwrap_or_default()
                    .len()
        );
        assert!(
            game.submit(game.decision().0, Op::SetDifficulty(stage))
                .is_err()
        );
        let ActionResult::Battle(start) = step(&mut game, Op::Start) else {
            panic!()
        };
        assert_eq!(start.base_enemy_difficulty, stage.enemy_difficulty());
    }
}

#[test]
fn sabotage_handles_zero_to_four_affixes() {
    use run_core::Difficulty;
    let (base, index) = (0..10000)
        .find_map(|seed| {
            let g = RunSession::new(seed);
            let (_, View::Environments { options, .. }) = g.decision() else {
                panic!()
            };
            let i = options.iter().position(|p| p.number() == 146)?;
            Some((g, i))
        })
        .unwrap();
    for (difficulty, count) in [
        (Difficulty::A0, 0usize),
        (Difficulty::A2, 1),
        (Difficulty::A4, 2),
        (Difficulty::A6, 3),
        (Difficulty::A8, 4),
    ] {
        let mut game = base.fork().unwrap();
        step(&mut game, Op::SetDifficulty(difficulty.stage(1).unwrap()));
        step(&mut game, Op::Choose(index));
        let run = game.game().unwrap().run();
        let active = run.enemy_affixes().unwrap();
        assert_eq!(
            active.len(),
            (count
                - run
                    .environment()
                    .map(|env| env.absorbed_enemy_affixes())
                    .unwrap_or_default()
                    .len())
            .saturating_sub(1)
        );
        assert_eq!(
            run.environment()
                .and_then(|env| env.disabled_enemy_affix())
                .is_some(),
            count > 0
        );
        if let Some(removed) = run.environment().and_then(|env| env.disabled_enemy_affix()) {
            assert!(!active.contains(&removed.id));
            assert!(removed.slot < count);
        }
    }
}

#[test]
fn account_gates_opening_and_survives_fork_and_replay() {
    let mut locked = RunSession::with_account(42, RunAccount::default());
    let menu = locked.legal_actions();
    assert!(!menu.operations.contains(&Op::Refresh));
    assert_eq!(
        locked.validate_action(menu.step, &Op::Refresh),
        Err(Error::Unexpected)
    );
    assert!(matches!(
        locked.submit(menu.step, Op::Refresh),
        Err(Error::Unexpected)
    ));
    assert_eq!(locked.decision().0, menu.step);
    let mut fork = locked.fork().unwrap();
    step(&mut fork, Op::Choose(0));
    assert_eq!(fork.account(), RunAccount::default());
    assert!(matches!(
        locked.decision().1,
        View::Environments {
            refresh_available: false,
            ..
        }
    ));
    for account in [
        RunAccount::default(),
        RunAccount::fully_unlocked(false),
        RunAccount::fully_unlocked(true),
    ] {
        let g = account_opening(135, account);
        assert_eq!(g.account(), account);
        assert_eq!(g.fork().unwrap().account(), account);
        let run = g.game().unwrap().run();
        assert_eq!(run.insurance_available(), account.insurance);
        let count = |q| {
            run.crystals()
                .pending()
                .filter(|(_, quality)| *quality == q)
                .count()
        };
        assert_eq!(
            count(run_core::items::CrystalQuality::White),
            usize::from(account.cleared_first_plane_last_run)
        );
        assert_eq!(
            count(run_core::items::CrystalQuality::Blue),
            usize::from(account.long_campaign)
        );
        campaign::play_to_end(135, g);
    }
}
