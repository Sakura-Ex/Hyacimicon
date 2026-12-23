//! 强化和取消留在同一次选招内。外部策略反复切换时仍要响应取消并限制空转。
use crate::common::*;
use battle_core::{
    decision::{DecisionPoint, Observation, Operation},
    engine::{simulate, simulate_with_policy, BattleSession, BattleStep},
    model::*,
};
use std::cell::Cell;

fn scene() -> Scenario {
    let control = |id| Action {
        kind: ActionKind::Skill,
        ..action(id, vec![])
    };
    let mut hero = unit("hero", 100.);
    hero.actions = vec![
        control("enhance"),
        action("basic", vec![damage(10., Target::AllEnemies)]),
        Action {
            sp_cost: 1,
            ..action("enhanced", vec![damage(100., Target::AllEnemies)])
        },
        control("cancel"),
    ];
    let mut s = scenario(vec![hero], vec![vec![unit("boss", 1.)]]);
    s.ally_skill_points.initial = 1;
    s.max_actions = 1;
    s.mechanics.basic_enhancements.insert(
        "hero".into(),
        BasicEnhancement {
            enhance: "enhance".into(),
            cancel: "cancel".into(),
        },
    );
    s
}

fn toggle(point: DecisionPoint, legal: &[Operation]) -> Option<Operation> {
    if point == DecisionPoint::Insert {
        return None;
    }
    legal
        .iter()
        .find(|op| op.action == 0 || op.action == 3)
        .cloned()
}

#[test]
fn a_continuous_policy_can_cancel_while_switching_tiers() {
    let changes = Cell::new(0);
    let r = simulate_with_policy(
        &scene(),
        42,
        &mut || changes.get() == 4,
        &mut |point, _: &Observation, legal: &[Operation]| {
            let choice = toggle(point, legal);
            if choice.is_some() {
                changes.set(changes.get() + 1);
                assert!(
                    changes.get() <= 4,
                    "missed cancellation while switching tiers"
                );
            }
            choice
        },
    )
    .unwrap();
    assert_eq!((r.termination, r.actions), (Termination::Cancelled, 0));
    assert_eq!(r.ally_skill_points, 1);
    close(r.elapsed_av, 100.);
}

#[test]
fn alternating_enhancement_and_cancel_cannot_evade_the_scheduling_budget() {
    let s = scene();
    let mut session = BattleSession::new(&s, 42).unwrap();
    for _ in 0..10_010 {
        let (id, choice) = match session.advance() {
            Ok(BattleStep::Decision(d)) => (d.id, toggle(d.point, &d.legal)),
            Ok(BattleStep::Finished(_)) => panic!("changing tiers must not execute an action"),
            Err(error) => {
                assert_eq!(error, "runtime scheduling budget exceeded without progress");
                return;
            }
        };
        session.submit(id, choice).unwrap();
    }
    panic!("unbounded enhancement selection");
}

#[test]
fn enhancing_and_attacking_still_costs_one_action() {
    let r = simulate(&scene(), 42).unwrap();
    assert_eq!((r.actions, r.ally_skill_points), (1, 0));
    close(state(&r, "boss").hp, 900.);
}
