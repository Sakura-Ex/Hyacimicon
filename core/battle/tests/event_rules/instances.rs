//! 两个独立轴共用动作定义，按时间、归属和通知次数检查实例隔离。
use super::*;
use battle_core::{
    decision::DecisionPoint,
    engine::{BattleSession, BattleStep},
    expression::Expression as E,
};

const FIRST: UnitId = UnitId(0);
const SECOND: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);

fn gain(amount: f64) -> Effect {
    Effect::Energy {
        target: Target::SelfUnit,
        amount,
    }
}
fn start(name: &str, delay: f64) -> Effect {
    Effect::ScheduleEvent {
        id: name.into(),
        delay: Some(delay),
    }
}
fn exact(id: &str) -> EventSelector {
    EventSelector::Instance(id.into())
}
fn earliest(owner: Option<Target>) -> EventSelector {
    EventSelector::Earliest {
        template: "pulse".into(),
        owner,
    }
}
fn opening(s: &mut Scenario, owner: UnitId, effects: Vec<Effect>) {
    s.mechanics
        .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, effects));
}
fn listen(
    s: &mut Scenario,
    owner: UnitId,
    event: BattleEvent,
    subject: EventId,
    effects: Vec<Effect>,
) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(subject),
        ..Trigger::new(owner, event, effects)
    });
}
fn scene_with_axes(effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(FIRST, 10.), unit(SECOND, 20.)],
        vec![vec![unit(FOE, 1.)]],
    );
    s.allies[1].stats.attack = 31.;
    s.max_actions = 1;
    s.mechanics.scheduled_events.push(ScheduledEvent {
        id: "pulse".into(),
        speed: 100.,
        enemy: false,
        effects,
    });
    for id in ["left", "right"] {
        s.mechanics.event_instances.push(EventInstance {
            notify_removal: true,
            ..EventInstance::new(id, "pulse")
        });
    }
    s
}

#[test]
fn accelerate_only_the_first_due_or_the_named_instance() {
    for (event, fraction, wait, first, second) in [
        (earliest(None), 0.2, 40., 0., 3.),
        (exact("left"), 0.8, 10., 3., 0.),
        (earliest(Some(Target::SelfUnit)), 0.5, 40., 3., 0.),
    ] {
        let mut s = scene_with_axes(vec![gain(3.)]);
        opening(&mut s, FIRST, vec![start("left", 0.9)]);
        opening(&mut s, SECOND, vec![start("right", 0.6)]);
        opening(
            &mut s,
            FIRST,
            vec![Effect::AdvanceEvent { event, fraction }],
        );
        let r = simulate(&s, 3).unwrap();
        close(r.elapsed_av, wait);
        close(state(&r, FIRST).energy, first);
        close(state(&r, SECOND).energy, second);
        s.max_actions = 2;
        let r = simulate(&s, 3).unwrap();
        close(r.elapsed_av, if first == 0. { 90. } else { 60. });
        close(state(&r, FIRST).energy, 3.);
        close(state(&r, SECOND).energy, 3.);
    }
}

#[test]
fn changing_owner_moves_hit_credit_and_can_borrow_a_separate_panel() {
    for (panel, amount) in [(None, 31.), (Some(Target::EventSource), 10.)] {
        let mut s = scene_with_axes(vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.,
            flat: 0.,
            hits: 1,
            can_crit: false,
            target: Target::AllEnemies,
        }]);
        s.allies[0].stats.speed = 200.;
        s.max_actions = 2;
        opening(&mut s, FIRST, vec![start("left", 0.8)]);
        listen(
            &mut s,
            SECOND,
            BattleEvent::ActionStart,
            FIRST.into(),
            vec![Effect::TransferEvent {
                event: exact("left"),
                owner: Target::SelfUnit,
                panel,
            }],
        );
        for owner in [FIRST, SECOND] {
            listen(
                &mut s,
                owner,
                BattleEvent::Hit,
                owner.into(),
                vec![gain(5.)],
            );
        }
        listen(
            &mut s,
            SECOND,
            BattleEvent::ActionEnd,
            EventId::Axis("left".into()),
            vec![gain(1.)],
        );
        let r = simulate(&s, 1).unwrap();
        close(r.elapsed_av, 80.);
        close(state(&r, FOE).hp, 1000. - amount);
        close(state(&r, FIRST).energy, 0.);
        close(state(&r, SECOND).energy, 6.);
    }
}

fn speed() -> E {
    E::Add {
        left: E::Constant { value: 100. }.into(),
        right: E::Multiply {
            left: E::ModifierStacks {
                id: "pace".into(),
                target: Target::SelfUnit,
            }
            .into(),
            right: E::Constant { value: 50. }.into(),
        }
        .into(),
    }
}

#[test]
fn stack_changes_retime_only_the_linked_axis_once() {
    let mut s = scene_with_axes(vec![gain(2.)]);
    s.allies[0].stats.speed = 200.;
    for (i, retiming) in [EventRetiming::KeepProgress, EventRetiming::KeepDeadline]
        .into_iter()
        .enumerate()
    {
        s.mechanics.event_instances[i].speed = Some(speed());
        s.mechanics.event_instances[i].retiming = retiming;
    }
    let pace = war_buff(&mut s, "pace", &[]);
    opening(
        &mut s,
        FIRST,
        vec![start("left", 1.), start("right", 1.), start("pulse", 1.)],
    );
    listen(
        &mut s,
        FIRST,
        BattleEvent::TurnStart,
        FIRST.into(),
        vec![pace.clone(), pace],
    );
    let mut session = BattleSession::new(&s, 1).unwrap();
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing turn")
        };
        if d.point == DecisionPoint::NormalTurn {
            for (name, speed, distance, wait) in [
                ("left", 200., 5000., 25.),
                ("right", 200., 10000., 50.),
                ("pulse", 100., 5000., 50.),
            ] {
                let axis = d
                    .observation
                    .axis
                    .iter()
                    .find(|x| x.id == EventId::Axis(name.into()))
                    .unwrap();
                assert_eq!(
                    axis.event,
                    Some(EventActors {
                        owner: FIRST,
                        panel: FIRST
                    })
                );
                close(axis.speed, speed);
                close(axis.remaining_distance, distance);
                close(axis.waiting_av.unwrap(), wait);
            }
            break;
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    s.max_actions = 2;
    let r = simulate(&s, 1).unwrap();
    close(r.elapsed_av, 75.);
    close(state(&r, FIRST).energy, 2.);
}

#[test]
fn expiry_restores_the_form_and_retirement_is_idempotent() {
    for (retire, silent, notified) in [
        (false, false, true),
        (true, false, true),
        (true, true, false),
    ] {
        let mut s = scene_with_axes(vec![gain(1.)]);
        s.max_av = 105.;
        s.max_actions = 8;
        s.allies[0].stats.speed = 100.;
        s.allies[0].actions = vec![
            action("base", vec![gain(3.)]),
            action("form", vec![gain(9.)]),
        ];
        s.mechanics.skill_overrides.insert(
            FIRST,
            vec![SkillOverride {
                modifier: "changed".into(),
                slot: "base".into(),
                replacement: Some("form".into()),
                sp_cost: None,
                energy_cost: None,
            }],
        );
        let cancel = |silent| Effect::RetireEvent {
            event: exact("left"),
            silent,
        };
        let mut effects = vec![war_buff(&mut s, "changed", &[]), start("left", 0.5)];
        if retire {
            effects.extend([cancel(silent), cancel(false)])
        }
        opening(&mut s, FIRST, effects);
        s.mechanics.register_trigger(Trigger {
            subject: Some(FIRST.into()),
            action: Some("left".into()),
            ..Trigger::new(
                FIRST,
                BattleEvent::EventRetired,
                vec![
                    cancel(false),
                    gain(10.),
                    Effect::RemoveModifier {
                        id: "changed".into(),
                        from_any_source: false,
                        target: Target::SelfUnit,
                    },
                ],
            )
        });
        let r = simulate(&s, 2).unwrap();
        close(
            state(&r, FIRST).energy,
            if notified {
                13. + if retire { 0. } else { 1. }
            } else {
                9.
            },
        );
    }
}

#[test]
fn invalid_event_registration_and_invalid_wait_values_are_rejected() {
    let mut s = scene_with_axes(vec![]);
    s.mechanics.event_instances[0].template = "unknown".into();
    assert!(simulate(&s, 4).unwrap_err().contains("template"));
    s.mechanics.event_instances[0].template = "pulse".into();
    s.mechanics.event_instances[0].id = "right".into();
    assert!(simulate(&s, 4)
        .unwrap_err()
        .contains("invalid independent event"));
    s.mechanics.event_instances[0].id = "left".into();
    s.mechanics.event_instances[0].speed = Some(E::Constant { value: 0. });
    opening(&mut s, FIRST, vec![start("left", 0.5)]);
    assert!(simulate(&s, 4).unwrap_err().contains("event speed"));
}

#[test]
fn ties_use_declaration_order_and_replacing_a_ready_event_invalidates_its_old_turn() {
    let mut s = scene_with_axes(vec![gain(1.)]);
    opening(&mut s, SECOND, vec![start("right", 0.6)]);
    opening(
        &mut s,
        FIRST,
        vec![
            start("left", 0.6),
            Effect::AdvanceEvent {
                event: earliest(None),
                fraction: 1.,
            },
        ],
    );
    let r = simulate(&s, 5).unwrap();
    close(r.elapsed_av, 0.);
    close(state(&r, FIRST).energy, 1.);
    close(state(&r, SECOND).energy, 0.);
    opening(&mut s, FIRST, vec![start("left", 0.9)]);
    s.max_actions = 2;
    let r = simulate(&s, 5).unwrap();
    close(r.elapsed_av, 90.);
    close(state(&r, FIRST).energy, 1.);
    close(state(&r, SECOND).energy, 1.);
}
