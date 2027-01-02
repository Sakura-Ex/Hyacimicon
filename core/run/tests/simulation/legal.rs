use super::*;

#[test]
fn action_query_obeys_bench_capacity_even_for_a_coin_crystal() {
    use run_core::{
        items::{CrystalDrop, CrystalQuality, CrystalReward as Reward, EquipmentBoxKind},
        route::session::ActionError,
    };
    let mut g = opening(135);
    let vacant = g
        .game()
        .unwrap()
        .run()
        .board()
        .bench()
        .iter()
        .filter(|item| item.is_none())
        .count();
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
            drops: vec![
                CrystalDrop {
                    quality: CrystalQuality::Gold,
                    contents: vec![Reward::Box(EquipmentBoxKind::Basic); vacant].into_boxed_slice(),
                },
                CrystalDrop {
                    quality: CrystalQuality::Blue,
                    contents: Box::new([Reward::Coins(4)]),
                },
            ],
        },
    );
    let ids = g
        .game()
        .unwrap()
        .run()
        .crystals()
        .pending()
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    step(&mut g, Op::OpenCrystal(ids[0]));
    let id = g.decision().0;
    let op = Op::OpenCrystal(ids[1]);
    assert_eq!(
        g.submit(id, op.clone()).unwrap_err(),
        Error::Action(ActionError::CannotOpen)
    );
    assert_eq!(
        g.validate_action(id, &op),
        Err(Error::Action(ActionError::CannotOpen))
    );
    assert!(!g.legal_actions().operations.contains(&op));
    let pos = g
        .legal_actions()
        .operations
        .into_iter()
        .find_map(|x| {
            if let Op::Gear(GearAction::ViewBox(p)) = x {
                Some(p)
            } else {
                None
            }
        })
        .unwrap();
    step(&mut g, Op::Gear(GearAction::ViewBox(pos)));
    step(&mut g, Op::Gear(GearAction::ChooseBox(pos, 0)));
    assert!(g.legal_actions().operations.contains(&op));
    let coins = g.game().unwrap().run().economy().coins();
    step(&mut g, op);
    assert_eq!(g.game().unwrap().run().economy().coins(), coins + 4);
}

#[test]
fn action_query_covers_opening_attempts_and_restricted_preparation() {
    use run_core::{
        Position,
        route::{FinishNodeError, session::ActionError},
    };
    let mut opening_menu = RunSession::new(6);
    verify_actions(
        &opening_menu,
        &Op::SetDifficulty(run_core::Difficulty::A8.stage(1).unwrap()),
    );
    assert_eq!(
        opening_menu.legal_actions().operations,
        [Op::Choose(0), Op::Choose(1), Op::Choose(2), Op::Refresh]
    );
    let stale = opening_menu.decision().0;
    step(&mut opening_menu, Op::Refresh);
    assert_eq!(
        opening_menu.validate_action(stale, &Op::Choose(0)),
        Err(Error::Stale)
    );
    assert_eq!(
        opening_menu.validate_action(opening_menu.decision().0, &Op::Refresh),
        Err(Error::Unexpected)
    );
    let mut g = opening(135);
    let mut reference = g.fork().unwrap();
    verify_actions(&g, &Op::Wait(31));
    let first = g.legal_actions();
    assert!(first.operations.contains(&Op::Shop(ShopAction::Lock(true))));
    assert!(
        !first
            .operations
            .contains(&Op::Shop(ShopAction::Lock(false)))
    );
    let ActionResult::Battle(start) = step(&mut g, Op::Start) else {
        panic!()
    };
    let ActionResult::Battle(other) = reference.submit(first.step, Op::Start).unwrap() else {
        panic!()
    };
    assert_eq!(start.seed, other.seed);
    assert_eq!(g.legal_actions().operations, [Op::Restart, Op::Pause]);
    let finish = |attempt, progress| Op::Finish {
        attempt,
        result: NodeResult::Win,
        progress,
        report: BattleReport::default(),
        drops: vec![],
    };
    verify_actions(&g, &finish(start.id, 100.0));
    for (operation, reason) in [
        (finish(other.id, 100.0), FinishNodeError::StaleAttempt),
        (finish(start.id, f64::NAN), FinishNodeError::InvalidProgress),
    ] {
        let id = g.decision().0;
        assert_eq!(
            g.validate_action(id, &operation),
            Err(Error::Action(ActionError::Finish(reason)))
        );
        assert_eq!(
            g.submit(id, operation).unwrap_err(),
            Error::Action(ActionError::Finish(reason))
        );
        assert_eq!(g.decision().0, id);
    }
    for op in [Op::Pause, Op::Reenter] {
        verify_actions(&g, &op);
        if op == Op::Reenter {
            let actions = g.legal_actions();
            assert!(
                actions
                    .operations
                    .iter()
                    .any(|a| matches!(a, Op::Lineup(LineupAction::Swap(..))))
            );
            assert!(actions.operations.iter().all(|a| matches!(
                a,
                Op::Reenter
                    | Op::Lineup(LineupAction::Swap(Position::Field(_), Position::Field(_)))
            )));
        }
        reference
            .submit(reference.decision().0, op.clone())
            .unwrap();
        step(&mut g, op);
    }
    #[cfg(feature = "diagnostics")]
    assert_eq!(g.trace(), reference.trace());
    win(&mut g);
    step(&mut g, Op::Start);
    win(&mut g);
    verify_actions(&g, &Op::Reveal);
    step(&mut g, Op::Reveal);
    for _ in 0..3 {
        verify_actions(&g, &Op::RefreshSlot(0));
        step(&mut g, Op::RefreshSlot(0));
    }
    let actions = g.legal_actions();
    assert!(!actions.operations.contains(&Op::RefreshSlot(0)));
    assert!(actions.operations.contains(&Op::RefreshSlot(1)));
    assert!(!actions.operations.contains(&Op::Start));
    step(&mut g, Op::ReturnToPreparation);
    assert_eq!(g.legal_actions().operations, [Op::ReturnToSelection]);
    step(&mut g, Op::ReturnToSelection);
    assert_eq!(actions.operations, g.legal_actions().operations);
}

#[test]
fn menu_reveals_box_choices_only_after_viewing_and_preserves_actual_draws() {
    use run_core::{
        Position,
        board::BenchOccupant,
        items::{CrystalDrop, CrystalQuality, CrystalReward as Reward, EquipmentBoxKind},
        simulation::observation::{BoxContents, Reserve},
    };
    let mut g = opening(135);
    let ActionResult::Battle(battle) = step(&mut g, Op::Start) else {
        panic!()
    };
    step(
        &mut g,
        Op::Finish {
            attempt: battle.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: Box::new([Reward::Box(EquipmentBoxKind::Basic), Reward::Coins(20)]),
            }],
        },
    );
    let id = g
        .game()
        .unwrap()
        .run()
        .crystals()
        .pending()
        .next()
        .unwrap()
        .0;
    verify_actions(&g, &Op::OpenCrystal(id));
    step(&mut g, Op::OpenCrystal(id));
    let run = g.game().unwrap().run();
    let slot = Position::Bench(
        run.board()
            .bench()
            .iter()
            .position(|x| matches!(x, Some(BenchOccupant::Box(_))))
            .unwrap(),
    );

    let Position::Bench(index) = slot else {
        panic!()
    };
    let unopened = g.observe().run.unwrap().board.bench[index];
    assert!(matches!(
        unopened,
        Some(Reserve::Box { contents: None, .. })
    ));
    let mut control = g.fork().unwrap();
    verify_actions(&g, &Op::Gear(GearAction::ViewBox(slot)));
    assert!(
        !g.legal_actions()
            .operations
            .iter()
            .any(|op| matches!(op, Op::Gear(GearAction::ChooseBox(..)) | Op::OpenCrystal(_)))
    );
    let ActionResult::Equipment(options) = step(&mut g, Op::Gear(GearAction::ViewBox(slot))) else {
        panic!()
    };
    let ActionResult::Equipment(other) = control
        .submit(control.decision().0, Op::Gear(GearAction::ViewBox(slot)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(other, options);
    assert_eq!(
        g.observe().run.unwrap().board.bench[index],
        Some(Reserve::Box {
            kind: EquipmentBoxKind::Basic,
            contents: Some(BoxContents::Equipment(options)),
        })
    );
    for i in 0..4 {
        assert!(
            g.legal_actions()
                .operations
                .contains(&Op::Gear(GearAction::ChooseBox(slot, i)))
        )
    }
    step(&mut g, Op::Gear(GearAction::ChooseBox(slot, 1)));
    let run = g.game().unwrap().run();
    let gear = run
        .items()
        .equipment()
        .iter()
        .find(|x| x.definition_id == options[1])
        .unwrap();
    let unit = run
        .board()
        .field()
        .iter()
        .flatten()
        .next()
        .copied()
        .unwrap();
    verify_actions(
        &g,
        &Op::Gear(GearAction::Equip {
            instance: gear.instance_id,
            unit,
        }),
    );
    assert!(
        !g.legal_actions()
            .operations
            .contains(&Op::Gear(GearAction::ViewBox(slot)))
    );
    control
        .submit(
            control.decision().0,
            Op::Gear(GearAction::ChooseBox(slot, 1)),
        )
        .unwrap();
    control
        .submit(control.decision().0, Op::Shop(ShopAction::Refresh))
        .unwrap();
    step(&mut g, Op::Shop(ShopAction::Refresh));
    assert_eq!(
        g.game().unwrap().run().shop().offers(),
        control.game().unwrap().run().shop().offers()
    );
    #[cfg(feature = "diagnostics")]
    assert_eq!(g.trace(), control.trace());
}

/// 开局的两枚实习生投影仪可在正式备战中消耗，并通过普通升星路径合成二星。
#[test]
fn intern_projectors_respect_preparation_and_fork() {
    use run_core::items::ProjectorKind::{Employee, Intern};
    let mut g = opening(152);
    assert!(
        g.observe()
            .run
            .unwrap()
            .inventory
            .projectors
            .contains(&(Intern, 2))
    );
    let run = g.game().unwrap().run();
    let target = run
        .board()
        .field()
        .iter()
        .flatten()
        .copied()
        .find(|&u| run.character_cost(run.unit(u).character) == 1)
        .unwrap();
    let use_intern = || {
        Op::Gear(GearAction::UseProjector {
            kind: Intern,
            target,
        })
    };
    let mut f = g.fork().unwrap();
    let id = g.decision().0;
    assert!(
        g.submit(
            id,
            Op::Gear(GearAction::UseProjector {
                kind: Employee,
                target
            })
        )
        .is_err()
    );
    assert_eq!(id, g.decision().0);
    step(&mut g, use_intern());
    step(&mut g, use_intern());
    let run = g.game().unwrap().run();
    assert_eq!(run.items().projector_uses(Intern), 0);
    assert_eq!(run.unit(target).stars, 2);
    for _ in 0..2 {
        step(&mut f, Op::Start);
        win(&mut f);
    }
    step(&mut f, Op::Reveal);
    step(&mut f, Op::ReturnToPreparation);
    let id = f.decision().0;
    assert!(f.submit(id, use_intern()).is_err());
    assert_eq!(f.game().unwrap().run().items().projector_uses(Intern), 2);
    step(&mut f, Op::ReturnToSelection);
}
