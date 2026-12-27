use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression::Constant,
    model::*,
    modifiers::{Property, PropertyChange},
};
fn setup(properties: &[(Property, f64)], mut effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 50.)]],
    );
    let mark = war_buff(&mut s, "rule", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("rule")
        .unwrap()
        .properties = properties
        .iter()
        .map(|&(property, value)| PropertyChange {
            property,
            value: Constant { value },
        })
        .collect();
    effects.insert(0, mark);
    s.mechanics
        .register_trigger(Trigger::new(UnitId(1), BattleEvent::BattleStart, effects));
    s
}
#[test]
fn floor_keeps_only_actual_loss_and_can_be_released() {
    let mut s = setup(
        &[
            (Property::DamageHpFloor, 0.3),
            (Property::DamageHpFloor, 0.2),
        ],
        vec![],
    );
    let hit = Effect::TrueDamage {
        amount: Constant { value: 800. },
        target: Target::AllEnemies,
    };
    s.allies[0].actions = vec![action("hit", vec![hit.clone(), hit.clone()])];
    s.max_actions = 1;
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, 300.);
    s.allies[0].actions[0].effects.extend([
        Effect::RemoveModifier {
            id: "rule".into(),
            target: Target::AllEnemies,
            from_any_source: true,
        },
        hit,
    ]);
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, 0.);
}
#[test]
fn recipient_can_reject_advances_and_keep_natural_time_and_delay() {
    for effect in [
        Effect::Advance {
            target: Target::SelfUnit,
            fraction: 1.,
        },
        Effect::MakeTargetReady {
            target: Target::SelfUnit,
        },
        Effect::ActImmediately,
    ] {
        let mut s = setup(
            &[(Property::Restrict(Permission::ReceiveAdvance), 1.)],
            vec![
                effect,
                Effect::Advance {
                    target: Target::SelfUnit,
                    fraction: -0.2,
                },
            ],
        );
        s.allies[0].stats.speed = 10.;
        s.max_actions = 1;
        close(simulate(&s, 1).unwrap().elapsed_av, 240.);
    }
}

#[test]
fn distance_lock_allows_only_self_advance() {
    let mut s = setup(
        &[
            (Property::Restrict(Permission::ExternalAdvance), 1.),
            (Property::Restrict(Permission::ReceiveDelay), 1.),
        ],
        vec![
            Effect::Advance {
                target: Target::SelfUnit,
                fraction: -0.2,
            },
            Effect::Advance {
                target: Target::SelfUnit,
                fraction: 0.25,
            },
        ],
    );
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![
            Effect::Advance {
                target: Target::AllEnemies,
                fraction: 0.35,
            },
            Effect::MakeTargetReady {
                target: Target::AllEnemies,
            },
            Effect::Advance {
                target: Target::AllEnemies,
                fraction: -0.4,
            },
        ],
    ));
    s.allies[0].stats.speed = 10.;
    s.max_actions = 1;
    close(simulate(&s, 1).unwrap().elapsed_av, 150.);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![
            Effect::RemoveModifier {
                id: "rule".into(),
                target: Target::AllEnemies,
                from_any_source: true,
            },
            Effect::Advance {
                target: Target::AllEnemies,
                fraction: 0.5,
            },
            Effect::Advance {
                target: Target::AllEnemies,
                fraction: -0.1,
            },
        ],
    ));
    close(simulate(&s, 1).unwrap().elapsed_av, 70.);
}
#[test]
fn fill_respects_maximum_above_cost() {
    for (effect, value) in [
        (
            Effect::ActivateUltimate {
                target: Target::SelfUnit,
            },
            6.,
        ),
        (
            Effect::FillUltimate {
                target: Target::SelfUnit,
            },
            10.,
        ),
    ] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.)],
            vec![vec![unit(UnitId(1), 10.)]],
        );
        s.allies[0].actions.push(Action {
            kind: ActionKind::Ultimate,
            ..action("burst", vec![damage(1., Target::AbilityTarget)])
        });
        s.mechanics
            .resources
            .insert(UnitId(0), ResourceDefinition::paid(2., 10., 6.));
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![
                effect,
                Effect::DynamicEnergy {
                    target: Target::SelfUnit,
                    amount: battle_core::expression::Expression::TargetMaxUltimateResource {
                        target: Target::SelfUnit,
                    },
                },
            ],
        ));
        s.max_actions = 1;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(0)).ultimate_resource.unwrap(), value - 6.);
        close(state(&r, UnitId(0)).energy, 10.);
    }
}
#[test]
fn fill_uses_normal_energy_when_there_is_no_special_balance() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 10.)]],
    );
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("burst", vec![damage(75., Target::AbilityTarget)])
    });
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::FillUltimate {
            target: Target::SelfUnit,
        }],
    ));
    s.max_actions = 1;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 925.);
    close(r.elapsed_av, 0.);
}
#[test]
fn leaving_formation_keeps_turn_and_frees_slot() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![
            unit(UnitId(1), 70.),
            unit(UnitId(2), 60.),
            unit(UnitId(3), 10.),
        ]],
    );
    s.mechanics.queue_capacity = Some(2);
    s.mechanics.enemy_reserves.insert(UnitId(3), UnitId(2));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::SetEnemyFormation { present: false }],
    ));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![Effect::SummonEnemy {
            delay_ratio: 1.,
            nearest_end: false,
            inherit_hp: false,
        }],
    ));
    s.allies[0].actions = vec![action("wave", vec![damage(100., Target::AllEnemies)])];
    s.waves[0][0].actions = vec![action(
        "return",
        vec![Effect::SetEnemyFormation { present: true }],
    )];
    s.waves[0][2].initial_hp = 50.;
    s.max_actions = 1;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 1000.);
    close(state(&r, UnitId(3)).hp, 0.);
    s.max_actions = 4;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 900.);
    s.waves[0][2].initial_hp = 500.;
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("enemy formation is full"));
}
