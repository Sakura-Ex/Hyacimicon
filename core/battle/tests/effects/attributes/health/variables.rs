//! 变量结算先更新受影响单位的速度和生命上限，再判断有序追击和付款响应。
use super::*;
use battle_core::expression::TargetHealthField;

const OWNER: UnitId = UnitId(0);

fn variable(key: &str) -> E {
    E::Variable { key: key.into() }
}

fn observe(s: &mut Scenario, key: &str) {
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            OWNER,
            key,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 0.,
            }],
        ));
}

fn ordered_scene(initial: f64, next: f64) -> Scenario {
    let mut s = setup();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("mark", vec![damage(20., Target::AbilityTarget)])
    });
    s.max_av = 50.;
    let target = Target::ContextTarget;
    let hp = |field| E::TargetHealth { target, field };
    let less = |left, right| Condition::Compare {
        left,
        comparison: Comparison::Less,
        right,
    };
    let speed = E::TargetAttribute {
        target,
        stat: Speed,
        read: Read::Total,
    };
    let limit = hp(TargetHealthField::MaxHp);
    // 两个端点都合格。若读到新速度和旧上限，先受击者会被移到队尾。
    let either = if next > initial {
        vec![less(speed, num(100.)), less(num(1000.), limit)]
    } else {
        vec![less(num(100.), speed), less(limit, num(1500.))]
    };
    let eligible = Condition::All {
        conditions: vec![
            less(hp(TargetHealthField::Hp), num(1000.)),
            Condition::Any { conditions: either },
        ],
    };
    s.mechanics.persistent_listeners.push(PersistentListener {
        owner: OWNER,
        condition: Condition::HasSelectableEnemy,
        response: PersistentResponse::Ordered {
            action: "mark".into(),
            kind: RequestKind::FollowUp,
            side: TargetSide::Opposing,
            row: None,
            eligible: Box::new(eligible),
            source: OrderedSource::State,
        },
    });
    let hit = |slot, effects| Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    };
    s.mechanics
        .dynamic_values
        .insert(OWNER, [("pace".into(), initial)].into());
    let boost = apply_to(
        &mut s,
        "boost",
        Property::conversion(Speed),
        variable("pace"),
        target,
    );
    let threshold = speed_threshold(&mut s, target);
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::WaveStart,
        vec![
            hit(1, vec![boost, threshold, damage(10., target)]),
            hit(0, vec![damage(10., target)]),
            save("pace", num(next)),
        ],
    ));
    s
}

#[test]
fn ordered_follow_up_keeps_the_first_eligible_target_across_speed_thresholds() {
    for (initial, next, limit) in [(0., 200., 1500.), (200., 0., 1000.)] {
        let mut s = ordered_scene(initial, next);
        for listen in [false, true] {
            if listen {
                observe(&mut s, "pace");
            }
            let r = simulate(&s, 1).unwrap();
            let first = state(&r, UnitId(2));
            assert_eq!((first.speed, first.max_hp), (1. + next, limit));
            assert_eq!(
                (state(&r, UnitId(1)).hp, first.hp),
                (990., 970.),
                "initial={initial}, listen={listen}"
            );
        }
    }
}

#[test]
fn hp_changes_preserve_qualification_across_speed_thresholds() {
    for (before, after, effect) in [
        (100., 1000., fill()),
        (
            100.,
            1000.,
            Effect::SetHpFraction {
                target: Target::SelfUnit,
                fraction: 1.,
            },
        ),
        (1000., 100., pay(0.9)),
    ] {
        let mut s = ordered_scene(before, after);
        s.allies[0].initial_hp = before;
        let hp = E::TargetHealth {
            target: Target::SelfUnit,
            field: TargetHealthField::Hp,
        };
        s.mechanics
            .modifier_definitions
            .get_mut("boost")
            .unwrap()
            .properties[0]
            .value = times(hp, 0.2);
        s.mechanics.triggers.last_mut().unwrap().effects[2] = effect;
        for listen in [false, true] {
            if listen {
                s.mechanics.register_trigger(Trigger::new(
                    OWNER,
                    BattleEvent::HpChanged,
                    vec![Effect::Energy {
                        target: Target::SelfUnit,
                        amount: 0.,
                    }],
                ));
            }
            let r = simulate(&s, 1).unwrap();
            let first = state(&r, UnitId(2));
            close(state(&r, OWNER).hp, after);
            let panel = if after > before {
                (201., 1500.)
            } else {
                (21., 1000.)
            };
            assert_eq!((first.speed, first.max_hp), panel);
            assert_eq!(
                (state(&r, UnitId(1)).hp, first.hp),
                (990., 970.),
                "before={before}, listen={listen}"
            );
        }
    }
}

fn guard_scene() -> Scenario {
    let mut s = setup();
    s.allies[0].initial_hp = 1000.;
    s.mechanics.ally_positions = vec![BattlePosition::Line {
        row: BattleRow::Front,
        slot: 0,
    }];
    s.mechanics
        .dynamic_values
        .insert(OWNER, [("meter".into(), 10.), ("used".into(), 0.)].into());
    s.mechanics.front_lethal_guards.insert(
        OWNER,
        FrontLethalGuard {
            resource: "meter".into(),
            used: "used".into(),
            cost: 4.,
            after_payment: vec![save("paid", E::MaxHp)],
        },
    );
    let speed = apply(
        &mut s,
        "pace",
        Property::conversion(Speed),
        times(variable("meter"), 6.),
    );
    let threshold = speed_threshold(&mut s, Target::SelfUnit);
    s.allies[0].actions = vec![action(
        "guard",
        vec![
            speed,
            threshold,
            save("opening", E::MaxHp),
            damage(1000., Target::SelfUnit),
        ],
    )];
    s
}

#[test]
fn front_guard_settles_speed_before_after_payment_even_without_listeners() {
    let mut s = guard_scene();
    for listen in [false, true] {
        if listen {
            observe(&mut s, "meter");
        }
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, OWNER);
        let v = &u.dynamic_values;
        assert_eq!((v[&"used".into()], v[&"meter".into()]), (1., 6.));
        assert_eq!((v[&"opening".into()], v[&"paid".into()]), (1500., 1000.));
        assert_eq!((u.speed, u.max_hp, u.hp), (136., 1000., 1.));
    }
}

#[test]
fn a_nested_refund_updates_the_guard_panel_but_keeps_the_original_debit() {
    let mut s = guard_scene();
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            OWNER,
            "used",
            vec![save("charged", E::MaxHp), save("meter", num(9.))],
        ));
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            OWNER,
            "meter",
            vec![
                save("notified", E::MaxHp),
                save(
                    "debit",
                    E::Event {
                        field: EventValue::DynamicValueAfter,
                    },
                ),
            ],
        ));
    let r = simulate(&s, 42).unwrap();
    let u = state(&r, OWNER);
    let v = &u.dynamic_values;
    assert_eq!((v[&"debit".into()], v[&"meter".into()]), (6., 9.));
    assert_eq!(
        (
            v[&"charged".into()],
            v[&"notified".into()],
            v[&"paid".into()]
        ),
        (1000., 1500., 1500.)
    );
    assert_eq!((u.speed, u.max_hp), (154., 1500.));
}

#[test]
fn peak_speed_keeps_the_first_eligible_target() {
    use battle_core::expression::FieldValue;
    let mut s = ordered_scene(0., 200.);
    let boost = s.mechanics.modifier_definitions.get_mut("boost").unwrap();
    boost.properties[0].value = E::Field {
        field: FieldValue::AttributePeak(Attack),
    };
    let bonus = apply(
        &mut s,
        "meter",
        Property::conversion(Attack),
        variable("pace"),
    );
    s.mechanics
        .triggers
        .last_mut()
        .unwrap()
        .effects
        .splice(0..0, [Effect::TrackAttributePeak { stat: Attack }, bonus]);
    let r = simulate(&s, 1).unwrap();
    let first = state(&r, UnitId(2));
    assert_eq!((first.speed, first.max_hp), (211., 1500.));
    assert_eq!((state(&r, UnitId(1)).hp, first.hp), (990., 970.));
}
