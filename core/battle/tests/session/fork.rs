use crate::common::*;
use battle_core::{
    decision::{Decision, DecisionPoint},
    engine::{BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

fn decision(session: &mut BattleSession<'_>) -> Decision {
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected decision");
    };
    d.clone()
}

fn turn_decision(session: &mut BattleSession<'_>) -> Decision {
    loop {
        let d = decision(session);
        if d.point != DecisionPoint::Insert {
            assert_eq!(d.point, DecisionPoint::NormalTurn);
            return d;
        }
        session.submit(d.id, None).unwrap();
    }
}

fn finish(mut session: BattleSession<'_>) -> BattleResult {
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let (id, choice) = (d.id, d.legal.first().cloned());
        session.submit(id, choice).unwrap();
    }
    session.into_result().unwrap()
}

fn choices() -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![
        action("basic", vec![damage(20., Target::AllEnemies)]),
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action("paid", vec![damage(90., Target::AllEnemies)])
        },
    ];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.ally_skill_points.initial = 1;
    s.max_actions = 2;
    s
}

fn reject_fork(session: &BattleSession<'_>) {
    assert_eq!(
        session.fork().err().as_deref(),
        Some("cannot fork: battle is not awaiting a decision")
    );
}

#[test]
fn choices_replay_the_same_windows_before_and_after_forking() {
    let s = choices();
    let mut root = BattleSession::new(&s, 42).unwrap();
    let initial = decision(&mut root);
    let child = root.fork().unwrap();
    let mut expected = Vec::new();
    while let BattleStep::Decision(d) = root.advance().unwrap() {
        expected.push((d.point, d.legal.clone()));
        let (id, choice) = (d.id, d.legal.last().cloned());
        root.submit(id, choice).unwrap();
    }
    let reference = root.into_result().unwrap();
    assert_eq!(initial.point, DecisionPoint::Insert);
    assert!(expected
        .iter()
        .any(|(point, ops)| *point == DecisionPoint::NormalTurn && ops.len() == 2));
    for branch in [child, BattleSession::new(&s, 42).unwrap()] {
        let mut actual = Vec::new();
        let result = branch
            .run_with_choices(&mut || false, &mut |point, legal| {
                actual.push((point, legal.to_vec()));
                legal.last().cloned()
            })
            .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(result.actions, reference.actions);
        assert_eq!(result.termination, reference.termination);
        assert_eq!(result.units[1].hp, reference.units[1].hp);
    }
}

#[test]
fn choices_validate_operations_and_honor_cancellation_on_resume() {
    let s = choices();
    let session = || BattleSession::new(&s, 7).unwrap();
    let error = session()
        .run_with_choices(&mut || false, &mut |_, _| None)
        .unwrap_err();
    assert_eq!(error, "turn policy declined all legal actions");
    let error = session()
        .run_with_choices(&mut || false, &mut |_, _| {
            Some(battle_core::decision::Operation {
                actor: 0,
                action: 99,
            })
        })
        .unwrap_err();
    assert_eq!(error, "policy returned an illegal operation");

    let mut root = session();
    let turn = turn_decision(&mut root);
    let branch = root.fork().unwrap();
    let cancelled = branch
        .run_with_choices(&mut || true, &mut |_, _| {
            panic!("cancel before submitting the waiting choice")
        })
        .unwrap();
    assert_eq!(cancelled.termination, Termination::Cancelled);
    assert_eq!(cancelled.actions, 0);
    assert_eq!(decision(&mut root).id, turn.id);
    root.submit(turn.id, turn.legal.first().cloned()).unwrap();
    assert_eq!(finish(root).actions, 2);
}

#[test]
fn fork_requires_a_pending_decision_and_leaves_the_original_phase_intact() {
    let s = choices();
    let mut root = BattleSession::new(&s, 42).unwrap();
    reject_fork(&root);
    let insert = decision(&mut root);
    assert_eq!(insert.point, DecisionPoint::Insert);
    let mut child = root.fork().unwrap();
    child.submit(insert.id, None).unwrap();
    reject_fork(&child);
    let turn = decision(&mut child);
    assert_eq!(turn.point, DecisionPoint::NormalTurn);
    assert_eq!(turn.id, insert.id + 1);
    assert_eq!(decision(&mut root).id, insert.id);
    let BattleStep::Finished(result) = child.advance_cancellable(&mut || true).unwrap() else {
        panic!("cancellation did not finish the fork");
    };
    assert_eq!(result.termination, Termination::Cancelled);
    reject_fork(&child);
    assert_eq!(child.into_result().unwrap().actions, 0);
    let result = finish(root);
    assert_eq!(result.actions, 2);
    assert_ne!(result.termination, Termination::Cancelled);
}

#[test]
fn siblings_spend_independently_and_a_grandchild_outlives_its_parent() {
    let s = choices();
    let mut root = BattleSession::new(&s, 7).unwrap();
    let turn = turn_decision(&mut root);
    assert_eq!(turn.point, DecisionPoint::NormalTurn);
    assert_eq!(turn.legal.len(), 2);
    let mut paid = root.fork().unwrap();
    let mut basic = root.fork().unwrap();
    let pick = |idx| {
        turn.legal
            .iter()
            .find(|op| op.action == idx)
            .cloned()
            .unwrap()
    };
    assert!(paid.submit(turn.id, None).is_err());
    paid.submit(turn.id, Some(pick(1))).unwrap();
    basic.submit(turn.id, Some(pick(0))).unwrap();
    let second_paid = turn_decision(&mut paid);
    let second_basic = turn_decision(&mut basic);
    assert_eq!(second_paid.id, second_basic.id);
    assert!(second_paid.id > turn.id);
    assert_eq!(second_paid.observation.ally_skill_points, 0);
    assert_eq!(second_basic.observation.ally_skill_points, 1);
    assert_eq!(second_paid.legal, [pick(0)]);
    assert_eq!(second_basic.legal.len(), 2);
    assert!(paid.submit(second_paid.id, Some(pick(1))).is_err());
    let mut grandchild = paid.fork().unwrap();
    drop(paid);
    assert!(grandchild.submit(turn.id, Some(pick(0))).is_err());
    grandchild.submit(second_paid.id, Some(pick(0))).unwrap();
    basic.submit(second_basic.id, Some(pick(0))).unwrap();
    close(state(&finish(grandchild), UnitId(1)).hp, 890.);
    close(state(&finish(basic), UnitId(1)).hp, 960.);
    let unchanged = decision(&mut root);
    assert_eq!(unchanged.id, turn.id);
    assert_eq!(unchanged.legal, turn.legal);
    assert_eq!(unchanged.observation.ally_skill_points, 1);
    close(unchanged.observation.units[1].hp, 1000.);
}

#[test]
fn an_execution_error_cannot_escape_the_child_or_be_forked_again() {
    let mut s = choices();
    s.max_actions = 1;
    s.allies[0].actions[1].effects = vec![Effect::DynamicEnergy {
        amount: Expression::Variable {
            key: "missing".into(),
        },
        target: Target::SelfUnit,
    }];
    let mut root = BattleSession::new(&s, 42).unwrap();
    let d = turn_decision(&mut root);
    let mut failed = root.fork().unwrap();
    let bad = d.legal.iter().find(|op| op.action == 1).cloned().unwrap();
    let error = failed.submit(d.id, Some(bad)).unwrap_err();
    assert_eq!(
        error,
        format!(
            "unresolved dynamic key {}",
            battle_core::variables::ValueKey::from("missing")
        )
    );
    reject_fork(&failed);
    assert_eq!(failed.advance().unwrap_err(), error);
    let good = d.legal.iter().find(|op| op.action == 0).cloned().unwrap();
    root.submit(d.id, Some(good)).unwrap();
    let r = finish(root);
    assert_eq!(r.ally_skill_points, 1);
    close(state(&r, UnitId(1)).hp, 980.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn successive_forks_match_uninterrupted_runs_including_prior_events_and_future_draws() {
    for raw in [
        include_str!("../../examples/duel.json"),
        include_str!("../../examples/team-waves.json"),
        include_str!("../../examples/revival-budget.json"),
        include_str!("../../examples/anaxa-s2-full-battle.json"),
    ] {
        let input = battle_core::diagnostics::ScenarioFile::from_slice(raw.as_bytes())
            .unwrap()
            .battle;
        for seed in [1, 42, 123] {
            let mut control = BattleSession::with_trace(&input, seed, true).unwrap();
            let mut current = BattleSession::with_trace(&input, seed, true).unwrap();
            let mut copies = 0;
            while let BattleStep::Decision(expected) = control.advance().unwrap() {
                let actual = decision(&mut current);
                assert_eq!(
                    serde_json::to_value(&actual).unwrap(),
                    serde_json::to_value(expected).unwrap()
                );
                let mut child = current.fork().unwrap();
                let d = decision(&mut child);
                assert_eq!(
                    serde_json::to_value(d).unwrap(),
                    serde_json::to_value(expected).unwrap()
                );
                let (id, op) = (expected.id, expected.legal.first().cloned());
                child.submit(id, op.clone()).unwrap();
                control.submit(id, op).unwrap();
                current = child;
                copies += 1;
            }
            assert!(copies > 0);
            assert!(matches!(
                current.advance().unwrap(),
                BattleStep::Finished(_)
            ));
            reject_fork(&current);
            assert_eq!(
                serde_json::to_value(current.into_result().unwrap()).unwrap(),
                serde_json::to_value(control.into_result().unwrap()).unwrap()
            );
        }
    }
}

#[test]
fn local_variable_writes_stay_in_the_selected_fork() {
    use battle_core::variables::VariableDefinition;
    let mut s = choices();
    s.max_actions = 1;
    let field = VariableDefinition {
        name: "decision",
        initial: 0.,
    }
    .bind(&mut s.mechanics.variables_for(UnitId(0)))
    .unwrap();
    for (i, a) in s.allies[0].actions.iter_mut().enumerate() {
        a.effects.push(field.set(Expression::Constant {
            value: (i + 1) as f64,
        }));
    }
    let mut root = BattleSession::new(&s, 42).unwrap();
    let turn = turn_decision(&mut root);
    let mut child = root.fork().unwrap();
    for (session, idx) in [(&mut child, 1), (&mut root, 0)] {
        let op = turn
            .legal
            .iter()
            .find(|op| op.action == idx)
            .unwrap()
            .clone();
        session.submit(turn.id, Some(op)).unwrap();
    }
    assert_eq!(
        state(&finish(child), UnitId(0)).dynamic_values[&"decision".into()],
        2.
    );
    assert_eq!(
        state(&finish(root), UnitId(0)).dynamic_values[&"decision".into()],
        1.
    );
}

mod enemy_chain;
