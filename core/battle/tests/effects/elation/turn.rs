//! 临时额度先于回合开始事件入账，在回合结束事件后回收。
use super::*;

fn request(bonus: ElationTurnBonus) -> Effect {
    Effect::RequestElationTurn {
        target: Target::SelfUnit,
        priority: InsertActionPriority::Normal,
        bonus,
    }
}

fn turn() -> Scenario {
    let mut s = stage();
    s.waves[0][0].stats.speed = 1.;
    s.max_actions = 10;
    s.max_av = 110.;
    s.mechanics.banger_guards.insert(HOLDER, guard());
    s.allies[0].actions[0] = action(
        "measure",
        vec![
            record(
                "banger",
                Expression::TargetBanger {
                    target: Target::SelfUnit,
                },
            ),
            record(
                "points",
                Expression::Field {
                    field: FieldValue::Punchlines,
                },
            ),
        ],
    );
    s
}

fn grant() -> ElationTurnBonus {
    ElationTurnBonus {
        punchlines: 10.,
        banger: 24.,
        promoted_punchline_retention: 0.5,
        promoted_banger_retention: 0.25,
    }
}

#[test]
fn generic_resource_receipts_preserve_temporary_credit_order_and_personal_cap() {
    use ResourceChangeField::{After, Overflow};
    use ResourceOperation::{Add, Set, Subtract};
    let mut s = turn();
    let personal = Resource::Target {
        target: Target::SelfUnit,
        kind: UnitResource::Banger,
    };
    let change = |resource, operation, value, on_result| Effect::ChangeResource {
        resource,
        operation,
        amount: Expression::Constant { value },
        on_result,
    };
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![request(grant())],
    ));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::ExtraTurnStart,
        vec![
            change(
                personal.clone(),
                Add,
                5.,
                vec![record("overflow", Overflow.read())],
            ),
            change(
                personal.clone(),
                Subtract,
                10.,
                vec![record("retained", After.read())],
            ),
            change(
                Resource::Punchlines,
                Set,
                8.,
                vec![record("punchlines", After.read())],
            ),
            change(
                Resource::Punchlines,
                Add,
                2.,
                vec![record("added", After.read())],
            ),
            record("cap", personal.read(ResourceField::Maximum)),
        ],
    ));
    let result = simulate(&s, 17).unwrap();
    for (name, expected) in [
        ("overflow", 5.),
        ("retained", 30.),
        ("punchlines", 8.),
        ("added", 10.),
        ("cap", 40.),
        ("points", 3.),
        ("banger", 20.),
    ] {
        close(read(&result, name), expected);
    }
}

#[test]
fn the_end_listener_sees_the_unspent_credit_and_normal_gains_survive_reclaim() {
    for promoted in [false, true] {
        let mut s = turn();
        if promoted {
            let effect = promotion(&mut s);
            s.mechanics.register_trigger(Trigger::new(
                ALLY,
                BattleEvent::BattleStart,
                vec![effect],
            ));
        }
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            BattleEvent::BattleStart,
            vec![request(grant())],
        ));
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            BattleEvent::ExtraTurnStart,
            vec![
                record(
                    "opening",
                    Expression::Field {
                        field: FieldValue::Banger,
                    },
                ),
                record(
                    "loan",
                    Expression::Field {
                        field: FieldValue::Punchlines,
                    },
                ),
                Effect::SpendPunchlines {
                    amount: 3,
                    result: "paid".into(),
                },
                Effect::GainPunchlines { amount: 2. },
            ],
        ));
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            BattleEvent::ExtraTurnEnd,
            vec![
                record(
                    "closing",
                    Expression::TargetBanger {
                        target: Target::SelfUnit,
                    },
                ),
                record(
                    "available",
                    Expression::Field {
                        field: FieldValue::Punchlines,
                    },
                ),
            ],
        ));
        let r = simulate(&s, 17).unwrap();
        assert_eq!(r.actions, 2);
        let starting = if promoted { 2. } else { 1. };
        let balance = if promoted { 44. } else { 40. };
        close(read(&r, "opening"), balance);
        close(read(&r, "loan"), starting + 10.);
        close(read(&r, "paid"), 3.);
        close(read(&r, "closing"), balance);
        close(read(&r, "available"), starting + 9.);
        // 保留量按实际授予量计算，先扣已花的三点笑点。
        close(
            read(&r, "points"),
            starting + 2. + if promoted { 2. } else { 0. },
        );
        close(read(&r, "banger"), if promoted { 26. } else { 20. });
    }
}

#[test]
fn only_the_latest_request_from_the_same_source_keeps_its_credit() {
    let mut s = turn();
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![
            request(grant()),
            request(ElationTurnBonus {
                banger: 3.,
                punchlines: 2.,
                ..Default::default()
            }),
        ],
    ));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::ExtraTurnStart,
        vec![Effect::DynamicEnergy {
            amount: Expression::Field {
                field: FieldValue::Banger,
            },
            target: Target::SelfUnit,
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 3);
    close(state(&r, HOLDER).energy, 43.);
    close(read(&r, "banger"), 20.);
    close(read(&r, "points"), 1.);
}

#[test]
fn guard_spends_the_temporary_balance_before_stored_banger() {
    // 20 点常驻加 20 点临时。分别消耗 12 点和 24 点，随后另获 4 点常驻。
    for (amount, remaining, stored) in [(60., 28., 24.), (120., 16., 20.)] {
        let mut s = turn();
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            BattleEvent::BattleStart,
            vec![request(grant())],
        ));
        s.mechanics.register_trigger(Trigger::new(
            FOE,
            BattleEvent::ExtraTurnStart,
            vec![damage(amount, Target::AllEnemies)],
        ));
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            BattleEvent::ExtraTurnEnd,
            vec![
                record(
                    "closing",
                    Expression::Field {
                        field: FieldValue::Banger,
                    },
                ),
                Effect::GainBanger { amount: 4. },
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, HOLDER).hp, 1000. - amount / 2.);
        close(state(&r, ALLY).hp, 1000. - amount / 2.);
        close(read(&r, "closing"), remaining);
        close(read(&r, "banger"), stored);
    }
}

#[test]
fn revival_during_the_extra_turn_keeps_only_ordinary_resources() {
    let mut s = turn();
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![request(grant())],
    ));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::ExtraTurnStart,
        vec![
            record(
                "lent",
                Expression::Field {
                    field: FieldValue::Banger,
                },
            ),
            Effect::GainPunchlines { amount: 2. },
            Effect::SetHpFraction {
                fraction: 0.,
                target: Target::SelfUnit,
            },
        ],
    ));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::Revive,
        vec![
            record(
                "on_revive",
                Expression::Field {
                    field: FieldValue::Banger,
                },
            ),
            record(
                "team",
                Expression::Field {
                    field: FieldValue::Punchlines,
                },
            ),
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, HOLDER).hp, 500.);
    close(read(&r, "lent"), 40.);
    close(read(&r, "on_revive"), 20.);
    close(read(&r, "team"), 3.);
    close(read(&r, "banger"), 20.);
    close(read(&r, "points"), 3.);
}

#[test]
fn invalid_credit_is_rejected_before_queueing() {
    let mut s = turn();
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![request(ElationTurnBonus {
            promoted_banger_retention: 1.01,
            ..grant()
        })],
    ));
    let err = simulate(&s, 1).unwrap_err();
    assert!(err.contains("invalid extra turn elation bonus"), "{err}");
}

#[test]
fn increasing_a_fractional_balance_writes_the_exact_requested_value() {
    let mut s = turn();
    let personal = Resource::Target {
        target: Target::SelfUnit,
        kind: UnitResource::Banger,
    };
    s.mechanics
        .banger_guards
        .get_mut(&HOLDER)
        .unwrap()
        .max_banger = 0.9;
    let set = |resource, value, on_result| Effect::ChangeResource {
        resource,
        operation: ResourceOperation::Set,
        amount: Expression::Constant { value },
        on_result,
    };
    s.allies[0].actions[0] = action(
        "measure",
        vec![
            set(Resource::Punchlines, 0.2, vec![]),
            set(
                Resource::Punchlines,
                0.9,
                vec![record("points", ResourceChangeField::After.read())],
            ),
            set(personal.clone(), 0.3, vec![]),
            set(
                personal.clone(),
                0.9,
                vec![record("got", ResourceChangeField::After.read())],
            ),
            record("live", personal.read(ResourceField::Amount)),
        ],
    );
    let r = simulate(&s, 17).unwrap();
    assert_eq!(
        (read(&r, "points"), read(&r, "got"), read(&r, "live")),
        (0.9, 0.9, 0.9)
    );
}
