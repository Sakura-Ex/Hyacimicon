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
            vec![Effect::request_attack_insert(action)],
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

#[test]
fn wrapped_checkpoints_keep_outer_hits_and_settle_completion_before_return() {
    use battle_core::{dynamic_scope::DynamicScope, variables::VariableId};
    let scope = DynamicScope::Ability;
    let id = VariableId::new(0);
    let checkpoint = |key| {
        ability_branch(vec![
            Effect::SetScopedDynamicValue {
                scope,
                id,
                value: E::Constant { value: 7. },
            },
            Effect::ResolveAttackInserts,
            write(
                key,
                E::TargetEnergy {
                    target: Target::SelfUnit,
                },
            ),
            write("saved", E::ScopedVariable { scope, id }),
        ])
    };
    let mut scene = battle(vec![
        damage(1., Target::AbilityTarget),
        checkpoint("mid"),
        ability_branch(vec![damage(1., Target::AbilityTarget), checkpoint("end")]),
    ]);
    for (event, name, amount) in [
        (BattleEvent::Hit, "hit", 1.),
        (BattleEvent::AttackCompleted, "complete", 10.),
    ] {
        queue(&mut scene, event, name, 0);
        scene.allies[1].actions.push(Action::insert_effects(
            name,
            vec![
                Effect::Energy {
                    target: Target::InsertAttacker,
                    amount,
                },
                write(
                    "attack",
                    E::Field {
                        field: FieldValue::InsertAttackId,
                    },
                ),
            ],
        ));
    }
    let result = simulate(&scene, 17).unwrap();
    let caster = state(&result, UnitId(0));
    for (key, expected) in [("mid", 1.), ("end", 12.), ("saved", 7.)] {
        assert_eq!(caster.dynamic_values[&key.into()], expected, "{key}");
    }
    close(caster.energy, 12.);
    close(
        state(&result, UnitId(1)).dynamic_values[&"attack".into()],
        1.,
    );
    close(state(&result, UnitId(2)).hp, 28.);
}

#[test]
fn nested_attacks_and_listeners_cannot_take_the_cast_checkpoint() {
    let effects = vec![ability_branch(vec![Effect::ResolveAttackInserts])];
    for body in [
        Effect::AttackSegment {
            effects: effects.clone(),
        },
        Effect::AttackInstance {
            effects: effects.clone(),
        },
    ] {
        let err = simulate(&battle(vec![body]), 17).unwrap_err();
        assert!(err.contains("action checkpoint"), "{err}");
    }
    let mut scene = battle(vec![damage(1., Target::AbilityTarget)]);
    scene
        .mechanics
        .register_trigger(Trigger::new(UnitId(0), BattleEvent::Hit, effects));
    let err = simulate(&scene, 17).unwrap_err();
    assert!(err.contains("action checkpoint"), "{err}");
}

#[test]
fn inline_ability_keeps_one_attack_across_repeated_target_lists() {
    let mut scene = battle(vec![
        Effect::AddAbility {
            id: "relay".into(),
            variables: vec![],
            target: Target::SelfUnit,
        },
        Effect::WithAttachedAbility {
            id: "relay".into(),
            effects: vec![
                Effect::OpenDeathWindow,
                Effect::Repeat {
                    count: E::Constant { value: 2. },
                    effects: vec![Effect::WithEnemyTargets {
                        selection: EnemyTargetSelection::All,
                        effects: vec![ability_branch(vec![
                            damage(1., Target::ContextTarget),
                            Effect::ResolveAttackInserts,
                            Effect::Energy {
                                target: Target::ContextTarget,
                                amount: 1.,
                            },
                            write(
                                "after",
                                E::TargetEnergy {
                                    target: Target::SelfUnit,
                                },
                            ),
                        ])],
                    }],
                },
                Effect::CloseDeathWindow,
            ],
        },
    ]);
    scene
        .mechanics
        .ability_lifecycles
        .insert("relay".into(), AbilityLifecycle::default());
    queue(&mut scene, BattleEvent::AttackCompleted, "done", 0);
    scene.allies[1].actions.push(Action::insert_effects(
        "done",
        vec![Effect::Energy {
            target: Target::InsertAttacker,
            amount: 10.,
        }],
    ));
    let r = simulate(&scene, 17).unwrap();
    let caster = state(&r, UnitId(0));
    close(caster.dynamic_values[&"after".into()], 10.);
    close(caster.energy, 10.);
    for (id, hp) in [(2, 28.), (3, 998.), (4, 498.)] {
        let target = state(&r, UnitId(id));
        close(target.hp, hp);
        close(target.energy, 2.);
    }
}

#[test]
fn delegated_requests_keep_each_center_and_argument_in_both_windows() {
    use battle_core::{dynamic_scope::DynamicScope, variables::VariableId};
    for checkpoint in [true, false] {
        for pure in [false, true] {
            let mut body = vec![damage(1., Target::AbilityTarget)];
            if checkpoint {
                body.push(Effect::ResolveAttackInserts);
            }
            let mut s = battle(body);
            let owner = UnitId(0);
            let target = Target::ContextTarget;
            let request = |value| Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Slot {
                        row: BattleRow::Front,
                        slot: 1,
                    },
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![Effect::RequestAttackInsert {
                    action: "relay".into(),
                    performer: Some(Target::ActionCaster),
                    primary: Some(target),
                    arguments: [(0, E::Constant { value })].into(),
                }],
            };
            s.mechanics.register_trigger(Trigger {
                action: Some("series".into()),
                ..Trigger::new(UnitId(1), BattleEvent::Hit, vec![request(2.), request(7.)])
            });
            s.mechanics
                .dynamic_values
                .entry(owner)
                .or_default()
                .insert("digits".into(), 0.);
            let mut relay = Action::insert_effects(
                "relay",
                vec![
                    write(
                        "digits",
                        E::Add {
                            left: E::Multiply {
                                left: E::Variable {
                                    key: "digits".into(),
                                }
                                .into(),
                                right: E::Constant { value: 10. }.into(),
                            }
                            .into(),
                            right: E::ScopedVariable {
                                scope: DynamicScope::Ability,
                                id: VariableId::new(0),
                            }
                            .into(),
                        },
                    ),
                    write(
                        "old",
                        E::Instance {
                            target: Target::InsertPrimary,
                        },
                    ),
                    write(
                        "requester",
                        E::Instance {
                            target: Target::InsertRequester,
                        },
                    ),
                    damage(3., Target::AbilityTarget),
                ],
            );
            if !pure {
                relay.kind = ActionKind::FollowUp;
            }
            s.allies[0].actions.push(relay);
            let r = simulate(&s, 17).unwrap();
            let v = &state(&r, owner).dynamic_values;
            close(v[&"digits".into()], 27.);
            close(v[&"old".into()], 3.);
            close(v[&"requester".into()], 2.);
            close(state(&r, UnitId(3)).hp, 994.);
        }
    }
}

#[test]
fn failed_compound_check_aborts_then_releases_the_slot() {
    for pure in [false, true] {
        for checkpoint in [false, true] {
            let mut body = vec![damage(1., Target::AbilityTarget)];
            if checkpoint {
                body.push(Effect::ResolveAttackInserts);
            }
            let mut s = battle(body);
            let owner = UnitId(1);
            let mut reply = Action::insert_effects(
                "reply",
                vec![append(2.), damage(3., Target::AbilityTarget)],
            );
            if !pure {
                reply.kind = ActionKind::FollowUp;
            }
            s.allies[1].actions.push(reply);
            let buff = war_buff(&mut s, "ready", &[]);
            s.mechanics
                .set_insert_ability_priority(owner, "reply", InsertAbilityPriority::Attack)
                .condition = Some(Condition::All {
                conditions: vec![
                    Condition::TargetLife {
                        target: Target::AbilityTarget,
                        state: UnitLifeState::Alive,
                    },
                    Condition::HasModifier {
                        target: Target::SelfUnit,
                        id: "ready".into(),
                    },
                ],
            });
            queue(&mut s, BattleEvent::Hit, "reply", 1);
            let abort = if pure {
                BattleEvent::InsertEffectsAbort
            } else {
                BattleEvent::InsertActionAbort
            };
            s.mechanics.register_trigger(Trigger {
                uses: 1,
                ..Trigger::new(
                    owner,
                    abort,
                    vec![
                        append(1.),
                        buff,
                        Effect::Request {
                            kind: if pure {
                                RequestKind::InsertEffects
                            } else {
                                RequestKind::FollowUp
                            },
                            action: Some("reply".into()),
                            target: if pure {
                                Target::EventTarget
                            } else {
                                Target::SelfUnit
                            },
                        },
                    ],
                )
            });
            let r = simulate(&s, 17).unwrap();
            close(state(&r, owner).dynamic_values[&"order".into()], 12.);
            close(state(&r, UnitId(2)).hp, 26.);
        }
    }
}

#[test]
fn rescue_precedes_healing_and_requires_a_pending_ally() {
    let mut s = battle(vec![
        Effect::OpenDeathWindow,
        damage(1200., Target::AbilityTarget),
        Effect::ResolveAttackInserts,
        Effect::CloseDeathWindow,
    ]);
    let owner = UnitId(3);
    s.mechanics
        .dynamic_values
        .entry(owner)
        .or_default()
        .insert("order".into(), 0.);
    for (id, priority, effects) in [
        ("heal", InsertAbilityPriority::HealAlly, vec![append(8.)]),
        (
            "rescue",
            InsertAbilityPriority::ReviveAlly,
            vec![
                append(5.),
                Effect::AvertDeath {
                    hp: E::Constant { value: 100. },
                },
            ],
        ),
    ] {
        s.waves[0][1]
            .actions
            .push(Action::insert_effects(id, effects));
        s.mechanics.set_insert_ability_priority(owner, id, priority);
        s.mechanics.register_trigger(Trigger {
            action: Some("series".into()),
            ..Trigger::new(
                owner,
                BattleEvent::Hit,
                vec![Effect::request_attack_insert(id)],
            )
        });
    }
    let r = simulate(&s, 17).unwrap();
    close(state(&r, owner).dynamic_values[&"order".into()], 58.);
    close(state(&r, UnitId(2)).hp, 100.);
    // 已经恢复的同一条生命不能再次领取第二次救援。
    s.mechanics.register_trigger(Trigger {
        action: Some("series".into()),
        ..Trigger::new(
            owner,
            BattleEvent::Hit,
            vec![Effect::request_attack_insert("rescue")],
        )
    });
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::InsertEffectsAbort,
        vec![append(1.)],
    ));
    let r = simulate(&s, 17).unwrap();
    close(state(&r, owner).dynamic_values[&"order".into()], 518.);
}
