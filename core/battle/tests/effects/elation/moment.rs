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
