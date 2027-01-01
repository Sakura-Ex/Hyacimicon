use run_core::route::session::{GearAction, LineupAction, ShopAction};
#[path = "simulation/affixes.rs"]
mod affixes;
#[path = "simulation/audit.rs"]
mod audit;
#[path = "simulation/divisions.rs"]
mod divisions;
#[path = "simulation/fury.rs"]
mod fury;
#[path = "simulation/observation.rs"]
mod observation;
#[path = "simulation/preparation.rs"]
mod preparation;
use run_core::{
    route::{
        NodeKind, NodeResult, ROUTE,
        session::{ActionResult, BattleReport, Decision},
    },
    simulation::{Error, Operation as Op, RunAccount, RunSession, View},
    spotlight::SpotlightMode,
};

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

fn step(game: &mut RunSession, op: Op) -> ActionResult {
    game.validate_action(game.decision().0, &op).unwrap();
    game.submit(game.decision().0, op).unwrap()
}

// 每个候选都交给真实提交入口，原局面继续沿脚本推进。
fn verify_actions(g: &RunSession, expected: &Op) {
    use run_core::simulation::ParameterizedAction as Param;
    let view = g.observe();
    assert_eq!(view.enemies, g.enemy_preview());
    let menu = view.actions;
    assert_eq!(menu.step, g.decision().0);
    assert_eq!(g.legal_actions(), menu);
    match expected {
        Op::Finish { attempt, .. } => assert_eq!(menu.parameterized, Some(Param::Finish(*attempt))),
        Op::Wait(_) => assert_eq!(menu.parameterized, Some(Param::Wait)),
        Op::SetDifficulty(_) => assert_eq!(menu.parameterized, Some(Param::SetDifficulty)),
        _ => assert!(
            menu.operations.contains(expected),
            "{expected:?} is missing from {menu:?}"
        ),
    }
    for (i, op) in menu.operations.iter().enumerate() {
        assert!(!menu.operations[..i].contains(op), "duplicate {op:?}");
        assert_eq!(g.validate_action(menu.step, op), Ok(()));
        let mut copy = g.fork().unwrap();
        if let Err(error) = copy.submit(menu.step, op.clone()) {
            panic!(
                "query offered {op:?} at {:?}, rejected by submit: {error:?}",
                g.decision().1
            );
        }
    }
    assert_eq!(g.decision().0, menu.step);
}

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

#[test]
fn battle_input_stays_bound_to_the_issued_attempt_across_branch_changes() {
    use run_core::{
        Position,
        route::session::{BattleInputError::StaleAttempt, TraitRecipient, UltimateTargets},
    };
    let g = opening(135);
    let mut game = g.game().unwrap().clone();
    game.set_base_enemy_difficulty(Some(74));
    let start = game.start_battle(|| 123).unwrap();
    let original = game.battle_input(start.id).unwrap();
    assert_eq!((original.plane, original.node, original.seed), (1, 1, 123));
    assert_eq!(original.enemy_difficulty, start.enemy_difficulty);
    assert_eq!(original.enemy_stats, start.enemy_stats);
    assert_eq!(original.required_stats, start.required_stats);
    assert_eq!(original.affixes.as_deref(), game.run().enemy_affixes());
    assert_eq!(
        original.affixes.as_ref().unwrap().len() + original.absorbed_affixes,
        2
    );
    assert_eq!(original.opponents.as_ref().unwrap().rival, g.rivals()[0].id);
    assert_eq!(
        UltimateTargets::Team.select(&original.roster.members, |_| panic!()),
        original
            .roster
            .members
            .iter()
            .map(TraitRecipient::unit_id)
            .collect::<Vec<_>>()
    );
    let mut branch = game.clone();
    game.set_base_enemy_difficulty(Some(135));
    assert_eq!(
        game.battle_input(start.id).unwrap().enemy_difficulty,
        original.enemy_difficulty
    );
    let retry = game.restart_battle().unwrap();
    let current = game.battle_input(retry.id).unwrap();
    assert_eq!(current.seed, original.seed);
    assert_eq!(current.opponents, original.opponents);
    assert_eq!(current.enemy_difficulty, original.enemy_difficulty + 61);
    assert_eq!(game.battle_input(start.id).unwrap_err(), StaleAttempt);
    assert_eq!(branch.battle_input(retry.id).unwrap_err(), StaleAttempt);
    assert_eq!(
        branch.battle_input(start.id).unwrap().roster.members,
        original.roster.members
    );
    branch.leave_battle().unwrap();
    assert_eq!(branch.battle_input(start.id).unwrap_err(), StaleAttempt);
    let member = original
        .roster
        .members
        .iter()
        .find(|m| m.field < 4)
        .unwrap();
    let dest = (member.field + 1) % 4;
    branch
        .reposition(Position::Field(member.field), Position::Field(dest))
        .unwrap();
    let next = branch.reenter_battle(|| 456).unwrap();
    let reentered = branch.battle_input(next.id).unwrap();
    assert_eq!(reentered.seed, 456);
    assert_eq!(reentered.opponents, original.opponents);
    assert_eq!(
        reentered
            .roster
            .members
            .iter()
            .find(|m| m.unit == member.unit)
            .unwrap()
            .field,
        dest
    );
    assert_eq!(branch.battle_input(start.id).unwrap_err(), StaleAttempt);
    assert_eq!(game.battle_input(next.id).unwrap_err(), StaleAttempt);
    assert_eq!(
        game.battle_input(retry.id).unwrap().roster.members,
        current.roster.members
    );
    branch
        .finish_battle(next.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(branch.battle_input(next.id).unwrap_err(), StaleAttempt);
}

#[test]
fn battle_input_preserves_growth_and_applies_each_environment_once() {
    use run_core::{
        Position,
        items::{CrystalDrop, CrystalQuality, CrystalReward},
        route::session::DamageReduction,
    };
    for portal in [136, 137] {
        let mut game = opening(portal);
        let run = game.game().unwrap().run();
        let (unit, n) = run.growth_triggers().unwrap();
        assert_eq!(n, 1);
        if let Some(i) = run
            .board()
            .bench()
            .iter()
            .position(|slot| slot.and_then(|s| s.unit()) == Some(unit))
        {
            let role = run
                .character_form(run.unit(unit).character)
                .role
                .unwrap()
                .number();
            let field = if currency_wars_rules::requires_back_row(role) {
                run.board().front().len()
            } else {
                0
            };
            step(
                &mut game,
                Op::Lineup(LineupAction::Swap(
                    Position::Bench(i),
                    Position::Field(field),
                )),
            );
        }
        let ActionResult::Battle(start) = step(&mut game, Op::Start) else {
            panic!()
        };
        let input = game.game().unwrap().battle_input(start.id).unwrap();
        let m = input
            .roster
            .members
            .iter()
            .find(|m| m.unit == unit)
            .unwrap();
        assert_eq!(m.growth.len(), 1);
        assert_eq!(m.growth[0].micros, 10_000);
        assert!(
            input
                .roster
                .members
                .iter()
                .filter(|m| m.unit != unit)
                .all(|m| m.growth.is_empty())
        );
    }
    let mut game = opening(145);
    let ActionResult::Battle(start) = step(&mut game, Op::Start) else {
        panic!()
    };
    let session = game.game().unwrap();
    let input = session.battle_input(start.id).unwrap();
    for m in &input.roster.members {
        assert_eq!(m.bonuses.power, 4);
        assert_eq!(m.bonuses.damage_reduction, DamageReduction::from_percent(2));
    }
    let mut game = opening(144);
    let ActionResult::Battle(start) = step(&mut game, Op::Start) else {
        panic!()
    };
    let run = game.game().unwrap().run();
    let c = run
        .unit(*run.board().field().iter().flatten().next().unwrap())
        .character;
    step(
        &mut game,
        Op::Finish {
            attempt: start.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: Box::new([CrystalReward::Character(c), CrystalReward::Character(c)]),
            }],
        },
    );
    let crystal = game
        .game()
        .unwrap()
        .run()
        .crystals()
        .pending()
        .next()
        .unwrap()
        .0;
    step(&mut game, Op::OpenCrystal(crystal));
    let ActionResult::Battle(start) = step(&mut game, Op::Start) else {
        panic!()
    };
    let session = game.game().unwrap();
    let input = session.battle_input(start.id).unwrap();
    let promoted = input
        .roster
        .members
        .iter()
        .find(|m| session.run().unit(m.unit).character == c)
        .unwrap();
    assert_eq!(promoted.stars, 2);
    assert_eq!((promoted.bonuses.speed, promoted.bonuses.damage), (11, 22));
}

fn opening(id: u32) -> RunSession {
    account_opening(id, RunAccount::STANDARD)
}

fn account_opening(id: u32, account: RunAccount) -> RunSession {
    for seed in 0..10000 {
        #[cfg(feature = "diagnostics")]
        let mut game = RunSession::with_account_trace(seed, account, true);
        #[cfg(not(feature = "diagnostics"))]
        let mut game = RunSession::with_account(seed, account);
        let (step, View::Environments { options, .. }) = game.decision() else {
            unreachable!()
        };
        if let Some(index) = options.iter().position(|o| o.number() == id) {
            game.submit(step, Op::Choose(index)).unwrap();
            return game;
        }
    }
    panic!()
}

#[test]
fn divergent_forks_reject_foreign_input_even_at_the_same_step() {
    let mut parent = RunSession::new(42);
    let mut child = parent.fork().unwrap();
    let shared = parent.decision().0;
    parent.submit(shared, Op::Refresh).unwrap();
    child.submit(shared, Op::Choose(0)).unwrap();
    let a = parent.decision().0;
    let b = child.decision().0;
    assert_eq!(a.number(), b.number());
    assert_ne!(a, b);
    assert!(matches!(
        child.submit(a, Op::Shop(ShopAction::Lock(true))),
        Err(Error::Stale)
    ));
    assert!(matches!(parent.submit(b, Op::Choose(0)), Err(Error::Stale)));
    assert_eq!(child.decision().0, b);
    assert_eq!(parent.decision().0, a);
    assert!(!child.game().unwrap().run().shop().locked());
    child.submit(b, Op::Shop(ShopAction::Lock(true))).unwrap();
    parent.submit(a, Op::Choose(0)).unwrap();
    let mut nested = child.fork().unwrap();
    let shared = child.decision().0;
    nested
        .submit(shared, Op::Shop(ShopAction::Lock(false)))
        .unwrap();
    child
        .submit(shared, Op::Shop(ShopAction::Lock(false)))
        .unwrap();
    assert_eq!(nested.decision().1, child.decision().1);
    assert_ne!(nested.decision().0, child.decision().0);
}

#[test]
fn opening_refresh_is_atomic_and_forks_keep_random_progress() {
    let mut game = RunSession::new(42);
    let (id, View::Environments { options: first, .. }) = game.decision() else {
        panic!()
    };
    let mut fork = game.fork().unwrap();
    assert!(matches!(
        RunSession::new(42).submit(id, Op::Refresh),
        Err(Error::Stale)
    ));
    assert!(game.submit(id, Op::Choose(3)).is_err());
    game.submit(id, Op::Refresh).unwrap();
    assert!(matches!(game.submit(id, Op::Choose(0)), Err(Error::Stale)));
    let (
        id2,
        View::Environments {
            options,
            refresh_available: false,
        },
    ) = game.decision()
    else {
        panic!()
    };
    assert!(options.iter().all(|p| !first.contains(p)));
    assert!(game.submit(id2, Op::Refresh).is_err());
    step(&mut fork, Op::Refresh);
    assert_eq!(game.decision().1, fork.decision().1);
    assert_ne!(game.decision().0, fork.decision().0);
    step(&mut game, Op::Choose(1));
    assert!(fork.game().is_none());
    step(&mut fork, Op::Choose(1));
    assert_eq!(
        game.game().unwrap().run().environment().map(|env| env.id),
        fork.game().unwrap().run().environment().map(|env| env.id)
    );
}

fn win(game: &mut RunSession) {
    let (_, View::Playing(Decision::Battle(attempt))) = game.decision() else {
        panic!()
    };
    step(
        game,
        Op::Finish {
            attempt,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport {
                stats: Some(Default::default()),
                ..Default::default()
            },
            drops: vec![],
        },
    );
}

#[test]
fn rivals_are_visible_before_the_environment_and_fixed_for_both_branches() {
    let mut found = std::collections::HashSet::new();
    for seed in 0..128 {
        let mut game = RunSession::new(seed);
        let preview = *game.rivals();
        for (i, rival) in preview.iter().enumerate() {
            found.insert(rival.id);
            assert!(!preview[..i].iter().any(|other| other.id == rival.id));
        }
        let mut fork = game.fork().unwrap();
        step(&mut game, Op::Refresh);
        step(
            &mut fork,
            Op::SetDifficulty(run_core::Difficulty::A8.stage(1).unwrap()),
        );
        for branch in [&mut game, &mut fork] {
            assert_eq!(branch.rivals(), &preview);
            step(branch, Op::Choose(0));
            assert_eq!(branch.rivals(), &preview);
        }
    }
    assert_eq!(found.len(), 20);
}

#[cfg(feature = "diagnostics")]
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
fn battle_and_menu_forks() {
    let mut g = opening(135);
    let ActionResult::Battle(first) = step(&mut g, Op::Start) else {
        panic!()
    };
    let mut f = g.fork().unwrap();
    let ActionResult::Battle(retry) = step(&mut g, Op::Restart) else {
        panic!()
    };
    assert_eq!(first.seed, retry.seed);
    for game in [&mut g, &mut f] {
        step(game, Op::Pause);
        let ActionResult::Battle(next) = step(game, Op::Reenter) else {
            panic!()
        };
        assert_ne!(first.seed, next.seed);
        win(game);
        step(game, Op::Start);
        win(game);
        step(game, Op::Reveal);
    }
    assert_eq!(g.decision().1, f.decision().1);
    let (
        _,
        View::Playing(Decision::InvestmentSlots {
            options,
            refreshes: [3, 3, 3],
        }),
    ) = g.decision()
    else {
        panic!()
    };
    let mut fork = g.fork().unwrap();
    for _ in 0..3 {
        step(&mut g, Op::RefreshSlot(0));
        step(&mut fork, Op::RefreshSlot(0));
        assert_eq!(g.decision().1, fork.decision().1);
        assert_ne!(g.decision().0, fork.decision().0);
        let (_, View::Playing(Decision::InvestmentSlots { options: new, .. })) = g.decision()
        else {
            panic!()
        };
        assert!(!options.contains(&new[0]));
    }
    assert!(g.submit(g.decision().0, Op::RefreshSlot(0)).is_err());
}

fn clear_overflow(game: &mut RunSession) {
    while game.game().unwrap().run().has_overflow_occupants() {
        let run = game.game().unwrap().run();
        if let Some(i) = run
            .board()
            .overflow()
            .iter()
            .position(|v| matches!(v, Some(run_core::board::BenchOccupant::Box(_))))
        {
            let pos = run_core::Position::Overflow(i);
            step(game, Op::Gear(GearAction::ViewBox(pos)));
            step(game, Op::Gear(GearAction::ChooseBox(pos, 0)));
        } else {
            let unit = run
                .board()
                .overflow()
                .iter()
                .chain(run.board().bench())
                .flatten()
                .find_map(|v| v.unit())
                .unwrap();
            step(game, Op::Lineup(LineupAction::Sell(unit)));
        }
    }
}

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

#[cfg(feature = "diagnostics")]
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

#[cfg(feature = "diagnostics")]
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

#[cfg(feature = "diagnostics")]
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

#[cfg(feature = "diagnostics")]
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

#[test]
fn every_environment_can_reach_the_final_boss() {
    for portal in [
        101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118,
        119, 120, 121, 122, 123, 124, 131, 132, 133, 134, 135, 136, 137, 138, 144, 145, 146, 147,
        149, 150, 151, 152, 2101, 2102, 2103, 2104, 2105, 2107, 2108, 2109, 2110, 2111, 2112, 2113,
        2114, 2115, 2116, 2117, 2118, 2119, 2201, 2202, 2203, 2204, 2205, 2206, 2207, 2208, 2209,
        2210, 2211, 2212, 2213, 2214,
    ] {
        play_to_end(portal, opening(portal));
    }
}

#[test]
fn all_enabled_companions_finish_and_replay() {
    // GridFightPetPal.EffIDList，跳过三月兔的空号 103003，覆盖全部 70 项。
    let expected: std::collections::BTreeSet<_> = [7, 8, 4, 7, 9, 5, 5, 7, 4, 7, 8]
        .into_iter()
        .enumerate()
        .flat_map(|(i, n)| (1..=n).map(move |j| 102001 + i as u32 * 1000 + j - 1))
        .filter(|&id| id != 103003)
        .collect();
    assert_eq!(expected.len(), 70);
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..12000 {
        #[cfg(feature = "diagnostics")]
        let mut g = RunSession::with_trace(seed, true);
        #[cfg(not(feature = "diagnostics"))]
        let mut g = RunSession::new(seed);
        if g.companion().id.0 == 11 {
            step(
                &mut g,
                Op::SetDifficulty(run_core::Difficulty::A7.stage(1).unwrap()),
            );
        }
        let pal = g.companion();
        if seen.contains(&pal.effect.0) {
            continue;
        }
        let View::Environments { options, .. } = g.decision().1 else {
            panic!()
        };
        let Some(i) = options
            .iter()
            .position(|p| matches!(p.number(), 101 | 102 | 135 | 146))
        else {
            continue;
        };
        let portal = options[i].number();
        seen.insert(pal.effect.0);
        step(&mut g, Op::Choose(i));
        assert_eq!(g.companion(), pal);
        play_to_end(portal, g);
        if seen == expected {
            break;
        }
    }
    assert_eq!(seen, expected);
}

fn play_to_end(portal: u32, mut g: RunSession) {
    let mut tea = 0;
    for _ in 0..180 {
        let (id, View::Playing(view)) = g.decision() else {
            panic!()
        };
        let session = g.game().unwrap();
        let node = session.route().current();
        if view == Decision::Preparation && session.run().has_overflow_occupants() {
            clear_overflow(&mut g);
            continue;
        }
        if view == Decision::Preparation
            && session.run().board().front().iter().all(Option::is_none)
        {
            use run_core::Position::{Bench, Field};
            let run = session.run();
            let Some(i) = run.board().bench().iter().position(|item| {
                item.is_some_and(|v| {
                    v.unit().is_some_and(|u| {
                        !currency_wars_rules::requires_back_row(
                            run.catalog().s2_role(run.unit(u).character).unwrap(),
                        )
                    })
                })
            }) else {
                if let Some(i) = run.shop().offers().iter().position(|o| {
                    o.is_some_and(|c| {
                        !currency_wars_rules::requires_back_row(run.catalog().s2_role(c).unwrap())
                    })
                }) {
                    step(&mut g, Op::Shop(ShopAction::Buy(i)));
                } else {
                    step(&mut g, Op::Shop(ShopAction::Refresh));
                }
                continue;
            };
            let pos = run
                .board()
                .field()
                .iter()
                .position(Option::is_some)
                .unwrap_or(0);
            step(&mut g, Op::Lineup(LineupAction::Swap(Bench(i), Field(pos))));
            if pos != 0 {
                step(&mut g, Op::Lineup(LineupAction::Swap(Field(pos), Field(0))));
            }
            continue;
        }
        let account = g.account();
        use run_core::simulation::EnemyPreview;
        if let Decision::Encounters {
            options,
            refresh_available,
            ..
        } = view
        {
            let Some(EnemyPreview::Encounters(previews)) = g.enemy_preview() else {
                panic!("missing branches")
            };
            assert_eq!(previews.each_ref().map(|b| b.difficulty), options);
            for (i, branch) in previews.iter().enumerate() {
                let mut fork = g.fork().unwrap();
                let ActionResult::Battle(start) = step(&mut fork, Op::Choose(i)) else {
                    panic!()
                };
                assert_eq!(start.encounter_difficulty, Some(branch.difficulty));
                assert_eq!(
                    fork.game()
                        .unwrap()
                        .battle_input(start.id)
                        .unwrap()
                        .opponents
                        .as_ref(),
                    Some(&branch.lineup)
                );
                step(&mut fork, Op::Pause);
                assert_eq!(
                    fork.enemy_preview(),
                    Some(EnemyPreview::Current(branch.lineup.clone()))
                );
            }
            if refresh_available {
                let mut fork = g.fork().unwrap();
                step(&mut fork, Op::Refresh);
                let Some(EnemyPreview::Encounters(fresh)) = fork.enemy_preview() else {
                    panic!()
                };
                for (i, branch) in fresh.iter().enumerate() {
                    if let Some(old) = previews.iter().find(|b| b.difficulty == branch.difficulty) {
                        assert_eq!(old, branch);
                    }
                    let mut chosen = fork.fork().unwrap();
                    let ActionResult::Battle(start) = step(&mut chosen, Op::Choose(i)) else {
                        panic!()
                    };
                    assert_eq!(
                        chosen
                            .game()
                            .unwrap()
                            .battle_input(start.id)
                            .unwrap()
                            .opponents
                            .as_ref(),
                        Some(&branch.lineup)
                    );
                }
            }
            assert_eq!(g.decision().0, id);
        }
        if portal == 135 {
            match view {
                Decision::Supply(groups) | Decision::RefreshableSupply(groups) => {
                    assert_eq!(
                        groups.len(),
                        session
                            .run()
                            .effects()
                            .supply_group_count(account.extra_supply)
                    );
                    assert_eq!(
                        matches!(view, Decision::RefreshableSupply(_)),
                        account.group_refresh
                    );
                    assert_eq!(
                        g.legal_actions().operations.contains(&Op::Refresh),
                        account.group_refresh
                    );
                }
                Decision::InvestmentSlots { refreshes, .. } if !account.investment_refresh => {
                    assert_eq!(refreshes, [0; 3]);
                    assert!(g.validate_action(id, &Op::RefreshSlot(0)).is_err());
                }
                Decision::Encounters {
                    pool,
                    refresh_available,
                    ..
                } => {
                    assert_eq!(
                        pool == run_core::route::session::EncounterPool::AllFour,
                        account.risk_hedge
                    );
                    assert!(!refresh_available || account.group_refresh);
                }
                _ => {}
            }
        }
        let op = match view {
            Decision::Finished => break,
            Decision::NeedInvestments { .. }
            | Decision::NeedSupply { .. }
            | Decision::InvestmentCrystal(_)
            | Decision::Loot { .. }
            | Decision::Mining { .. } => Op::Reveal,
            Decision::InvestmentSlots { .. }
            | Decision::Endorsement { .. }
            | Decision::Supply(_)
            | Decision::RefreshableSupply(_)
            | Decision::Encounters { .. } => Op::Choose(0),
            Decision::SilverWolf { .. } | Decision::AhaTemplates(_) => Op::Choose(0),
            Decision::Svarog(_) => g
                .legal_actions()
                .operations
                .into_iter()
                .next()
                .expect("at least one affordable upgrade"),
            Decision::Preparation if session.can_offer_spotlights(SpotlightMode::Boss) => {
                Op::OpenSpotlight(SpotlightMode::Boss)
            }
            Decision::Spotlights { options, .. } => {
                let run = session.run();
                options
                    .iter()
                    .enumerate()
                    .find_map(|(index, &option)| {
                        run.board()
                            .field()
                            .iter()
                            .flatten()
                            .copied()
                            .find(|&unit| run.validate_spotlight_pick(option, unit).is_ok())
                            .map(|unit| Op::ChooseSpotlight { index, unit })
                    })
                    .expect("至少有一组合法的光环和场上角色")
            }
            Decision::Preparation if node.kind == NodeKind::Encounter => Op::Reveal,
            Decision::Preparation if session.run().companion().treasury().is_some() => {
                Op::ClaimTreasury
            }
            Decision::Preparation if session.route().tea_due() => Op::TeaBreak,
            Decision::Preparation if session.can_skip_battle() => Op::SkipBattle,
            Decision::Preparation => Op::Start,
            Decision::Battle(attempt) => g
                .finish_with_loot(
                    attempt,
                    NodeResult::Win,
                    100.,
                    BattleReport {
                        stats: Some(Default::default()),
                        ..Default::default()
                    },
                )
                .unwrap(),
            _ => panic!("{portal} {view:?}"),
        };
        if let Decision::Battle(attempt) = view {
            let input = session.battle_input(attempt).unwrap();
            assert_eq!(input.id, attempt);
            assert_eq!(input.kind, node.kind);
            let rival = g.rivals()[usize::from(input.plane - 1)];
            let group = input.opponents.as_ref().unwrap();
            assert_eq!(group.rival, rival.id);
            assert!(!group.members.is_empty());
            for spawn in &group.members {
                assert!((1..=4).contains(&spawn.stars));
                if group.hacked_trotters.contains(&spawn.id) {
                    assert_eq!(
                        session.run().companion().chosen_tea_event().unwrap().0,
                        111003
                    );
                    assert!(matches!(node.kind, NodeKind::Battle | NodeKind::Encounter));
                    assert_eq!(spawn.monster.0, 800205075);
                    assert_ne!(Some(spawn.id), group.bonus_trotter);
                    assert!(
                        input.drop_rules.iter().any(|rule| rule.trigger
                            == run_core::simulation::DropTrigger::Defeat(spawn.id))
                    );
                    continue;
                }
                if Some(spawn.id) == group.bonus_trotter {
                    assert!(account.fantastic_animals);
                    assert_ne!(node.kind, NodeKind::Boss);
                    assert_eq!(spawn.monster.0, 800205075);
                    continue;
                }
                match node.kind {
                    NodeKind::Boss => assert_eq!(spawn.monster, rival.boss),
                    NodeKind::Battle | NodeKind::Encounter => assert!(
                        rival.normals.contains(&spawn.monster)
                            || rival.elites.contains(&spawn.monster)
                            || matches!(spawn.monster.0, 4032028 | 403202801)
                    ),
                    NodeKind::Reward => assert!(matches!(
                        spawn.monster.0,
                        800205801..=800205803 | 800210901 | 800210902
                    )),
                    NodeKind::Supply => unreachable!(),
                }
            }
            assert_eq!(input.affixes.as_deref(), session.run().enemy_affixes());
            assert_eq!(
                input.encounter_difficulty.is_some(),
                node.kind == NodeKind::Encounter
            );
            let actual = input.roster.members.iter().map(|m| (m.field, m.unit));
            let expected = session
                .run()
                .board()
                .field()
                .iter()
                .enumerate()
                .filter_map(|(i, &u)| u.map(|id| (i, id)));
            assert!(actual.eq(expected), "{portal} {node:?}");
            for member in &input.roster.members {
                let character = session.run().unit(member.unit).character;
                let form = session.run().character_form(character);
                assert_eq!(Some(member.role), form.role);
                assert_eq!(member.cost, form.cost);
            }
        }
        if op == Op::ClaimTreasury {
            let mut fork = g.fork().unwrap();
            let old = session.run().economy().coins();
            assert!(!session.route().tea_due());
            assert!(g.legal_actions().operations.contains(&Op::ClaimTreasury));
            assert!(g.validate_action(id, &Op::Start).is_err());
            assert!(g.validate_action(id, &Op::TeaBreak).is_err());
            if old > 0 {
                step(&mut fork, Op::RefreshTreasury);
                assert_eq!(fork.game().unwrap().run().economy().coins(), old - 1);
            }
            let before = fork.game().unwrap().run().crystals().pending().len();
            let ores = fork
                .game()
                .unwrap()
                .run()
                .companion()
                .treasury()
                .unwrap()
                .ores;
            step(&mut fork, Op::ClaimTreasury);
            assert!(fork.game().unwrap().run().companion().treasury().is_none());
            assert!(
                fork.game()
                    .unwrap()
                    .run()
                    .crystals()
                    .pending()
                    .skip(before)
                    .map(|(_, q)| q)
                    .eq(ores)
            );
            assert!(fork.submit(fork.decision().0, Op::ClaimTreasury).is_err());
            #[cfg(feature = "diagnostics")]
            RunSession::replay_all(fork.trace().unwrap().clone()).unwrap();
        }
        if op == Op::TeaBreak {
            tea += 1;
            assert!(g.validate_action(id, &Op::Start).is_err());
            verify_actions(&g, &op);
        }
        if portal == 135 {
            verify_actions(&g, &op);
        }
        assert_eq!(
            g.validate_action(id, &op),
            Ok(()),
            "{portal} {node:?} {op:?}"
        );
        let preview = g.enemy_preview();
        let starts = matches!(op, Op::Start);
        if op == Op::Reveal && node.kind == NodeKind::Encounter && view == Decision::Preparation {
            assert!(preview.is_none());
        }
        if let Err(e) = g.submit(id, op) {
            panic!("{portal} {node:?} {:?} {e:?}", g.decision())
        }
        if starts {
            assert!(matches!(preview, Some(EnemyPreview::Current(_))));
            assert_eq!(preview, g.enemy_preview());
        }
    }
    assert_eq!(
        g.decision().1,
        View::Playing(Decision::Finished),
        "{portal}"
    );
    assert_eq!(g.game().unwrap().route().entered_nodes(), 20, "{portal}");
    if g.companion().effect.0 == 112001 {
        assert_eq!(tea, 3);
    }
    let final_menu = g.legal_actions();
    assert_eq!(final_menu.parameterized, None);
    assert!(final_menu.operations.is_empty());
    assert_eq!(
        g.validate_action(final_menu.step, &Op::Start),
        Err(Error::Finished)
    );
    #[cfg(feature = "diagnostics")]
    {
        let bytes = serde_json::to_vec(g.trace().unwrap()).unwrap();
        let replay = RunSession::replay_all(serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(replay.decision().1, View::Playing(Decision::Finished));
        assert_eq!(replay.trace(), g.trace(), "{portal}");
    }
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
        play_to_end(135, g);
    }
}
