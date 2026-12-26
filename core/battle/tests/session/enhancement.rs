//! 强化和取消留在同一次选招内。外部策略反复切换时仍要响应取消并限制空转。
use crate::common::*;
use battle_core::{
    decision::{Automatic, DecisionPoint, Observation, Operation},
    engine::{simulate, simulate_with_policy, BattleSession, BattleStep},
    model::*,
};
use std::cell::Cell;

fn scene() -> Scenario {
    let control = |id| Action {
        kind: ActionKind::Skill,
        ..action(id, vec![])
    };
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![
        control("enhance"),
        action("basic", vec![damage(10., Target::AllEnemies)]),
        Action {
            sp_cost: 1,
            ..action("enhanced", vec![damage(100., Target::AllEnemies)])
        },
        control("cancel"),
    ];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.ally_skill_points.initial = 1;
    s.max_actions = 1;
    s.mechanics.basic_enhancements.insert(
        UnitId(0),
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
    close(state(&r, UnitId(1)).hp, 900.);
}

#[test]
fn a_request_only_basic_cannot_unlock_a_higher_tier() {
    let mut s = scene();
    s.mechanics
        .request_only_actions
        .insert(UnitId(0), ["enhanced".into()].into());
    let r = simulate(&s, 42).unwrap();
    assert_eq!((r.actions, r.ally_skill_points), (1, 1));
    close(state(&r, UnitId(1)).hp, 990.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        if d.point == DecisionPoint::NormalTurn {
            assert_eq!(
                d.legal,
                [Operation {
                    actor: 0,
                    action: 1
                }]
            );
            return;
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    panic!("missing basic choice");
}

#[test]
fn skipping_an_enhanced_basic_does_not_leave_the_automatic_policy_stuck() {
    let mut s = scene();
    let mut hold = damage_mark(&mut s, "hold", 0.);
    if let Effect::AddModifier { target, .. } = &mut hold {
        *target = Target::SelfUnit;
    }
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        duration: 0,
        expires_on: None,
        effects: vec![hold],
    });
    s.mechanics
        .auto_skip_with_modifier
        .insert(UnitId(0), [("enhanced".into(), "hold".into())].into());
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 990.);
    // 外部首项策略仍能选择该档。内置偏好不会删掉手动候选。
    let first = simulate_with_policy(&s, 42, &mut || false, &mut Automatic).unwrap();
    close(state(&first, UnitId(1)).hp, 900.);
    // 手动施放仍可选择该档。
    let r = simulate_with_policy(
        &s,
        42,
        &mut || false,
        &mut |_, _: &Observation, legal: &[Operation]| legal.first().cloned(),
    )
    .unwrap();
    close(state(&r, UnitId(1)).hp, 900.);
}
