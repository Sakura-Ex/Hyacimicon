use crate::common;
use battle_core::modifiers::{ModifierDefinition, StackMode};
use battle_core::{diagnostics::simulate, elements::*, expression::Expression, model::*};
use common::*;

fn num(value: f64) -> Expression {
    Expression::Constant { value }
}
fn elemental(element: DamageElement, target: Target) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: num(0.0),
        flat: num(100.0),
        element,
        attack_type: AttackType::Pursued,
        can_crit: false,
        target,
    }
}
fn profile() -> ElementProfile {
    ElementProfile {
        damage_bonus: Element::ALL.into_iter().map(|e| (e, 0.0)).collect(),
        resistance: Element::ALL.into_iter().map(|e| (e, 0.0)).collect(),
    }
}
fn install_panels(s: &mut Scenario) {
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(u.id, profile());
    }
}

fn mark(key: &str) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: num(1.0),
        target: Target::SelfUnit,
    }
}
fn when_pursued(effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::ActionKind {
                    kind: ActionKind::Skill,
                },
                Condition::HitAttackType {
                    attack_type: AttackType::Pursued,
                },
            ],
        },
        then_effects: effects,
        else_effects: vec![],
    }
}

fn insert_hit() -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: num(0.0),
        flat: num(10.0),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type: AttackType::Insert,
        can_crit: false,
        target: Target::AbilityTarget,
    }
}

fn on_match(condition: Condition, key: &str) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![mark(key)],
        else_effects: vec![],
    }
}

fn aliased_direct(regarded_as: AttackType, effects: Vec<Effect>) -> Effect {
    Effect::WithAttackTypeAlias {
        original: AttackType::Direct,
        regarded_as,
        effects,
    }
}

fn alias_scene(outer: Effect, response: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 200.)],
        vec![vec![unit(UnitId(1), 10.)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "hit",
        vec![aliased_direct(AttackType::Insert, vec![outer])],
    )];
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(UnitId(0), BattleEvent::BeforeDamage, response)
    });
    s
}

#[test]
fn same_source_listener_attack_starts_without_the_outer_alias() {
    let hit = damage(3., Target::AllEnemies);
    for child in [
        Effect::AttackInstance {
            effects: vec![hit.clone()],
        },
        hit,
    ] {
        let mut s = alias_scene(
            damage(10., Target::AllEnemies),
            vec![
                child,
                on_match(
                    Condition::HitAttackType {
                        attack_type: AttackType::Insert,
                    },
                    "pending",
                ),
            ],
        );
        // 分组前还没有逐击快照，监听仍按被观察攻击的类别判断。
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BeforeGroupHit,
            vec![on_match(Condition::IncomingFollowUp, "group")],
        ));
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::IncomingFollowUp,
                then_effects: vec![Effect::DynamicEnergy {
                    amount: Expression::Event {
                        field: EventValue::Damage,
                    },
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        ));
        let r = simulate(&s, 1, true).unwrap();
        let hero = state(&r, UnitId(0));
        close(state(&r, UnitId(1)).hp, 987.);
        close(hero.dynamic_values[&"group".into()], 1.);
        close(hero.dynamic_values[&"pending".into()], 1.);
        close(hero.energy, 10.);
    }
}

#[test]
fn listener_alias_applies_to_its_own_nested_attacks_and_restores_the_outer_alias() {
    let attack = |amount| Effect::AttackInstance {
        effects: vec![damage(amount, Target::AllEnemies)],
    };
    let s = alias_scene(
        attack(10.),
        vec![
            aliased_direct(
                AttackType::Ultimate,
                vec![attack(3.), damage(4., Target::AllEnemies)],
            ),
            attack(5.),
        ],
    );
    let r = simulate(&s, 1, true).unwrap();
    let hits: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| (e.amount.unwrap(), e.regarded_attack_type))
        .collect();
    assert_eq!(
        hits,
        [
            (3., Some(AttackType::Ultimate)),
            (4., Some(AttackType::Ultimate)),
            (5., None),
            (10., Some(AttackType::Insert)),
        ]
    );
}

#[test]
fn opening_follow_up_aliases_only_matching_hits_in_the_source_scope() {
    use battle_core::engine::{BattleSession, BattleStep};

    let mut hero = unit(UnitId(0), 100.0);
    hero.initial_energy = 23.0;
    hero.actions = vec![Action {
        kind: ActionKind::FollowUp,
        ..action(
            "technique",
            vec![
                Effect::WithAttackTypeAlias {
                    original: AttackType::Insert,
                    regarded_as: AttackType::Ultimate,
                    effects: vec![
                        insert_hit(),
                        Effect::WithAttackTypeAlias {
                            original: AttackType::Insert,
                            regarded_as: AttackType::Pursued,
                            effects: vec![insert_hit()],
                        },
                        insert_hit(),
                    ],
                },
                insert_hit(),
                Effect::AttackFinish,
            ],
        )
    }];
    let mut input = scenario(
        vec![hero, unit(UnitId(1), 90.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    install_panels(&mut input);
    input.max_actions = 1;
    let hit_kind = |attack_type| Condition::HitAttackType { attack_type };
    let listener = |owner: UnitId, event, uses, effects| Trigger {
        owner: owner.into(),
        event,
        subject: (event != BattleEvent::WaveStart).then_some(EventId::Unit(UnitId(0))),
        action: None,
        uses,
        effects,
        expires_on: None,
        duration: 0,
    };
    input.mechanics.triggers = vec![
        listener(
            UnitId(0),
            BattleEvent::WaveStart,
            1,
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("technique".into()),
                target: Target::SelfUnit,
            }],
        ),
        listener(UnitId(1), BattleEvent::Hit, 1, vec![insert_hit()]),
        listener(
            UnitId(0),
            BattleEvent::Hit,
            0,
            vec![
                on_match(hit_kind(AttackType::Insert), "is_insert"),
                on_match(hit_kind(AttackType::Ultimate), "is_ultimate_hit"),
                on_match(hit_kind(AttackType::Pursued), "is_pursued_hit"),
            ],
        ),
        listener(
            UnitId(0),
            BattleEvent::AfterAttack,
            0,
            vec![on_match(
                hit_kind(AttackType::Ultimate),
                "after_attack_ultimate",
            )],
        ),
        listener(
            UnitId(0),
            BattleEvent::ActionEnd,
            0,
            vec![on_match(
                Condition::ActionKind {
                    kind: ActionKind::Ultimate,
                },
                "ultimate_action",
            )],
        ),
        listener(UnitId(0), BattleEvent::TurnStart, 0, vec![mark("new_turn")]),
    ];

    let mut session = BattleSession::new(&input, 41).unwrap();
    let BattleStep::Decision(opening) = session.advance().unwrap() else {
        panic!("expected opening decision");
    };
    assert!(opening.legal.is_empty());

    let result = simulate(&input, 41, true).unwrap();
    let hits: Vec<_> = result
        .events
        .iter()
        .filter(|event| event.kind == "damage")
        .map(|event| {
            (
                event.actor.clone(),
                event.attack_type.unwrap(),
                event.regarded_attack_type,
            )
        })
        .collect();
    assert_eq!(
        hits,
        [
            (
                EventId::Unit(UnitId(0)),
                AttackType::Insert,
                Some(AttackType::Ultimate)
            ),
            (EventId::Unit(UnitId(1)), AttackType::Insert, None),
            (
                EventId::Unit(UnitId(0)),
                AttackType::Insert,
                Some(AttackType::Pursued)
            ),
            (
                EventId::Unit(UnitId(0)),
                AttackType::Insert,
                Some(AttackType::Ultimate)
            ),
            (EventId::Unit(UnitId(0)), AttackType::Insert, None),
        ]
    );
    let count = |key| {
        result
            .events
            .iter()
            .filter(|event| event.kind == "dynamic_value" && event.action.as_deref() == Some(key))
            .count()
    };
    assert_eq!(count("is_insert"), 4);
    assert_eq!(count("is_ultimate_hit"), 2);
    assert_eq!(count("is_pursued_hit"), 1);
    for key in ["after_attack_ultimate", "ultimate_action", "new_turn"] {
        assert_eq!(count(key), 0);
    }
    assert_eq!(result.remaining_av, 1000.0);
    assert_eq!(state(&result, UnitId(0)).energy, 23.0);
}

#[test]
fn hit_listener_checks_the_bound_defender_and_pursued_damage_does_not_recurse() {
    let scoped_status = Condition::HasModifier {
        id: "slow".into(),
        target: Target::ContextTarget,
    };
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action(
        "strike",
        vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::All,
            effects: vec![damage(10.0, Target::ContextTarget)],
        }],
    )];
    let mut slow = unit(UnitId(1), 1.0);
    slow.initial_hp = 900.0;
    let mut input = scenario(vec![hero], vec![vec![slow, unit(UnitId(2), 1.0)]]);
    input.max_actions = 1;
    install_panels(&mut input);
    input.mechanics.modifier_definitions.insert(
        "slow".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    input.mechanics.triggers = vec![
        Trigger {
            owner: EventId::Unit(UnitId(0)),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            effects: vec![Effect::AddModifier {
                id: "slow".into(),
                stacks: num(1.0),
                target: Target::EnemyLowestHp,
            }],
            expires_on: None,
            duration: 0,
        },
        Trigger {
            owner: EventId::Unit(UnitId(0)),
            event: BattleEvent::Hit,
            subject: Some(EventId::Unit(UnitId(0))),
            action: None,
            uses: 0,
            effects: vec![Effect::Conditional {
                condition: Condition::All {
                    conditions: vec![
                        Condition::HitAttackType {
                            attack_type: AttackType::Direct,
                        },
                        scoped_status.clone(),
                    ],
                },
                then_effects: vec![Effect::WithEnemyTargets {
                    selection: EnemyTargetSelection::All,
                    effects: vec![Effect::Conditional {
                        condition: scoped_status.clone(),
                        then_effects: vec![elemental(
                            DamageElement::Fixed {
                                element: Element::Imaginary,
                            },
                            Target::ContextTarget,
                        )],
                        else_effects: vec![],
                    }],
                }],
                else_effects: vec![],
            }],
            expires_on: None,
            duration: 0,
        },
    ];
    let result = simulate(&input, 42, true).unwrap();
    close(state(&result, UnitId(1)).hp, 790.0);
    close(state(&result, UnitId(2)).hp, 990.0);

    input.allies[0].actions[0]
        .effects
        .push(Effect::Conditional {
            condition: scoped_status,
            then_effects: vec![],
            else_effects: vec![],
        });
    assert_eq!(
        simulate(&input, 42, false).unwrap_err(),
        "context target modifier check used outside a target scope"
    );
}

#[test]
fn attack_finish_retargets_only_living_targets_already_hit_in_this_action() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "attack",
        vec![damage(10.0, Target::AbilityTarget), Effect::AttackFinish],
    )];
    let mut s = scenario(
        vec![a],
        vec![vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)]],
    );
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::AfterAttack,
        subject: Some(EventId::Unit(UnitId(0))),
        action: None,
        uses: 0,
        effects: vec![Effect::Repeat {
            count: num(2.0),
            effects: vec![Effect::RetargetAttackRandom {
                effects: vec![elemental(DamageElement::RandomAll, Target::ContextTarget)],
                empty_effects: vec![],
            }],
        }],
        expires_on: None,
        duration: 0,
    });
    install_panels(&mut s);
    s.max_actions = 1;
    let checked = s.clone();
    for trace in [false, true] {
        let r = simulate(&checked, 9, trace).unwrap();
        close(state(&r, UnitId(1)).hp, 790.0);
        close(state(&r, UnitId(2)).hp, 1000.0);
    }
    s.waves[0][0].initial_hp = 5.0;
    let r = simulate(&s, 9, true).unwrap();
    close(state(&r, UnitId(2)).hp, 1000.0);
    assert_eq!(r.events.iter().filter(|e| e.kind == "damage").count(), 1);
}

#[test]
fn explicit_element_panel_replaces_scalar_resistance_and_does_not_leak_to_nested_hits() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "wind",
        vec![elemental(
            DamageElement::Fixed {
                element: Element::Wind,
            },
            Target::AbilityTarget,
        )],
    )];
    a.actions[0].kind = ActionKind::Skill;
    a.actions[0]
        .effects
        .push(when_pursued(vec![mark("leaked_event")]));
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    install_panels(&mut s);
    s.mechanics
        .element_profiles
        .get_mut(&UnitId(0))
        .unwrap()
        .damage_bonus
        .insert(Element::Wind, 0.5);
    s.mechanics
        .element_profiles
        .get_mut(&UnitId(1))
        .unwrap()
        .resistance
        .insert(Element::Wind, 0.2);
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::Hit,
        subject: Some(EventId::Unit(UnitId(0))),
        action: None,
        uses: 1,
        effects: vec![when_pursued(vec![
            damage(100.0, Target::EnemyLowestHp),
            when_pursued(vec![mark("restored_pursued_in_skill")]),
        ])],
        expires_on: None,
        duration: 0,
    });
    s.max_actions = 1;
    let r = simulate(&s, 0, true).unwrap();
    let hits: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.amount.unwrap())
        .collect();
    assert_eq!(hits, vec![120.0, 100.0]);
    let kinds: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.attack_type)
        .collect();
    assert_eq!(
        kinds,
        vec![Some(AttackType::Pursued), Some(AttackType::Direct)]
    );
    assert_eq!(
        state(&r, UnitId(0))
            .dynamic_values
            .get(&"restored_pursued_in_skill".into()),
        Some(&1.0)
    );
    assert!(!state(&r, UnitId(0))
        .dynamic_values
        .contains_key(&"leaked_event".into()));
}

#[test]
fn lethal_pursuit_restores_hit_kind_after_nested_death_listener_damage() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "skill",
        vec![elemental(
            DamageElement::Fixed {
                element: Element::Wind,
            },
            Target::AbilityTarget,
        )],
    )];
    a.actions[0].kind = ActionKind::Skill;
    a.actions[0]
        .effects
        .push(when_pursued(vec![mark("leaked_event")]));
    let mut first = unit(UnitId(1), 1.0);
    first.initial_hp = 50.0;
    let mut s = scenario(vec![a], vec![vec![first, unit(UnitId(2), 1.0)]]);
    install_panels(&mut s);
    s.mechanics
        .element_profiles
        .get_mut(&UnitId(0))
        .unwrap()
        .damage_bonus
        .insert(Element::Wind, 0.5);
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::Death,
        subject: Some(EventId::Unit(UnitId(1))),
        action: None,
        uses: 1,
        effects: vec![when_pursued(vec![
            damage(100.0, Target::EnemyLowestHp),
            when_pursued(vec![mark("restored_death_context")]),
        ])],
        expires_on: None,
        duration: 0,
    });
    s.max_actions = 1;
    let r = simulate(&s, 0, true).unwrap();
    let hits: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| (e.amount.unwrap(), e.attack_type))
        .collect();
    assert_eq!(
        hits,
        vec![
            (150.0, Some(AttackType::Pursued)),
            (100.0, Some(AttackType::Direct))
        ]
    );
    close(state(&r, UnitId(2)).hp, 900.0);
    assert_eq!(
        state(&r, UnitId(0))
            .dynamic_values
            .get(&"restored_death_context".into()),
        Some(&1.0)
    );
    assert!(!state(&r, UnitId(0))
        .dynamic_values
        .contains_key(&"leaked_event".into()));
}

#[test]
fn missing_retarget_context_fails_during_execution() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "bad_target",
        vec![damage(100.0, Target::ContextTarget)],
    )];
    let input = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    assert_eq!(
        simulate(&input, 0, false).unwrap_err(),
        "context target used outside a retarget scope"
    );
}

#[test]
fn attack_bonus_filters_direct_actions_and_counts_matching_alias_once() {
    use battle_core::modifiers::{Property, PropertyChange};
    for (kind, expected) in [(ActionKind::Basic, 100.), (ActionKind::Skill, 150.)] {
        let mut hero = unit(UnitId(0), 100.);
        hero.actions = vec![Action {
            kind,
            ..action(
                "test",
                vec![
                    damage(100., Target::AbilityTarget),
                    Effect::WithAttackTypeAlias {
                        original: AttackType::Insert,
                        regarded_as: AttackType::Ultimate,
                        effects: vec![insert_hit()],
                    },
                    insert_hit(),
                ],
            )
        }];
        let mut input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
        input.max_actions = 1;
        install_panels(&mut input);
        let mut mount = Vec::new();
        for (id, skill, ultimate, insert, value) in [
            ("skill", true, false, false, 0.5),
            ("either", false, true, true, 0.2),
            ("ultimate", false, true, false, 0.1),
        ] {
            input.mechanics.modifier_definitions.insert(
                id.into(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties: vec![PropertyChange {
                        property: Property::HitBonus {
                            stat: battle_core::modifiers::HitStat::Damage,
                            filter: battle_core::modifiers::HitFilter::Attacks {
                                basic: false,
                                skill,
                                ultimate,
                                insert,
                            },
                        },
                        value: num(value),
                    }],
                },
            );
            mount.push(Effect::AddModifier {
                id: id.into(),
                stacks: num(1.),
                target: Target::SelfUnit,
            });
        }
        input.mechanics.triggers.push(Trigger {
            owner: UnitId(0).into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            effects: mount,
            expires_on: None,
            duration: 0,
        });
        let result = simulate(&input, 7, true).unwrap();
        let hits: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.kind == "damage")
            .map(|e| e.amount.unwrap())
            .collect();
        assert_eq!(hits.len(), 3);
        for (actual, expected) in hits.into_iter().zip([expected, 13., 12.]) {
            close(actual, expected);
        }
    }
}
