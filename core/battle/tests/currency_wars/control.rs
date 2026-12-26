use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression,
    model::*,
    modifiers::{Property, PropertyChange},
};

fn duel() -> Scenario {
    arena(vec![unit(UnitId(0), 100.)], vec![unit(UnitId(1), 120.)])
}
fn arena(allies: Vec<Unit>, enemies: Vec<Unit>) -> Scenario {
    let mut s = scenario(allies, vec![enemies]);
    s.max_av = 150.;
    s.allies[0].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
    s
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
        let mut s = arena(
            vec![unit(UnitId(0), 100.), unit(UnitId(1), 80.)],
            vec![unit(UnitId(2), 120.), unit(UnitId(3), 1.)],
        );
        s.allies[0].initial_hp = 500.;
        s.mechanics.toughness.insert(UnitId(3), 10.);
        s.mechanics
            .toughness
            .insert(UnitId(2), if rescue { 10. } else { 20. });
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
        close(state(&r, UnitId(3)).hp, if rescue { 900. } else { 1000. });
        close(state(&r, UnitId(1)).hp, 950.);
        close(state(&r, UnitId(0)).hp, if rescue { 550. } else { 500. });
        assert_eq!(state(&r, UnitId(0)).modifiers.is_empty(), rescue);
    }
}
#[test]
fn target_lock_allows_acting_and_skill_lock_allows_basic() {
    let mut s = duel();
    let mut skill = action("skill", vec![damage(300., Target::AllEnemies)]);
    skill.kind = ActionKind::Skill;
    s.allies[0].actions.insert(0, skill);
    let lock = timed_status(
        &mut s,
        "lock",
        StatusKind::Control,
        1,
        &[
            Property::Restrict(Permission::Target),
            Property::Restrict(Permission::Skill),
        ],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.waves[0][0].actions = vec![action("lock", vec![lock, damage(100., Target::AllEnemies)])];
    let r = simulate(&s, 2).unwrap();
    close(state(&r, UnitId(0)).hp, 1000.);
    close(state(&r, UnitId(1)).hp, 900.);
    assert!(state(&r, UnitId(0)).modifiers.is_empty());
}
#[test]
fn overlapping_controls_survive_partial_dispel_and_expire_after_skipped_turn() {
    for count in [Some(1), None] {
        let mut s = duel();
        let a = restrict_turn(&mut s, "a", Permission::Action, Target::AllEnemies, None);
        let b = restrict_turn(&mut s, "b", Permission::Action, Target::AllEnemies, None);
        s.waves[0][0].actions = vec![action("lock", vec![a, b, cleanse(count)])];
        let r = simulate(&s, 1).unwrap();
        close(
            state(&r, UnitId(1)).hp,
            if count.is_some() { 1000. } else { 900. },
        );
        assert!(state(&r, UnitId(0)).modifiers.is_empty());
    }
}
#[test]
fn immunity_and_resistance_gate_control_independently() {
    for (chance, guard, expected) in [
        (Chance::Base(1.), Some("res"), 900.),
        (Chance::Fixed(1.), Some("res"), 1000.),
        (Chance::Fixed(1.), Some("immune"), 900.),
        (Chance::Base(1.), None, 1000.),
    ] {
        let mut s = duel();
        let mut effects = vec![];
        if let Some(id) = guard {
            let effect = timed_status(
                &mut s,
                id,
                StatusKind::Buff,
                2,
                &[Property::Immunity(StatusKind::Control)],
                None,
                Target::AllEnemies,
            )
            .unwrap();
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
        effects.push(restrict_turn(
            &mut s,
            "lock",
            Permission::Action,
            Target::AllEnemies,
            Some(chance),
        ));
        s.waves[0][0].actions = vec![action("lock", effects)];
        close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, expected);
    }
}
#[test]
fn queued_actions_recheck_permission_before_paying() {
    for (kind, request, permission) in [
        (
            ActionKind::FollowUp,
            RequestKind::FollowUp,
            Permission::FollowUp,
        ),
        (
            ActionKind::Ultimate,
            RequestKind::Ultimate,
            Permission::Ultimate,
        ),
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
                effects.push(
                    timed_status(
                        &mut s,
                        "lock",
                        StatusKind::Control,
                        2,
                        &[Property::Restrict(permission)],
                        None,
                        Target::AllEnemies,
                    )
                    .unwrap(),
                );
            }
            s.waves[0][0].actions = vec![action("queue", effects)];
            s.max_av = 90.;
            let r = simulate(&s, 1).unwrap();
            close(state(&r, UnitId(1)).hp, if blocked { 1000. } else { 950. });
            if kind == ActionKind::Ultimate {
                close(state(&r, UnitId(0)).energy, if blocked { 30. } else { 0. });
            }
        }
    }
}
#[test]
fn invalid_control_never_registers() {
    let mut s = duel();
    for (turns, chance) in [(0, None), (2, Some(Chance::Fixed(1.1)))] {
        assert!(timed_status(
            &mut s,
            "lock",
            StatusKind::Control,
            turns,
            &[Property::Restrict(Permission::Action)],
            chance,
            Target::AllEnemies
        )
        .is_err());
    }
    assert!(s.mechanics.status_rules.is_empty());
    assert!(s.mechanics.modifier_definitions.is_empty());
}
