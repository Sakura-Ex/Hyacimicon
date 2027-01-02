//! 通过实际响应、队列、目标和尾段记录验证一次施放的恢复。
use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::{Expression as E, FieldValue},
    model::*,
};

fn write(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}

fn append(digit: f64) -> Effect {
    write(
        "order",
        E::Add {
            left: E::Multiply {
                left: E::Variable {
                    key: "order".into(),
                }
                .into(),
                right: E::Constant { value: 10. }.into(),
            }
            .into(),
            right: E::Constant { value: digit }.into(),
        },
    )
}

fn queue(scene: &mut Scenario, event: BattleEvent, action: &str, uses: u32) {
    scene.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        action: Some("series".into()),
        uses,
        ..Trigger::new(
            UnitId(1),
            event,
            vec![Effect::RequestAttackInsert {
                action: action.into(),
            }],
        )
    });
}

fn battle(body: Vec<Effect>) -> Scenario {
    let mut lead = unit(UnitId(0), 200.);
    lead.actions = vec![Action {
        sp_cost: 1,
        sp_gain: 2,
        ..action("series", body)
    }];
    let responder = unit(UnitId(1), 5.);
    let mut scene = scenario(
        vec![lead, responder],
        vec![vec![
            unit(UnitId(2), 1.),
            unit(UnitId(3), 1.),
            unit(UnitId(4), 1.),
        ]],
    );
    scene.ally_skill_points.initial = 1;
    scene.waves[0][0].initial_hp = 30.;
    scene.waves[0][2].initial_hp = 500.;
    scene.max_av = 51.;
    scene.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![write("order", E::Constant { value: 0. })],
    ));
    scene
}

#[test]
fn hit_and_completion_requests_share_a_parent_and_resume_once() {
    for (uses, count, order) in [(0, 3, 2111.), (2, 2, 211.)] {
        let mut scene = battle(vec![
            if uses == 0 {
                Effect::AttackInstance {
                    effects: vec![damage(10., Target::AbilityTarget); 3],
                }
            } else {
                Effect::Damage {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 10.,
                    hits: 3,
                    can_crit: false,
                    target: Target::AbilityTarget,
                }
            },
            Effect::ResolveAttackInserts,
            // 第一次回到这里时，队友已完成全部插入。重复结算点保持空队列。
            Effect::ResolveAttackInserts,
            Effect::Energy {
                amount: 7.,
                target: Target::SelfUnit,
            },
            write(
                "resumed",
                E::Field {
                    field: FieldValue::CastId,
                },
            ),
        ]);
        queue(&mut scene, BattleEvent::Hit, "hit", uses);
        queue(&mut scene, BattleEvent::AttackCompleted, "complete", 0);
        let owner = UnitId(1);
        let actions = &mut scene.allies[1].actions;
        actions.push(Action {
            kind: ActionKind::FollowUp,
            ..action(
                "hit",
                vec![
                    append(1.),
                    write(
                        "attack",
                        E::Field {
                            field: FieldValue::InsertAttackId,
                        },
                    ),
                    write(
                        "parent",
                        E::Field {
                            field: FieldValue::InsertCastId,
                        },
                    ),
                    write(
                        "old",
                        E::Instance {
                            target: Target::InsertPrimary,
                        },
                    ),
                    write(
                        "caster",
                        E::Instance {
                            target: Target::InsertAttacker,
                        },
                    ),
                    write(
                        "requester",
                        E::Instance {
                            target: Target::InsertRequester,
                        },
                    ),
                    damage(1., Target::AbilityTarget),
                ],
            )
        });
        actions.push(Action::insert_effects(
            "complete",
            vec![
                append(2.),
                write(
                    "end",
                    E::Field {
                        field: FieldValue::InsertAttackId,
                    },
                ),
                damage(5., Target::AbilityTarget),
            ],
        ));
        scene.mechanics.set_insert_ability_priority(
            owner,
            "complete",
            InsertAbilityPriority::BuffSelf,
        );
        scene
            .mechanics
            .set_insert_ability_priority(owner, "hit", InsertAbilityPriority::Attack);
        scene.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(0).into()),
            action: Some("series".into()),
            ..Trigger::new(owner, BattleEvent::ActionEnd, vec![append(3.)])
        });
        let r = simulate(&scene, 17).unwrap();
        assert_eq!(r.actions, 1 + count);
        assert_eq!(r.ally_skill_points, 2);
        let lead = state(&r, UnitId(0));
        close(lead.energy, 7.);
        close(lead.dynamic_values[&"resumed".into()], 1.);
        let values = &state(&r, owner).dynamic_values;
        for (key, expected) in [
            ("order", order * 10. + 3.),
            ("parent", 1.),
            ("attack", 1.),
            ("end", 1.),
            ("old", 3.),
            ("caster", 1.),
            ("requester", 2.),
        ] {
            assert_eq!(values[&key.into()], expected, "{key}");
        }
        close(state(&r, UnitId(2)).hp, 0.);
        close(state(&r, UnitId(3)).hp, 1000.);
        close(state(&r, UnitId(4)).hp, 495. - f64::from(count));
    }
}

#[test]
fn queued_targets_survive_the_boundary_and_exclude_the_defeated_center() {
    let mut scene = battle(vec![Effect::AttackInstance {
        effects: vec![damage(30., Target::AllEnemies)],
    }]);
    queue(&mut scene, BattleEvent::AttackCompleted, "mark", 0);
    scene.allies[1].actions.push(Action::insert_effects(
        "mark",
        vec![
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::InsertTargets,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![Effect::Energy {
                    amount: 2.,
                    target: Target::ContextTarget,
                }],
            },
            write(
                "attack",
                E::Field {
                    field: FieldValue::InsertAttackId,
                },
            ),
        ],
    ));
    let r = simulate(&scene, 17).unwrap();
    close(state(&r, UnitId(1)).dynamic_values[&"attack".into()], 1.);
    for (id, energy) in [(2, 0.), (3, 2.), (4, 2.)] {
        close(state(&r, UnitId(id)).energy, energy);
    }
}

#[test]
fn mid_attack_checkpoint_returns_to_the_same_implicit_attack() {
    let mut scene = battle(vec![
        damage(1., Target::AbilityTarget),
        Effect::ResolveAttackInserts,
        damage(1., Target::AbilityTarget),
        Effect::ResolveAttackInserts,
    ]);
    queue(&mut scene, BattleEvent::Hit, "hit", 0);
    queue(&mut scene, BattleEvent::AttackCompleted, "end", 0);
    let actions = &mut scene.allies[1].actions;
    actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("hit", vec![append(1.), damage(2., Target::AbilityTarget)])
    });
    actions.push(Action::insert_effects(
        "end",
        vec![
            append(2.),
            write(
                "attack",
                E::Field {
                    field: FieldValue::InsertAttackId,
                },
            ),
        ],
    ));
    let r = simulate(&scene, 17).unwrap();
    assert_eq!(r.actions, 3);
    let values = &state(&r, UnitId(1)).dynamic_values;
    close(values[&"order".into()], 112.);
    close(values[&"attack".into()], 1.);
    close(state(&r, UnitId(2)).hp, 24.);
}
