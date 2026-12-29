use super::*;
use battle_core::expression::Expression;

fn matches_id(target: Target, id: Expression, amount: f64) -> Effect {
    Effect::Conditional {
        condition: Condition::BattleEventId { target, id },
        then_effects: vec![Effect::Energy {
            amount,
            target: Target::SelfUnit,
        }],
        else_effects: vec![],
    }
}

fn source_is(value: f64, amount: f64) -> Effect {
    matches_id(Target::EventSource, Expression::Constant { value }, amount)
}

#[test]
fn skill_listener_compares_registered_ids_and_separates_instances() {
    let mut s = scene();
    s.max_actions = 5;
    let owner = UnitId(0);
    let listener = UnitId(1);
    let mut schedule = vec![];
    for (name, delay) in [("west", 0.1), ("east", 0.2), ("other", 0.3), ("81", 0.4)] {
        s.mechanics.scheduled_events.push(ScheduledEvent {
            id: name.into(),
            speed: 100.,
            enemy: false,
            effects: vec![],
        });
        schedule.push(Effect::ScheduleEvent {
            id: name.into(),
            delay: Some(delay),
        });
    }
    s.mechanics.battle_event_ids = [
        ("west".into(), 81),
        ("east".into(), 81),
        ("other".into(), 92),
    ]
    .into();
    s.allies[0].actions = vec![action("west", vec![])];
    s.mechanics
        .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, schedule));
    s.mechanics
        .dynamic_values
        .insert(listener, [("wanted".into(), 81.)].into());
    s.mechanics.register_trigger(Trigger::new(
        listener,
        BattleEvent::ActionEnd,
        vec![
            matches_id(
                Target::EventSource,
                Expression::Variable {
                    key: "wanted".into(),
                },
                1.,
            ),
            source_is(81., 5.),
            source_is(81.5, 40.),
            source_is(0., 40.),
        ],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(EventId::Axis("east".into())),
        ..Trigger::new(
            listener,
            BattleEvent::ActionEnd,
            vec![
                source_is(81., 20.),
                Effect::SetDynamicValue {
                    key: "wanted".into(),
                    target: Target::SelfUnit,
                    value: Expression::Constant { value: 92. },
                },
            ],
        )
    });
    let result = simulate(&s, 42).unwrap();
    assert_eq!(result.actions, 5);
    // 前三次符合实时编号，前两次符合固定编号，只有 east 额外奖励。
    close(state(&result, listener).energy, 3. + 2. * 5. + 20.);
}

#[test]
fn summon_cast_keeps_its_axis_and_the_owner_unit_callbacks() {
    let mut s = scene();
    s.max_actions = 3;
    let owner = UnitId(0);
    let listener = UnitId(1);
    for (id, speed) in [("left", 180.), ("right", 150.)] {
        s.mechanics.traditional_summons.push(TraditionalSummon {
            id: id.into(),
            owner,
            speed,
            action: Action {
                kind: ActionKind::FollowUp,
                ..idle()
            },
        });
    }
    s.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(
            listener,
            BattleEvent::ActionEnd,
            vec![
                Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                },
                source_is(73., 3.),
            ],
        )
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(EventId::Axis("right".into())),
        ..Trigger::new(
            listener,
            BattleEvent::BeforeSkillUse,
            vec![
                Effect::Energy {
                    amount: 10.,
                    target: Target::SelfUnit,
                },
                matches_id(
                    Target::ActionCaster,
                    Expression::Constant { value: 73. },
                    20.,
                ),
                source_is(73., 30.),
            ],
        )
    });
    // 主人和两条轴施放同名技能。未登记时仍只由主人派发技能通知。
    close(state(&simulate(&s, 42).unwrap(), listener).energy, 3.);
    s.mechanics.battle_event_ids = [("left".into(), 73), ("right".into(), 73)].into();
    s.mechanics.register_trigger(Trigger {
        owner: EventId::Axis("left".into()),
        subject: Some(EventId::Axis("right".into())),
        ..Trigger::new(
            owner,
            BattleEvent::ActionStart,
            vec![matches_id(
                Target::SelfUnit,
                Expression::Constant { value: 73. },
                4.,
            )],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, owner).energy, 4.);
    close(state(&r, listener).energy, 3. + 2. * 3. + 10. + 20. + 30.);

    // 只改监听轴的编号。右轴仍能触发施放监听，左轴对自身的检查应失败。
    s.mechanics.battle_event_ids.insert("left".into(), 74);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, owner).energy, 0.);
    close(state(&r, listener).energy, 3. + 3. + 10. + 20. + 30.);
}

#[test]
fn opening_event_and_nested_notifications_use_their_own_sources() {
    let mut s = scene();
    s.max_actions = 1;
    s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "arrival".into(),
        stats: s.allies[0].stats.clone(),
        action: Action {
            kind: ActionKind::FollowUp,
            ..idle()
        },
    });
    s.mechanics.battle_event_ids.insert("arrival".into(), 62);
    let listener = UnitId(0);
    s.mechanics.register_trigger(Trigger::new(
        listener,
        BattleEvent::ActionEnd,
        vec![source_is(62., 1.), source_is(62., 2.), source_is(2., 10.)],
    ));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::EnergyChanged,
        vec![source_is(62., 10.)],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 2);
    close(state(&r, listener).energy, 3.);
    close(state(&r, UnitId(1)).energy, 0.);
}

#[test]
fn invalid_axis_and_unresolved_comparison_are_reported() {
    let mut s = scheduled_damage(BattleEvent::BattleStart);
    s.mechanics.battle_event_ids.insert("unknown".into(), 8);
    assert_eq!(
        simulate(&s, 42).unwrap_err(),
        "unknown or ambiguous battle event axis \"unknown\""
    );
    s.mechanics.battle_event_ids.clear();
    let missing = battle_core::variables::ValueKey::from("missing");
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BeforeSkillUse,
        vec![matches_id(
            Target::EventSource,
            Expression::Variable {
                key: missing.clone(),
            },
            1.,
        )],
    ));
    simulate(&s, 42).unwrap();
    s.mechanics.battle_event_ids.insert("guest".into(), 8);
    let timer = EventId::Timer {
        owner: UnitId(0),
        key: "guest".into(),
    };
    assert_eq!(s.mechanics.battle_event_id(&timer), None);
    assert_eq!(
        simulate(&s, 42).unwrap_err(),
        format!("unresolved dynamic key {missing}")
    );
    s.mechanics
        .scheduled_events
        .push(s.mechanics.scheduled_events[0].clone());
    assert_eq!(
        simulate(&s, 42).unwrap_err(),
        "unknown or ambiguous battle event axis \"guest\""
    );
}
