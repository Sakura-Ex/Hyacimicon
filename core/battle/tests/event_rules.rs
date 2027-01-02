use crate::common::*;
use battle_core::{engine::simulate, model::*};
mod battle_event_id;
mod instances;

fn scene() -> Scenario {
    scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 50.)]],
    )
}

fn schedule_guest(delay: Option<f64>) -> Effect {
    Effect::ScheduleEvent {
        id: "guest".into(),
        delay,
    }
}

fn scheduled_damage(event: BattleEvent) -> Scenario {
    let mut s = scene();
    s.max_actions = 1;
    s.mechanics.scheduled_events.push(ScheduledEvent {
        id: "guest".into(),
        speed: 200.,
        enemy: false,
        effects: vec![Effect::TrueDamage {
            amount: battle_core::expression::Expression::Constant { value: 30. },
            target: Target::SelfUnit,
        }],
    });
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        event,
        vec![schedule_guest(Some(1.))],
    ));
    s
}

#[test]
fn opening_event_and_scheduled_event_need_distinct_axis_names() {
    let mut s = scheduled_damage(BattleEvent::BattleStart);
    s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "guest".into(),
        stats: s.allies[0].stats.clone(),
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("startup", vec![damage(10., Target::AllEnemies)])
        },
    });
    let err = simulate(&s, 1).unwrap_err();
    assert!(err.contains("duplicate opening battle event ID"), "{err}");
    s.mechanics.opening_battle_event.as_mut().unwrap().id = "arrival".into();
    simulate(&s, 1).unwrap();
}

#[test]
fn scheduled_action_uses_own_speed_and_does_not_join_the_party() {
    let mut s = scheduled_damage(BattleEvent::BattleStart);
    // 隐藏独立轴不影响其到期执行。
    s.mechanics.axis_visibility.push(AxisDisplay {
        id: EventId::Axis("guest".into()),
        visibility: AxisVisibility::Hidden,
    });
    let r = simulate(&s, 1).unwrap();
    close(r.elapsed_av, 50.);
    close(state(&r, UnitId(1)).hp, 970.);
    assert_eq!(r.units.len(), 2);
}

fn guest_scene() -> Scenario {
    let mut s = scene();
    s.allies[0].stats.speed = 50.;
    s.max_actions = 2;
    s.mechanics.scheduled_events.push(ScheduledEvent {
        id: "guest".into(),
        speed: 100.,
        enemy: false,
        effects: vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    });
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![schedule_guest(Some(0.5))],
    ));
    s
}

#[test]
fn scheduled_event_preserves_its_own_new_delay() {
    let mut s = guest_scene();
    s.mechanics.scheduled_events[0]
        .effects
        .push(schedule_guest(Some(0.25)));
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 75.);
    close(state(&r, UnitId(0)).energy, 2.);

    // 结束监听仍可取消效果刚写入的下一次排期。
    s.mechanics.register_trigger(Trigger {
        subject: Some(EventId::Axis("guest".into())),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ActionEnd,
            vec![schedule_guest(None)],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 200.);
    close(state(&r, UnitId(0)).energy, 1.);
}

#[test]
fn scheduled_event_callbacks_reschedule_for_the_next_source() {
    for (event, delay, expected_av) in [
        (BattleEvent::ActionStart, 0., 50.),
        (BattleEvent::BeforeSkillUse, 0.25, 75.),
        (BattleEvent::ActionEnd, 0.75, 125.),
    ] {
        let mut s = guest_scene();
        s.mechanics.register_trigger(Trigger {
            action: Some("guest".into()),
            ..Trigger::new(UnitId(1), event, vec![schedule_guest(Some(delay))])
        });
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, expected_av);
        close(state(&r, UnitId(0)).energy, 1.);
        close(state(&r, UnitId(1)).energy, 1.);
    }
}

#[test]
fn scheduled_event_axis_matches_action_end_and_returns_to_standby() {
    for subject in [None, Some(EventId::Axis("guest".into()))] {
        let mut s = guest_scene();
        s.mechanics.register_trigger(Trigger {
            subject,
            action: Some("guest".into()),
            ..Trigger::new(
                UnitId(0),
                BattleEvent::ActionEnd,
                vec![Effect::Energy {
                    amount: 7.,
                    target: Target::SelfUnit,
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).energy, 8.);
        close(r.elapsed_av, 200.);
    }
}

#[test]
fn scheduled_event_can_be_queued_by_opening_hp_loss() {
    let mut s = scheduled_damage(BattleEvent::HpLost);
    s.mechanics.opening_enemy_hp_loss_percent = 10;
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 50.);
    close(state(&r, UnitId(1)).hp, 870.);

    // 早期登记仍保留同刻召唤物优先，唯一一次行动由召唤物取得。
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: UnitId(0),
        speed: 200.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..idle()
        },
    });
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 50.);
    close(state(&r, UnitId(1)).hp, 900.);
}

fn mark(s: &mut Scenario, name: &str) {
    let mut effect = war_buff(s, name, &[]);
    if let Effect::AddModifier { target, .. } = &mut effect {
        *target = Target::AllEnemies
    }
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![effect],
    ));
}
#[test]
fn status_swaps_basic_and_restores_it() {
    let mut s = scene();
    s.max_actions = 1;
    s.allies[0].actions = vec![
        action("original", vec![damage(10., Target::AbilityTarget)]),
        action("new", vec![damage(40., Target::AbilityTarget)]),
    ];
    mark(&mut s, "replace");
    s.mechanics
        .action_replacements
        .insert("replace".into(), vec!["new".into()]);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 960.);
    s.mechanics.triggers.clear();
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 990.);
}
#[test]
fn first_applicable_replacement_follows_status_order() -> Result<(), String> {
    let mut s = scene();
    s.max_actions = 1;
    s.allies[0].actions = vec![
        action("original", vec![damage(10., Target::AbilityTarget)]),
        action("a", vec![damage(20., Target::AbilityTarget)]),
        action("z", vec![damage(40., Target::AbilityTarget)]),
    ];
    for name in ["z", "a"] {
        mark(&mut s, name);
        s.mechanics
            .action_replacements
            .insert(name.into(), vec![name.into()]);
    }
    let r = simulate(&s, 1)?;
    close(state(&r, UnitId(1)).hp, 960.);
    Ok(())
}
#[test]
fn controlled_holder_can_attack_opposing_side() {
    let mut s = scene();
    s.max_actions = 1;
    mark(&mut s, "crazy");
    s.mechanics.status_rules.insert(
        "crazy".into(),
        StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: None,
        },
    );
    s.mechanics.control_actions.insert(
        "crazy".into(),
        action("forced", vec![damage(50., Target::AbilityTarget)]),
    );
    s.mechanics.control_by_holder.insert("crazy".into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 950.);
}

#[test]
fn replacement_still_requires_its_enemy_mark() {
    let mut s = scene();
    s.max_actions = 1;
    mark(&mut s, "replace");
    let mut fallback = action("fallback", vec![damage(10., Target::AllEnemies)]);
    fallback.kind = ActionKind::Skill;
    s.allies[0].actions = vec![
        action("new", vec![damage(40., Target::AbilityTarget)]),
        fallback,
    ];
    s.mechanics
        .action_replacements
        .insert("replace".into(), vec!["new".into()]);
    s.mechanics
        .required_enemy_marks
        .insert(UnitId(0), [("new".into(), "replace".into())].into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 990.);
}
