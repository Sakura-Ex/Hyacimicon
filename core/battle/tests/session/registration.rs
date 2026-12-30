//! 执行前登记保留已选动作。登记只占队列位置，轮到施放时再扣费。
mod preparation;

use crate::common::*;
use battle_core::{
    decision::{Decision, DecisionPoint},
    engine::{BattleSession, BattleStep, PreparedBattle},
    model::*,
};

fn table() -> Scenario {
    let mut lead = unit(UnitId(0), 100.);
    lead.actions = vec![action("strike", vec![damage(10., Target::AbilityTarget)])];
    let mut allies = vec![lead];
    for (i, amount) in [(1, 100.), (2, 250.)] {
        let mut unit = unit(UnitId(i), 40.);
        unit.initial_energy = 100.;
        unit.actions.push(Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("ult", vec![damage(amount, Target::AbilityTarget)])
        });
        allies.push(unit);
    }
    let mut s = scenario(allies, vec![vec![unit(UnitId(3), 1.), unit(UnitId(4), 1.)]]);
    s.max_av = 120.;
    s
}

fn decision(session: &mut BattleSession<'_>, expected: DecisionPoint) -> Decision {
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected {expected:?}")
    };
    assert_eq!(d.point, expected);
    d.clone()
}

fn leave_insert(session: &mut BattleSession<'_>) {
    let d = decision(session, DecisionPoint::Insert);
    session.submit(d.id, None).unwrap();
}

fn actor_ids(d: &Decision) -> Vec<usize> {
    d.legal.iter().map(|op| op.actor).collect()
}

fn finish(session: BattleSession<'_>) -> BattleResult {
    session
        .run_with_choices(&mut || false, &mut |point, ops| {
            (point != DecisionPoint::Insert).then(|| ops[0].clone())
        })
        .unwrap()
}

#[test]
fn registration_keeps_the_turn_target_and_each_ultimate_target_in_forks() {
    let s = table();
    let prepared = PreparedBattle::new(&s).unwrap();
    let mut session = prepared.start_player(42).unwrap();
    leave_insert(&mut session);
    let turn = decision(&mut session, DecisionPoint::NormalTurn);
    assert_eq!(actor_ids(&turn), [0, 1, 2]);
    session
        .submit_targeted(turn.id, turn.legal[0].clone(), UnitId(4))
        .unwrap();

    let first = decision(&mut session, DecisionPoint::Insert);
    assert_eq!(actor_ids(&first), [1, 2]);
    assert!(session.submit(turn.id, None).is_err());
    assert!(session
        .submit_targeted(first.id, first.legal[1].clone(), UnitId(0))
        .is_err());
    session
        .submit_targeted(first.id, first.legal[1].clone(), UnitId(3))
        .unwrap();
    let second = decision(&mut session, DecisionPoint::Insert);
    assert_eq!(actor_ids(&second), [1]);
    assert!(second.id > first.id);
    for unit in &second.observation.units {
        close(unit.hp, 1000.);
        if matches!(unit.id, UnitId(1) | UnitId(2)) {
            close(unit.energy, 100.);
        }
    }
    let mut fork = session.fork().unwrap();
    session
        .submit_targeted(second.id, second.legal[0].clone(), UnitId(4))
        .unwrap();
    fork.submit(second.id, None).unwrap();
    for (count, r) in [(3, finish(session)), (2, finish(fork))] {
        assert_eq!(r.actions, count);
        close(state(&r, UnitId(3)).hp, 750.);
        close(
            state(&r, UnitId(4)).hp,
            if count == 3 { 890. } else { 990. },
        );
        close(
            state(&r, UnitId(1)).energy,
            if count == 3 { 0. } else { 100. },
        );
        close(state(&r, UnitId(2)).energy, 0.);
    }
}

#[test]
fn action_permission_filters_only_the_registration_before_execution() {
    for allowed in [None, Some(UnitId(2))] {
        let mut s = table();
        let permission = allowed.map_or(InputPermission::Exclusive, |id| {
            InputPermission::HideCustom {
                registrant: Some(id),
            }
        });
        s.mechanics
            .action_input_permissions
            .entry(UnitId(0))
            .or_default()
            .insert("strike".into(), permission);
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        leave_insert(&mut session);
        let turn = decision(&mut session, DecisionPoint::NormalTurn);
        session
            .submit_targeted(turn.id, turn.legal[0].clone(), UnitId(4))
            .unwrap();
        if allowed.is_some() {
            let during = decision(&mut session, DecisionPoint::Insert);
            assert_eq!(actor_ids(&during), [2]);
            assert!(during.observation.units.iter().all(|u| u.hp == 1000.));
            session.submit(during.id, None).unwrap();
        }
        let after = decision(&mut session, DecisionPoint::Insert);
        assert_eq!(actor_ids(&after), [1, 2]);
        close(
            after
                .observation
                .units
                .iter()
                .find(|u| u.id == UnitId(4))
                .unwrap()
                .hp,
            990.,
        );
    }
}

fn controlled_table() -> Scenario {
    let mut s = table();
    s.allies[0].initial_hp = 900.;
    s.waves[0][0].initial_hp = 500.;
    war_buff(&mut s, "confused", &[]);
    s.mechanics.status_rules.insert(
        "confused".into(),
        StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: None,
        },
    );
    s.mechanics.register_trigger(Trigger::new(
        UnitId(3),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "confused".into(),
            target: Target::EnemyLowestHp,
            stacks: battle_core::expression::Expression::Constant { value: 1. },
        }],
    ));
    s
}

#[test]
fn controlled_basic_keeps_the_selected_action_permission_and_target_draw() {
    let only_second = InputPermission::HideCustom {
        registrant: Some(UnitId(2)),
    };
    for (permission, expected) in [
        (InputPermission::Open, &[1, 2][..]),
        (InputPermission::Exclusive, &[]),
        (only_second, &[2]),
    ] {
        let mut s = controlled_table();
        s.mechanics.control_basics.insert("confused".into());
        s.allies[0].actions.push(action(
            "active",
            vec![
                damage(10., Target::AbilityTarget),
                Effect::SelectNextEnemy {
                    target: Target::EnemyLowestHp,
                },
                damage(1., Target::AbilityTarget),
            ],
        ));
        s.mechanics
            .action_replacements
            .insert("confused".into(), vec!["active".into()]);
        s.mechanics
            .action_input_permissions
            .entry(UnitId(0))
            .or_default()
            .insert("active".into(), permission);
        let mut player = BattleSession::new_player(&s, 1).unwrap();
        leave_insert(&mut player);
        if !expected.is_empty() {
            let before = decision(&mut player, DecisionPoint::Insert);
            assert_eq!(actor_ids(&before), expected);
            close(before.observation.units[3].hp, 500.);
            close(before.observation.units[4].hp, 1000.);
            let mut fork = player.fork().unwrap();
            fork.submit_targeted(before.id, before.legal.last().unwrap().clone(), UnitId(4))
                .unwrap();
            let r = finish(fork);
            assert_eq!(r.actions, 2);
            close(state(&r, UnitId(3)).hp, 499.);
            close(state(&r, UnitId(4)).hp, 740.);
            player.submit(before.id, None).unwrap();
        }
        let after = decision(&mut player, DecisionPoint::Insert);
        assert_eq!(actor_ids(&after), [1, 2]);
        close(after.observation.units[3].hp, 499.);
        close(after.observation.units[4].hp, 990.);
        let r = finish(player);
        assert_eq!(r.actions, 1);
        close(state(&r, UnitId(1)).energy, 100.);
        close(state(&r, UnitId(2)).energy, 100.);
    }
}

#[test]
fn fixed_control_uses_the_holders_action_permission() {
    let mut s = controlled_table();
    s.mechanics.control_actions.insert(
        "confused".into(),
        action("forced", vec![damage(15., Target::AbilityTarget)]),
    );
    s.mechanics
        .action_input_permissions
        .entry(UnitId(0))
        .or_default()
        .insert("forced".into(), InputPermission::Exclusive);
    let mut player = BattleSession::new_player(&s, 1).unwrap();
    leave_insert(&mut player);
    let after = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&after), [1, 2]);
    close(
        after.observation.units[1].hp + after.observation.units[2].hp,
        1985.,
    );
}

fn opening_request(s: &mut Scenario, kind: RequestKind, action: Option<&str>) {
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![Effect::Request {
            kind,
            action: action.map(str::to_owned),
            target: Target::SelfUnit,
        }],
        expires_on: None,
        duration: 0,
    });
}

#[test]
fn registration_during_an_extra_turn_keeps_the_owner_and_the_queued_casts() {
    let mut s = table();
    s.max_av = 50.;
    opening_request(&mut s, RequestKind::ExtraTurn, None);
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    leave_insert(&mut player);
    let extra = decision(&mut player, DecisionPoint::ExtraTurn);
    assert_eq!(actor_ids(&extra), [0, 1, 2]);
    player
        .submit_targeted(extra.id, extra.legal[2].clone(), UnitId(3))
        .unwrap();
    let extra = decision(&mut player, DecisionPoint::ExtraTurn);
    assert_eq!(actor_ids(&extra), [0, 1]);
    player
        .submit_targeted(extra.id, extra.legal[0].clone(), UnitId(4))
        .unwrap();
    let registering = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&registering), [1]);
    assert!(registering.observation.units.iter().all(|u| u.hp == 1000.));
    player
        .submit_targeted(registering.id, registering.legal[0].clone(), UnitId(4))
        .unwrap();
    let r = finish(player);
    assert_eq!(r.actions, 3);
    close(state(&r, UnitId(3)).hp, 750.);
    close(state(&r, UnitId(4)).hp, 890.);
}

#[test]
fn cancellation_between_registrations_stops_before_the_next_choice() {
    let mut s = table();
    s.ally_skill_points.initial = 1;
    s.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        sp_cost: 1,
        ..action("counter", vec![damage(30., Target::AllEnemies)])
    });
    opening_request(&mut s, RequestKind::FollowUp, Some("counter"));
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    leave_insert(&mut player);
    let first = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&first), [1, 2]);
    let fork = player.fork().unwrap();
    player
        .submit(first.id, Some(first.legal[0].clone()))
        .unwrap();
    let BattleStep::Finished(stepped) = player.advance_cancellable(&mut || true).unwrap() else {
        panic!("asked for a second registration after cancellation");
    };

    let cancel = std::cell::Cell::new(false);
    let mut calls = 0;
    let continuous = fork
        .run_with_choices(&mut || cancel.get(), &mut |point, ops| {
            assert_eq!(point, DecisionPoint::Insert);
            calls += 1;
            cancel.set(true);
            Some(ops[0].clone())
        })
        .unwrap();
    assert_eq!(calls, 1);
    for r in [stepped, &continuous] {
        assert_eq!(r.termination, Termination::Cancelled);
        assert_eq!((r.actions, r.ally_skill_points), (0, 1));
        close(state(r, UnitId(1)).energy, 100.);
        close(state(r, UnitId(2)).energy, 100.);
        close(state(r, UnitId(3)).hp, 1000.);
    }
}

#[test]
fn follow_up_runs_before_registered_ultimate_and_cancel_preserves_payment() {
    let mut s = table();
    s.max_av = 50.;
    s.max_actions = 2;
    s.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("counter", vec![damage(30., Target::AllEnemies)])
    });
    opening_request(&mut s, RequestKind::FollowUp, Some("counter"));
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    leave_insert(&mut player);
    let first = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&first), [1, 2]);
    assert!(first.observation.units.iter().all(|u| u.hp == 1000.));
    player
        .submit_targeted(first.id, first.legal[0].clone(), UnitId(3))
        .unwrap();
    let next = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&next), [2]);
    let mut cancelled = player.fork().unwrap();
    let BattleStep::Finished(r) = cancelled.advance_cancellable(&mut || true).unwrap() else {
        panic!("cancelled before resuming");
    };
    assert_eq!(r.actions, 0);
    close(state(r, UnitId(1)).energy, 100.);
    player.submit(next.id, None).unwrap();
    let after = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&after), [2]);
    close(
        after
            .observation
            .units
            .iter()
            .find(|u| u.id == UnitId(3))
            .unwrap()
            .hp,
        970.,
    );
    let r = finish(player);
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(3)).hp, 870.);
    close(state(&r, UnitId(4)).hp, 970.);
}

fn summon_scene(immediate: bool, permission: InputPermission) -> Scenario {
    let mut s = table();
    s.max_av = 60.;
    s.max_actions = 2;
    s.waves[0].truncate(1);
    s.allies[2].initial_energy = 0.;
    s.allies[2].actions[1].effects = vec![damage(200., Target::AllEnemies)];
    let owner = if immediate { UnitId(2) } else { UnitId(0) };
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "axis".into(),
        owner,
        speed: if immediate { 1. } else { 200. },
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("burst", vec![damage(40., Target::EnemyLowestHp)])
        },
    });
    s.mechanics
        .action_input_permissions
        .entry(owner)
        .or_default()
        .insert("burst".into(), permission);
    if immediate {
        s.mechanics.controlled_summons.insert("axis".into(), true);
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![Effect::ControlSummon {
                id: "axis".into(),
                active: true,
                immediate: true,
            }],
        ));
    }
    // 剩余一个动作额度，施放前登记的终结技先于结束监听的请求入队。
    s.mechanics.register_trigger(Trigger {
        subject: None,
        action: Some("burst".into()),
        ..Trigger::new(
            UnitId(2),
            BattleEvent::ActionEnd,
            vec![Effect::Request {
                kind: RequestKind::FreeUltimate,
                action: Some("ult".into()),
                target: Target::SelfUnit,
            }],
        )
    });
    s
}

#[test]
fn a_blocked_summon_cannot_offer_registration_before_casting() {
    for permission in [InputPermission::Open, InputPermission::Exclusive] {
        let mut s = summon_scene(true, permission);
        let blocked = timed_status(
            &mut s,
            "blocked",
            StatusKind::Control,
            1,
            &[battle_core::modifiers::Property::SummonRequiresUncontrolledOwner],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(2),
            BattleEvent::BattleStart,
            vec![blocked],
        ));
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        leave_insert(&mut player);
        let BattleStep::Finished(r) = player.advance().unwrap() else {
            panic!("blocked summon reopened registration")
        };
        assert_eq!(r.actions, 0);
        close(state(r, UnitId(1)).energy, 100.);
    }
}

#[test]
fn summon_registration_uses_the_owner_and_cast_before_queueing() {
    use InputPermission::{Exclusive, HideCustom, Open};
    let only = |id| HideCustom {
        registrant: Some(UnitId(id)),
    };
    for immediate in [false, true] {
        let cases = [
            (Open, true),
            (Exclusive, false),
            (only(0), false),
            (only(1), true),
        ];
        for (panel, early) in cases {
            let s = summon_scene(immediate, panel);
            let mut player = BattleSession::new_player(&s, 42).unwrap();
            leave_insert(&mut player);
            let d = decision(&mut player, DecisionPoint::Insert);
            assert_eq!(actor_ids(&d), [1]);
            close(d.observation.now, if immediate { 0. } else { 50. });
            close(d.observation.units[3].hp, if early { 1000. } else { 960. });
            let declined = player.fork().unwrap();
            player
                .submit_targeted(d.id, d.legal[0].clone(), UnitId(3))
                .unwrap();
            let r = finish(player);
            assert_eq!(r.actions, 2);
            close(state(&r, UnitId(3)).hp, if early { 860. } else { 760. });
            close(state(&r, UnitId(1)).energy, if early { 0. } else { 100. });
            close(state(&finish(declined), UnitId(3)).hp, 760.);
        }
    }
}

#[test]
fn a_registration_between_performers_waits_for_the_entire_moment() {
    let mut s = table();
    s.max_av = 75.;
    let mut performers = vec![];
    for (i, amount) in [(1, 10.), (2, 40.)] {
        s.allies[i].actions.push(Action {
            kind: ActionKind::Elation,
            ..action("perform", vec![damage(amount, Target::AllEnemies)])
        });
        performers.push(AhaPerformer {
            owner: UnitId(i),
            number: i as u32,
            action: "perform".into(),
            promoted_action: None,
        });
    }
    // 后一名参演者回能时，登记者仍满能量。若提前施放，战后会多出 30 点。
    s.allies[2]
        .actions
        .last_mut()
        .unwrap()
        .effects
        .push(Effect::Energy {
            target: Target::AllAllies,
            amount: 30.,
        });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 200.,
        base_damage: 1.,
        performers,
        ..Default::default()
    });
    s.allies[2].initial_energy = 0.;
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    leave_insert(&mut player);
    let before = decision(&mut player, DecisionPoint::Insert);
    close(before.observation.now, 50.);
    assert!(before.observation.units.iter().all(|u| u.hp == 1000.));
    player.submit(before.id, None).unwrap();
    let between = decision(&mut player, DecisionPoint::Insert);
    close(
        between
            .observation
            .units
            .iter()
            .find(|u| u.id == UnitId(4))
            .unwrap()
            .hp,
        990.,
    );
    let mut fork = player.fork().unwrap();
    player
        .submit_targeted(between.id, between.legal[0].clone(), UnitId(3))
        .unwrap();
    fork.submit(between.id, None).unwrap();
    for (registered, result) in [(true, finish(player)), (false, finish(fork))] {
        assert_eq!(result.actions, if registered { 2 } else { 1 });
        close(
            state(&result, UnitId(3)).hp,
            if registered { 850. } else { 950. },
        );
        close(state(&result, UnitId(4)).hp, 950.);
        close(
            state(&result, UnitId(1)).energy,
            if registered { 0. } else { 100. },
        );
    }
}

#[test]
fn a_reused_preparation_applies_its_panel_until_the_selected_turn_finishes() {
    let mut s = table();
    s.ally_skill_points.initial = 3;
    for (name, registrant) in [("setup_a", UnitId(1)), ("setup_b", UnitId(2))] {
        s.allies[0].actions.push(Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action(
                name,
                vec![
                    Effect::PrepareSkill {
                        max_uses_per_turn: 2,
                        count_free_sp: false,
                    },
                    Effect::Energy {
                        target: Target::SelfUnit,
                        amount: 1.,
                    },
                ],
            )
        });
        s.mechanics
            .action_input_permissions
            .entry(UnitId(0))
            .or_default()
            .insert(
                name.into(),
                InputPermission::HideCustom {
                    registrant: Some(registrant),
                },
            );
    }
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    leave_insert(&mut player);
    for index in [1, 2, 1] {
        let turn = decision(&mut player, DecisionPoint::NormalTurn);
        let input = turn
            .legal
            .iter()
            .find(|op| op.actor == 0 && op.action == index)
            .unwrap()
            .clone();
        player.submit(turn.id, Some(input)).unwrap();
        let before = decision(&mut player, DecisionPoint::Insert);
        assert_eq!(actor_ids(&before), [index]);
        player.submit(before.id, None).unwrap();
        let resume = decision(&mut player, DecisionPoint::NormalTurn);
        assert_eq!(
            actor_ids(&resume)
                .into_iter()
                .filter(|&i| i != 0)
                .collect::<Vec<_>>(),
            [index]
        );
    }
    let turn = decision(&mut player, DecisionPoint::NormalTurn);
    let op = turn.legal.iter().find(|op| op.actor == 1).unwrap().clone();
    player.submit_targeted(turn.id, op, UnitId(3)).unwrap();
    let resume = decision(&mut player, DecisionPoint::NormalTurn);
    assert_eq!(actor_ids(&resume), [0]);
    assert!(resume.observation.units.iter().all(|u| u.hp == 1000.));
    player
        .submit_targeted(resume.id, resume.legal[0].clone(), UnitId(4))
        .unwrap();
    let after = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&after), [2]);
    let r = finish(player);
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(0)).energy, 3.);
    close(state(&r, UnitId(3)).hp, 900.);
    close(state(&r, UnitId(4)).hp, 990.);
}
