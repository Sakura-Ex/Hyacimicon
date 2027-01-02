//! 共享时刻只在最后一次施放、好活发放和下一轮笑点入账后收尾。
use super::*;
use battle_core::{decision::DecisionPoint, engine::BattleStep};

fn observe_end(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::AhaMomentEnd,
        vec![
            Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            },
            record(
                "available",
                Expression::Field {
                    field: FieldValue::Punchlines,
                },
            ),
            record(
                "earned",
                Expression::Field {
                    field: FieldValue::Banger,
                },
            ),
        ],
    ));
}

#[test]
fn resuming_on_the_next_wave_settles_a_single_moment() {
    for extra in [false, true] {
        let mut s = stage();
        s.max_av = 40.;
        s.max_actions = 10;
        s.mechanics.aha_moment.as_mut().unwrap().speed = 300.;
        s.allies[0].actions[1].effects = vec![damage(1100., Target::AllEnemies)];
        register_performer(&mut s, ALLY, vec![Effect::GainPunchlines { amount: 5. }]);
        s.waves.push(vec![unit(UnitId(3), 1.)]);
        if extra {
            s.mechanics.aha_moment.as_mut().unwrap().speed = 1.;
            s.mechanics.register_trigger(Trigger::new(
                HOLDER,
                BattleEvent::BattleStart,
                vec![Effect::ExtraMoment { punchlines: 12. }],
            ));
        }
        observe_end(&mut s);
        let result = simulate(&s, 42).unwrap();
        close(state(&result, FOE).hp, 0.);
        close(state(&result, HOLDER).energy, 1.);
        // 常规时刻消耗 2 + 5 点，额外时刻保留余额。两者都为下一轮补入 2 点。
        close(read(&result, "available"), if extra { 9. } else { 2. });
        close(read(&result, "earned"), if extra { 32. } else { 27. });
    }
}

fn opening_cast() -> Scenario {
    let mut s = stage();
    s.max_av = 60.;
    s.max_actions = 5;
    s.mechanics.aha_moment.as_mut().unwrap().speed = 200.;
    s.waves[0][0].stats.speed = 1.;
    s.waves[0][0].initial_hp = 5.;
    s.waves[0].push(unit(UnitId(3), 1.));
    s.allies[0].actions[1].effects = vec![damage(10., Target::AllEnemies)];
    s
}

fn two_casts() -> Scenario {
    let mut s = opening_cast();
    register_performer(&mut s, ALLY, vec![damage(70., Target::AllEnemies)]);
    s
}

fn without_ultimates(s: &Scenario) -> [BattleResult; 3] {
    let normal = BattleSession::new(s, 42)
        .unwrap()
        .run_with_choices(&mut || false, &mut |point, legal| {
            assert_eq!(point, DecisionPoint::Insert);
            assert!(legal.is_empty());
            None
        })
        .unwrap();
    let mut player = BattleSession::new_player(s, 42).unwrap();
    assert!(matches!(player.advance().unwrap(), BattleStep::Finished(_)));
    [
        simulate(s, 42).unwrap(),
        normal,
        player.into_result().unwrap(),
    ]
}

#[test]
fn only_a_cleared_field_needs_reinforcements_between_performers() {
    let mut s = two_casts();
    s.mechanics.queue_capacity = Some(2);
    s.waves[0].push(unit(UnitId(4), 1.));
    for (hp, reserve_hp) in [(5., 930.), (1000., 1000.)] {
        s.waves[0][1].initial_hp = hp;
        for result in without_ultimates(&s) {
            assert_eq!(result.actions, 1);
            close(state(&result, UnitId(4)).hp, reserve_hp);
        }
    }
}

#[test]
fn phase_and_wave_changes_supply_targets_before_the_next_performer() {
    for phase in [true, false] {
        let mut s = two_casts();
        let target = if phase {
            s.mechanics.enemy_phases.insert(
                FOE,
                vec![EnemyPhase {
                    max_hp: 1000.,
                    ..Default::default()
                }],
            );
            FOE
        } else {
            let next = s.waves[0].pop().unwrap();
            s.waves.push(vec![next]);
            UnitId(3)
        };
        for result in without_ultimates(&s) {
            assert_eq!(result.actions, 1);
            close(state(&result, target).hp, 930.);
        }
    }
}

#[test]
fn wave_entry_waits_for_action_end_and_resumes_only_the_remaining_performer() {
    let mut s = two_casts();
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    // 首击清场。余段仍属于第一波，结算收益和动作结束监听后才换波。
    let first = &mut s.allies[0].actions[1];
    first.effects.push(damage(90., Target::AllEnemies));
    first.energy_gain = 3.;
    s.mechanics.register_trigger(Trigger {
        subject: Some(HOLDER.into()),
        uses: 1,
        ..Trigger::new(
            HOLDER,
            BattleEvent::ActionEnd,
            vec![
                Effect::Energy {
                    amount: 5.,
                    target: Target::SelfUnit,
                },
                request_performance(Target::SelfUnit),
            ],
        )
    });
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::WaveStart,
        vec![record(
            "entry_energy",
            Expression::TargetEnergy {
                target: Target::SelfUnit,
            },
        )],
    ));

    for result in without_ultimates(&s) {
        close(read(&result, "entry_energy"), 8.);
        // 旧波次结尾申请的独立欢愉技已撤销。原时刻的下一人仍按原额度施放。
        assert_eq!(result.actions, 1);
        close(state(&result, UnitId(3)).hp, 930.);
    }
}

#[test]
fn death_rattles_wait_for_the_next_performer_while_an_enemy_survives() {
    let mut s = two_casts();
    s.allies[1].initial_hp = 5.;
    s.waves[0][0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("rattle", vec![damage(10., Target::AllEnemies)])
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(FOE.into()),
        uses: 1,
        ..Trigger::new(
            FOE,
            BattleEvent::DeathRattle,
            vec![Effect::RequestUntargetedDeathRattle {
                action: "rattle".into(),
            }],
        )
    });
    for result in without_ultimates(&s) {
        assert_eq!(result.actions, 2);
        close(state(&result, ALLY).hp, 0.);
        close(state(&result, UnitId(3)).hp, 920.);
    }
}

#[test]
fn registration_before_the_finale_preserves_the_field_in_forks() {
    let mut s = opening_cast();
    promotion(&mut s);
    s.allies[1].actions[1].effects = vec![damage(70., Target::AllEnemies)];
    let middle = UnitId(2);
    s.allies.push(unit(middle, 1.));
    register_performer(
        &mut s,
        middle,
        vec![
            damage(10., Target::AllEnemies),
            Effect::Energy {
                amount: 100.,
                target: Target::AllAllies,
            },
        ],
    );
    for ally in &mut s.allies[..2] {
        ally.actions.push(Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("ult", vec![damage(1., Target::AllEnemies)])
        });
    }
    // 中间一击击倒首个敌人并开放两人的登记。后备应在压轴结束后才入场。
    s.waves[0][0].initial_hp = 15.;
    s.mechanics.queue_capacity = Some(2);
    s.waves[0].push(unit(UnitId(5), 1.));
    number_enemies(&mut s);
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    let BattleStep::Decision(d) = player.advance().unwrap() else {
        panic!("expected registration before the finale");
    };
    assert_eq!(d.point, DecisionPoint::Insert);
    assert_eq!(d.legal.len(), 2);
    let (id, first) = (d.id, d.legal[0].clone());
    let mut declined = player.fork().unwrap();
    declined.submit(id, None).unwrap();
    player.submit(id, Some(first)).unwrap();
    let BattleStep::Decision(next) = player.advance().unwrap() else {
        panic!("expected the second registration");
    };
    assert_eq!(next.point, DecisionPoint::Insert);
    assert_eq!(next.legal.len(), 1);
    let mut cancelled = player.fork().unwrap();
    let BattleStep::Finished(snapshot) = cancelled.advance_cancellable(&mut || true).unwrap()
    else {
        panic!("expected cancellation before the finale");
    };
    assert_eq!(snapshot.termination, Termination::Cancelled);
    close(state(snapshot, UnitId(4)).hp, 980.);
    assert!(snapshot.units.iter().all(|u| u.id != UnitId(5)));
    for (session, actions, survivor_hp, reserve_hp) in
        [(player, 2, 909., 999.), (declined, 1, 910., 1000.)]
    {
        let result = session
            .run_with_choices(&mut || false, &mut |_, _| None)
            .unwrap();
        assert_eq!(result.actions, actions);
        close(state(&result, UnitId(4)).hp, survivor_hp);
        close(state(&result, UnitId(5)).hp, reserve_hp);
    }
}

#[test]
fn separate_elation_cast_does_not_end_a_shared_moment() {
    let mut s = stage();
    s.max_av = 40.;
    s.max_actions = 10;
    s.allies[0].actions[1].effects = vec![Effect::Energy {
        amount: 10.,
        target: Target::SelfUnit,
    }];
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![Effect::RequestElation {
            target: Target::SelfUnit,
            punchlines: 8.,
            promoted_multiplier: 1.,
            promoted_share: 0.,
        }],
    ));
    observe_end(&mut s);
    let result = simulate(&s, 42).unwrap();
    close(state(&result, HOLDER).energy, 10.);
    assert!(!state(&result, HOLDER)
        .dynamic_values
        .contains_key(&"earned".into()));
}

fn request_performance(target: Target) -> Effect {
    Effect::RequestElation {
        target,
        punchlines: 8.,
        promoted_multiplier: 1.,
        promoted_share: 0.25,
    }
}

#[test]
fn pending_elation_expires_on_wave_change_and_survives_phase_change() {
    for pending in [
        request_performance(Target::SelfUnit),
        Effect::ExtraMoment { punchlines: 8. },
    ] {
        for phase in [true, false] {
            let mut s = stage();
            s.max_av = 40.;
            s.max_actions = 10;
            s.allies[0].actions[1].effects = vec![damage(31., Target::AllEnemies)];
            if phase {
                s.mechanics.enemy_phases.insert(
                    FOE,
                    vec![EnemyPhase {
                        max_hp: 1000.,
                        ..Default::default()
                    }],
                );
            } else {
                s.waves.push(vec![unit(UnitId(3), 1.)]);
            }
            s.mechanics.register_trigger(Trigger::new(
                HOLDER,
                BattleEvent::BattleStart,
                vec![pending.clone(), damage(1200., Target::AllEnemies)],
            ));
            let r = simulate(&s, 42).unwrap();
            if phase {
                close(state(&r, FOE).hp, 969.);
                assert_eq!(r.actions, 1);
            } else {
                close(state(&r, UnitId(3)).hp, 1000.);
                assert_eq!(r.actions, 0);
            }
        }
    }
}

#[test]
fn promoted_cast_keeps_its_finale_but_drops_the_next_request_on_wave_change() {
    let mut s = stage();
    s.max_av = 40.;
    s.max_actions = 10;
    let promote = promotion(&mut s);
    s.allies[0].actions[1].effects = vec![damage(1000., Target::AllEnemies)];
    s.allies[1].actions[1].effects = vec![Effect::SplitMomentDamage { ratio: 0.9 }];
    s.waves.push(vec![unit(UnitId(3), 1.)]);
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![promote]));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BuffApplied,
        vec![
            request_performance(Target::EventTarget),
            request_performance(Target::SelfUnit),
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    // 前置欢愉技清场，压轴只分摊它的 25% 伤害。后续的独立请求随旧波次撤销。
    close(state(&r, FOE).hp, 0.);
    close(state(&r, UnitId(3)).hp, 750.);
    assert_eq!(r.actions, 2);
}

#[test]
fn resuming_a_moment_does_not_start_its_next_countdown_early() {
    for extra in [false, true] {
        for on_end in [false, true] {
            let mut s = stage();
            s.max_av = 80.;
            s.max_actions = 5;
            s.waves[0][0].stats.speed = 1.;
            s.mechanics.aha_moment.as_mut().unwrap().speed = 200.;
            s.allies[0].actions[1].effects = vec![damage(10., Target::AllEnemies)];
            let advance = Effect::AdvanceMoment { fraction: 0.5 };
            let mut second = vec![damage(10., Target::AllEnemies)];
            if on_end {
                s.mechanics.register_trigger(Trigger::new(
                    HOLDER,
                    BattleEvent::AhaMomentEnd,
                    vec![advance],
                ));
            } else {
                second.push(advance);
            }
            register_performer(&mut s, ALLY, second);
            if extra {
                s.mechanics.register_trigger(Trigger::new(
                    HOLDER,
                    BattleEvent::BattleStart,
                    vec![Effect::ExtraMoment { punchlines: 8. }],
                ));
            }
            // 常规时刻在 50 AV 行动。额外时刻提前常规轴，两次行动分别落在 25、75 AV。
            let player = BattleSession::new_player(&s, 42)
                .unwrap()
                .run_with_choices(&mut || false, &mut |_, _| None)
                .unwrap();
            for r in [simulate(&s, 42).unwrap(), player] {
                assert_eq!(r.actions, if extra { 3 } else { 1 });
                close(state(&r, FOE).hp, if extra { 940. } else { 980. });
            }
        }
    }
}
