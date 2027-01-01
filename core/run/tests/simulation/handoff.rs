use super::*;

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
