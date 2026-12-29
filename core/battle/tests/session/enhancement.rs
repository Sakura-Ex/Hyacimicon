//! 强化和取消留在同一次选招内。外部策略反复切换时仍要响应取消并限制空转。
use crate::common::*;
use battle_core::{
    decision::{Automatic, Decision, DecisionPoint, Observation, Operation},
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

fn next_choice<'s>(session: &'s mut BattleSession<'_>) -> &'s Decision {
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected a turn choice")
    };
    d
}

fn shared_button(name: &str) -> Scenario {
    let mut s = scene();
    s.allies.push(unit(UnitId(1), 200.));
    number_enemies(&mut s);
    s.mechanics.assist_skills.insert(
        UnitId(0),
        AssistSkill {
            action: name.into(),
            refresh_action: "basic".into(),
            charges: "charges".into(),
            flag_turns: "flag".into(),
            self_use: "self".into(),
            partner_index: "partner".into(),
            partners: vec![UnitId(1)],
            user_energy: 4.,
            other_effects: vec![Effect::Energy {
                amount: 3.,
                target: Target::SelfUnit,
            }],
            ..Default::default()
        },
    );
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [("charges".into(), 1.)].into());
    s
}

#[test]
fn teammates_can_use_either_button_for_an_assist_in_normal_and_extra_turns() {
    for name in ["enhance", "cancel"] {
        for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
            let mut s = shared_button(name);
            s.max_actions = 2;
            s.mechanics
                .assist_skills
                .get_mut(&UnitId(0))
                .unwrap()
                .extra_turn = true;
            if point == DecisionPoint::ExtraTurn {
                s.mechanics.register_trigger(Trigger::new(
                    UnitId(1),
                    BattleEvent::BattleStart,
                    vec![Effect::Request {
                        kind: RequestKind::ExtraTurn,
                        action: None,
                        target: Target::SelfUnit,
                    }],
                ));
            }
            let mut session = BattleSession::new_player(&s, 42).unwrap();
            let d = next_choice(&mut session);
            assert_eq!(d.point, point);
            let (id, assist) = (
                d.id,
                d.legal.iter().find(|op| op.actor == 0).unwrap().clone(),
            );
            session.submit(id, Some(assist)).unwrap();
            // 助战用掉仅有的一次机会。返还的行动由原队员选择自己的招式。
            let d = next_choice(&mut session);
            assert_eq!(d.point, DecisionPoint::ExtraTurn);
            assert_eq!(
                d.legal,
                [Operation {
                    actor: 1,
                    action: 0
                }]
            );
            let (id, wait) = (d.id, d.legal[0].clone());
            session.submit(id, Some(wait)).unwrap();
            let BattleStep::Finished(manual) = session.advance().unwrap() else {
                panic!("expected the teammate to finish the returned turn")
            };
            let automatic = simulate(&s, 42).unwrap();
            for result in [manual, &automatic] {
                assert_eq!((result.actions, result.ally_skill_points), (2, 1));
                let caster = state(result, UnitId(0));
                close(caster.dynamic_values[&"charges".into()], 0.);
                close(caster.energy, 3.);
                close(state(result, UnitId(1)).energy, 4.);
                close(state(result, UnitId(2)).hp, 1000.);
            }
        }
    }
}

#[test]
fn preview_and_cancel_leave_the_owners_assist_charge_intact() {
    for name in ["enhance", "cancel"] {
        let mut s = shared_button(name);
        s.allies[0].stats.speed = 300.;
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        // 预览、取消、再预览，最后施放强化普攻时才扣战技点。
        for (legal, chosen) in [([0, 1], 0), ([2, 3], 3), ([0, 1], 0), ([2, 3], 2)] {
            let d = next_choice(&mut session);
            assert_eq!(d.point, DecisionPoint::NormalTurn);
            assert_eq!(d.legal, legal.map(|action| Operation { actor: 0, action }));
            let id = d.id;
            session
                .submit(
                    id,
                    Some(Operation {
                        actor: 0,
                        action: chosen,
                    }),
                )
                .unwrap();
        }
        let BattleStep::Finished(manual) = session.advance().unwrap() else {
            panic!("expected a completed basic attack")
        };
        let automatic = simulate(&s, 42).unwrap();
        for result in [manual, &automatic] {
            assert_eq!((result.actions, result.ally_skill_points), (1, 0));
            close(
                state(result, UnitId(0)).dynamic_values[&"charges".into()],
                1.,
            );
            close(state(result, UnitId(2)).hp, 900.);
        }
    }
}

#[test]
fn only_the_assist_accepts_a_target_on_a_shared_button() {
    for (name, action) in [("enhance", 0), ("cancel", 3)] {
        let mut s = shared_button(name);
        s.mechanics
            .ally_target_actions
            .insert(UnitId(0), [name.into()].into());
        let op = Operation { actor: 0, action };
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        let id = next_choice(&mut session).id;
        assert!(session
            .legal_primary_targets(id, &op)
            .unwrap()
            .contains(&UnitId(1)));
        session.submit_targeted(id, op.clone(), UnitId(1)).unwrap();
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));

        s.allies[0].stats.speed = 300.;
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        if name == "cancel" {
            let id = next_choice(&mut session).id;
            session
                .submit(
                    id,
                    Some(Operation {
                        actor: 0,
                        action: 0,
                    }),
                )
                .unwrap();
        }
        let id = next_choice(&mut session).id;
        assert!(session.legal_primary_targets(id, &op).is_err());
        #[cfg(feature = "diagnostics")]
        assert!(session
            .optional_primary_targets(id, &op)
            .unwrap()
            .is_empty());
        assert!(session.submit_targeted(id, op.clone(), UnitId(1)).is_err());
        // 错误提交保留原决策，可不带目标重试切档。
        session.submit(id, Some(op)).unwrap();
    }
}

#[test]
fn shared_controls_check_the_next_tier_and_assists_check_charges() {
    for name in ["enhance", "cancel"] {
        let mut s = shared_button(name);
        s.allies[0].stats.speed = 300.;
        s.ally_skill_points.initial = 0;
        let legal = |s: &Scenario| {
            let mut session = BattleSession::new_player(s, 42).unwrap();
            next_choice(&mut session).legal.clone()
        };
        assert_eq!(
            legal(&s),
            [Operation {
                actor: 0,
                action: 1
            }]
        );

        s.ally_skill_points.initial = 1;
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .insert("charges".into(), 0.);
        let result = simulate(&s, 42).unwrap();
        close(state(&result, UnitId(2)).hp, 900.);
        s.allies[0].stats.speed = 100.;
        assert_eq!(
            legal(&s),
            [Operation {
                actor: 1,
                action: 0
            }]
        );
    }
}
