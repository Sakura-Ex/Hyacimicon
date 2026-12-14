use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression,
    model::*,
    modifiers::{Property, PropertyChange},
};

fn duel() -> Scenario {
    let mut s = scenario(vec![unit("hero", 100.)], vec![vec![unit("arm", 120.)]]);
    s.max_av = 150.;
    s.allies[0].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
    s
}
fn status(s: &mut Scenario, id: &str, body: &str) -> Effect {
    s.register_status(&format!("status 1 {id} 4.7\n{body}"), Target::AllEnemies)
        .unwrap()
}
fn cleanse(count: Option<u16>) -> Effect {
    Effect::Dispel {
        kind: StatusKind::Debuff,
        count,
        target: Target::AllEnemies,
    }
}
#[test]
fn restraint_expires_only_on_break_of_its_own_arm() {
    for rescue in [false, true] {
        let mut s = duel();
        s.allies[0].initial_hp = 500.;
        s.allies.push(unit("helper", 80.));
        s.waves[0].push(unit("other", 1.));
        s.mechanics.toughness.insert("other".into(), 10.);
        s.mechanics
            .toughness
            .insert("arm".into(), if rescue { 10. } else { 20. });
        let bind = s.register_restraint().unwrap();
        s.waves[0][0].actions = vec![action(
            "grip",
            vec![bind, cleanse(None), damage(100., Target::AllEnemies)],
        )];
        // 机械臂只有一次拘束所需的战技点。
        s.max_av = 210.;
        s.enemy_skill_points.initial = 1;
        s.waves[0][0].actions[0].sp_cost = 1;
        s.waves[0][0].actions.push(idle());
        s.allies[1].actions = vec![action(
            "rescue",
            vec![
                Effect::Toughness {
                    amount: 10.,
                    target: Target::AllEnemies,
                },
                Effect::Heal {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 50.,
                    target: Target::AllAllies,
                },
            ],
        )];
        let r = simulate(&s, 1).unwrap();
        assert_eq!(r.actions, if rescue { 4 } else { 3 });
        close(state(&r, "other").hp, if rescue { 900. } else { 1000. });
        close(state(&r, "helper").hp, 950.);
        close(state(&r, "hero").hp, if rescue { 550. } else { 500. });
        assert_eq!(state(&r, "hero").modifiers.is_empty(), rescue);
    }
}
#[test]
fn target_lock_allows_acting_and_skill_lock_allows_basic() {
    let mut s = duel();
    let mut skill = action("skill", vec![damage(300., Target::AllEnemies)]);
    skill.kind = ActionKind::Skill;
    s.allies[0].actions.insert(0, skill);
    let lock = status(&mut s, "lock", "control turns=1 target skill");
    s.waves[0][0].actions = vec![action("lock", vec![lock, damage(100., Target::AllEnemies)])];
    let r = simulate(&s, 2).unwrap();
    close(state(&r, "hero").hp, 1000.);
    close(state(&r, "arm").hp, 900.);
    assert!(state(&r, "hero").modifiers.is_empty());
}
#[test]
fn overlapping_controls_survive_partial_dispel_and_expire_after_skipped_turn() {
    for count in [Some(1), None] {
        let mut s = duel();
        let a = status(&mut s, "a", "control turns=1 action");
        let b = status(&mut s, "b", "control turns=1 action");
        s.waves[0][0].actions = vec![action("lock", vec![a, b, cleanse(count)])];
        let r = simulate(&s, 1).unwrap();
        close(
            state(&r, "arm").hp,
            if count.is_some() { 1000. } else { 900. },
        );
        assert!(state(&r, "hero").modifiers.is_empty());
    }
}
#[test]
fn immunity_and_resistance_gate_control_independently() {
    for (chance, guard, expected) in [
        ("base_chance 1", Some("res"), 900.),
        ("fixed_chance 1", Some("res"), 1000.),
        ("fixed_chance 1", Some("immune"), 900.),
        ("base_chance 1", None, 1000.),
    ] {
        let mut s = duel();
        let mut effects = vec![];
        if let Some(id) = guard {
            let effect = status(&mut s, id, "immunity turns=2 control");
            if id == "res" {
                s.mechanics
                    .modifier_definitions
                    .get_mut("cw/status/res")
                    .unwrap()
                    .properties = vec![PropertyChange {
                    property: Property::ControlRes,
                    value: Expression::Constant { value: 1. },
                }];
            }
            effects.push(effect);
        }
        effects.push(status(
            &mut s,
            "lock",
            &format!("control turns=1 action\n{chance}"),
        ));
        s.waves[0][0].actions = vec![action("lock", effects)];
        close(state(&simulate(&s, 1).unwrap(), "arm").hp, expected);
    }
}
#[test]
fn queued_actions_recheck_permission_before_paying() {
    for (kind, request, permission) in [
        (ActionKind::FollowUp, RequestKind::FollowUp, "follow_up"),
        (ActionKind::Ultimate, RequestKind::Ultimate, "ultimate"),
    ] {
        for blocked in [false, true] {
            let mut s = duel();
            let mut extra = action("extra", vec![damage(50., Target::AllEnemies)]);
            extra.kind = kind;
            if kind == ActionKind::Ultimate {
                extra.energy_cost = 30.;
            }
            s.allies[0].actions.push(extra);
            let mut effects = vec![
                Effect::Energy {
                    amount: 30.,
                    target: Target::AllEnemies,
                },
                Effect::Request {
                    kind: request,
                    action: Some("extra".into()),
                    target: Target::AllEnemies,
                },
            ];
            if blocked {
                effects.push(status(
                    &mut s,
                    "lock",
                    &format!("control turns=2 {permission}"),
                ));
            }
            s.waves[0][0].actions = vec![action("queue", effects)];
            s.max_av = 90.;
            let r = simulate(&s, 1).unwrap();
            close(state(&r, "arm").hp, if blocked { 1000. } else { 950. });
            if kind == ActionKind::Ultimate {
                close(state(&r, "hero").energy, if blocked { 30. } else { 0. });
            }
        }
    }
}
#[test]
fn invalid_control_never_registers() {
    let mut s = duel();
    for body in [
        "control turns=0 action",
        "control turns=1",
        "control turns=1 unknown",
        "immunity turns=1 skill",
        "control turns=2 skill\nfixed_chance 1.1",
    ] {
        assert!(s
            .register_status(&format!("status 1 lock 4.7\n{body}"), Target::AllEnemies)
            .is_err());
    }
    assert!(s.mechanics.status_rules.is_empty());
}
