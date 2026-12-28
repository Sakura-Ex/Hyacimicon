//! 共享时刻只在最后一次施放、好活发放和下一轮笑点入账后收尾。
use super::*;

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
