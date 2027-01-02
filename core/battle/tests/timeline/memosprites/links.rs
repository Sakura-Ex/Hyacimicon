//! 用合成动作验证事件归属和追加攻击的执行实例。
use super::*;
use BattleEvent::{Hit, MemospriteEnter, MemospriteExit};

fn listen(owner: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: Some(UnitId(2).into()),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn energy(amount: f64, target: Target) -> Effect {
    Effect::Energy { amount, target }
}

fn dismiss() -> Effect {
    Effect::DismissMemosprite { id: UnitId(2) }
}

#[test]
fn repeated_summon_and_recall_dispatch_once_per_instance() {
    let mut s = scene();
    s.max_av = 110.;
    s.allies[0].actions[0].effects.push(dismiss());
    s.mechanics.triggers = vec![
        listen(
            UnitId(1),
            MemospriteEnter,
            vec![
                energy(1., Target::EventSource),
                energy(2., Target::EventTarget),
            ],
        ),
        listen(UnitId(0), MemospriteExit, vec![summon()]),
        listen(
            UnitId(2),
            MemospriteExit,
            vec![
                energy(10., Target::EventSource),
                energy(20., Target::EventTarget),
            ],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    // 退场回调先重召。后续回调仍指向已退场的旧实例，无法为其回能。
    assert_eq!(r.units.len(), 4);
    assert!(!r.units[2].alive && r.units[3].alive);
    close(r.units[2].energy, 2.);
    close(r.units[3].energy, 2.);
    close(state(&r, UnitId(0)).energy, 12.);
}

#[test]
fn self_dismissal_and_final_death_trigger_exit_but_immediate_revival_does_not() {
    let mut s = scene();
    s.mechanics.triggers.push(listen(
        UnitId(2),
        MemospriteExit,
        vec![energy(5., Target::EventSource)],
    ));
    s.mechanics.memosprites[0].unit.actions[0].effects = vec![dismiss()];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 5.);

    s.max_av = 130.;
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 80.;
    enemy.actions = vec![action("hit", vec![damage(120., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(0)).energy, 5.);
    s.mechanics.memosprites[0].unit.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 50.);
    close(state(&r, UnitId(0)).energy, 0.);
}

fn linked(id: &str) -> Effect {
    Effect::RequestLinkedFollowUp {
        memosprite: UnitId(2),
        action: id.into(),
    }
}

fn linked_scene() -> Scenario {
    let mut s = scene();
    s.max_av = 110.;
    let mut follow = action("assist", vec![damage(30., Target::AllEnemies)]);
    follow.kind = ActionKind::FollowUp;
    s.mechanics.memosprites[0].unit.actions.push(follow);
    s
}

#[test]
fn linked_follow_ups_attribute_each_hit_to_the_performer() {
    let mut s = linked_scene();
    s.mechanics
        .triggers
        .push(listen(UnitId(0), MemospriteEnter, vec![linked("assist")]));
    let mut reply = action("reply", vec![damage(40., Target::AllEnemies)]);
    reply.kind = ActionKind::FollowUp;
    s.allies[0].actions.push(reply);
    s.mechanics.triggers.push(listen(
        UnitId(2),
        Hit,
        vec![energy(3., Target::EventSource), linked("reply")],
    ));
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..listen(UnitId(0), Hit, vec![energy(4., Target::EventSource)])
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 930.);
    close(state(&r, UnitId(2)).energy, 3.);
    close(state(&r, UnitId(0)).energy, 4.);
}

#[test]
fn queued_assist_is_discarded_before_same_action_reentry() {
    let mut s = linked_scene();
    s.allies[0].actions[0].effects = vec![
        linked("assist"),
        summon(),
        linked("assist"),
        dismiss(),
        summon(),
    ];
    let r = simulate(&s, 42).unwrap();
    assert!(!r.units[2].alive && r.units[3].alive);
    close(state(&r, UnitId(1)).hp, 1000.);
}

#[test]
fn linked_follow_up_rejects_unrelated_requesters_and_wrong_action_kinds() {
    let mut s = linked_scene();
    s.mechanics
        .triggers
        .push(listen(UnitId(1), MemospriteEnter, vec![linked("assist")]));
    let error = simulate(&s, 42).unwrap_err();
    assert!(
        error.contains("invalid linked follow-up requester"),
        "{error}"
    );

    let mut s = linked_scene();
    s.allies[0].actions[0].effects.push(linked("strike"));
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("unique linked follow-up"), "{error}");
}

#[test]
fn exit_releases_only_the_old_instances_limited_listener() {
    let mut s = scene();
    s.max_av = 110.;
    let pulse = || damage(1., Target::AllEnemies);
    s.allies[0].actions[0].effects = vec![
        summon(),
        pulse(),
        pulse(),
        dismiss(),
        pulse(),
        summon(),
        pulse(),
        pulse(),
    ];
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        uses: 1,
        ..Trigger::new(UnitId(2), Hit, vec![energy(7., Target::MemospriteOwner)])
    });
    s.mechanics.register_trigger(listen(
        UnitId(2),
        MemospriteExit,
        vec![energy(1., Target::EventSource)],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 15.);
    assert!(!r.units[2].alive && r.units[3].alive);
}
