//! 每次实际伤害结算共享同一份事件读数。
mod after_hit;
mod segments;
mod shared;
mod sources;
mod tags;

use crate::common::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    engine::simulate,
    expression::Expression,
    model::*,
};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("strike", effects)];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s
}

fn listen(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: UnitId(0).into(),
        event,
        subject: Some(UnitId(0).into()),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn record(key: &str, field: EventValue) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Event { field },
        target: Target::SelfUnit,
    }
}

fn read(key: &str, from: &str) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Variable { key: from.into() },
        target: Target::SelfUnit,
    }
}

#[test]
fn shielded_damage_resolves_after_hit_and_before_shield_break() {
    let mut s = scene(vec![damage(30., Target::AllEnemies)]);
    s.mechanics.triggers = vec![
        Trigger {
            owner: UnitId(1).into(),
            subject: None,
            ..listen(
                BattleEvent::BattleStart,
                vec![Effect::Shield {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 30.,
                    max_total: 30.,
                    duration_turns: 1,
                    target: Target::SelfUnit,
                }],
            )
        },
        listen(BattleEvent::Hit, vec![record("hit", EventValue::Damage)]),
        listen(
            BattleEvent::DamageResolved,
            vec![
                read("resolved", "hit"),
                record("shield", EventValue::ShieldAbsorbed),
                record("loss", EventValue::HpLoss),
                Effect::Energy {
                    amount: 1.,
                    target: Target::EventTarget,
                },
            ],
        ),
        Trigger {
            subject: Some(UnitId(1).into()),
            ..listen(BattleEvent::ShieldBroken, vec![read("broken", "resolved")])
        },
    ];
    let r = simulate(&s, 42).unwrap();
    let values = &state(&r, UnitId(0)).dynamic_values;
    close(values[&"broken".into()], 30.);
    close(values[&"shield".into()], 30.);
    close(values[&"loss".into()], 0.);
    close(state(&r, UnitId(1)).energy, 1.);
}

#[test]
fn break_resolves_without_hit_and_hp_costs_are_excluded() {
    let mut s = scene(vec![
        Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.1 },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        },
        Effect::ElementalToughness {
            amount: 10.,
            element: Element::Fire,
            ignore_weakness: 1.,
            efficiency: 0.,
            super_break: None,
            break_damage: BreakDamage {
                level_multiplier: 10.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target: Target::AllEnemies,
        },
    ]);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 10.);
    s.mechanics.max_toughness.insert(UnitId(1), 20.);
    s.mechanics.opening_enemy_hp_loss_percent = 5;
    s.mechanics.triggers = vec![
        Trigger {
            subject: None,
            ..listen(
                BattleEvent::DamageResolved,
                vec![
                    record("damage", EventValue::Damage),
                    Effect::Energy {
                        amount: 1.,
                        target: Target::SelfUnit,
                    },
                ],
            )
        },
        listen(
            BattleEvent::Hit,
            vec![Effect::Energy {
                amount: 10.,
                target: Target::SelfUnit,
            }],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    close(hero.energy, 1.);
    close(hero.dynamic_values[&"damage".into()], 20.);
    close(hero.hp, 900.);
    close(state(&r, UnitId(1)).hp, 930.);
}

#[test]
fn nested_attack_cannot_change_the_outer_hit_snapshot() {
    use EventValue::*;
    let mut s = scene(vec![Effect::AttackInstance {
        effects: vec![damage(12., Target::AllEnemies)],
    }]);
    let fields = [AttackId, SegmentIndex, HitIndex, TargetCount, Damage];
    let mut on_hit: Vec<_> = fields
        .iter()
        .map(|&field| record(&format!("hit_{field:?}"), field))
        .collect();
    on_hit.push(Effect::AttackInstance {
        effects: vec![damage(3., Target::AllEnemies)],
    });
    on_hit.push(record("restored_id", AttackId));
    s.mechanics.triggers = vec![
        Trigger {
            uses: 1,
            ..listen(BattleEvent::Hit, on_hit)
        },
        listen(
            BattleEvent::DamageResolved,
            fields
                .iter()
                .map(|&field| record(&format!("resolved_{field:?}"), field))
                .collect(),
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 985.);
    let values = &state(&r, UnitId(0)).dynamic_values;
    for field in fields {
        close(
            values[&format!("hit_{field:?}").into()],
            values[&format!("resolved_{field:?}").into()],
        );
    }
    close(
        values[&"restored_id".into()],
        values[&"hit_AttackId".into()],
    );
    close(values[&"resolved_Damage".into()], 12.);
    close(values[&"resolved_HitIndex".into()], 1.);
    close(values[&"resolved_SegmentIndex".into()], 1.);
    close(values[&"resolved_TargetCount".into()], 1.);
}

#[test]
fn unrelated_events_have_no_attack_snapshot() {
    for field in [
        EventValue::AttackId,
        EventValue::SegmentIndex,
        EventValue::HitIndex,
        EventValue::TargetCount,
    ] {
        let mut s = scene(vec![damage(1., Target::AllEnemies)]);
        s.mechanics.triggers.push(Trigger {
            subject: None,
            ..listen(BattleEvent::BattleStart, vec![record("invalid", field)])
        });
        assert!(simulate(&s, 42).unwrap_err().contains("attack context"));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn event_and_value_names_round_trip() {
    let value = serde_json::to_value(listen(
        BattleEvent::DamageResolved,
        vec![record("id", EventValue::AttackId)],
    ))
    .unwrap();
    assert_eq!(value["event"], "damage_resolved");
    let decoded: Trigger = serde_json::from_value(value).unwrap();
    assert_eq!(decoded.event, BattleEvent::DamageResolved);
    for (field, name) in [
        (EventValue::AttackId, "attack_id"),
        (EventValue::SegmentIndex, "segment_index"),
        (EventValue::HitIndex, "hit_index"),
        (EventValue::TargetCount, "target_count"),
    ] {
        assert_eq!(serde_json::to_value(field).unwrap(), name);
    }
}

fn additional(flat: f64, counts_as_hit: bool) -> Effect {
    additional_to(flat, counts_as_hit, Target::AllEnemies)
}

fn additional_to(flat: f64, counts_as_hit: bool, target: Target) -> Effect {
    Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: flat },
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Pursued,
        can_crit: false,
        target,
        counts_as_hit,
    }
}

fn install_profiles(s: &mut Scenario) {
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(
            u.id,
            ElementProfile {
                damage_bonus: Element::ALL.into_iter().map(|e| (e, 0.)).collect(),
                resistance: Element::ALL.into_iter().map(|e| (e, 0.)).collect(),
            },
        );
    }
}

fn reward(amount: f64) -> Effect {
    Effect::Energy {
        amount,
        target: Target::SelfUnit,
    }
}

fn flagged(flag: EventFlag, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::EventFlag { flag },
        then_effects,
        else_effects: vec![],
    }
}

#[test]
fn early_additions_accumulate_per_life_without_creating_recipients() {
    use BattleEvent::*;
    for callback in [BeforeGroupHit, BeforeFirstHit, BeforeDamage] {
        for all in [false, true] {
            let target = if all {
                Target::AllEnemies
            } else {
                Target::EnemyLowestHp
            };
            let mut s = scene(vec![damage(100., target)]);
            let (hero, first, second) = (UnitId(0), UnitId(1), UnitId(2));
            s.waves[0][0].initial_hp = 900.;
            s.waves[0].push(unit(second, 1.));
            install_profiles(&mut s);
            s.mechanics.triggers = vec![
                Trigger {
                    uses: 1,
                    ..listen(callback, vec![additional(5., false)])
                },
                listen(
                    DamageResolved,
                    vec![flagged(
                        EventFlag::AdditionalDamage,
                        vec![
                            record("addition", EventValue::AttackId),
                            record("added", EventValue::TargetAttackDamage),
                        ],
                    )],
                ),
                listen(
                    Hit,
                    vec![
                        record("direct", EventValue::AttackId),
                        record("total", EventValue::AttackDamage),
                        record("target", EventValue::TargetAttackDamage),
                    ],
                ),
                listen(
                    AttackCompleted,
                    vec![
                        record("hits", EventValue::HitIndex),
                        record("targets", EventValue::TargetCount),
                    ],
                ),
            ];
            for recipient in [first, second] {
                s.mechanics.register_trigger(Trigger {
                    subject: Some(recipient.into()),
                    ..Trigger::new(
                        recipient,
                        UnitAttacked,
                        vec![
                            reward(1.),
                            record("received", EventValue::TargetAttackDamage),
                        ],
                    )
                });
            }
            let r = simulate(&s, 1).unwrap();
            let v = &state(&r, hero).dynamic_values;
            let count = if all { 2. } else { 1. };
            assert_eq!(v[&"addition".into()], v[&"direct".into()]);
            assert_eq!((v[&"hits".into()], v[&"targets".into()]), (count, count));
            assert_eq!((v[&"added".into()], v[&"target".into()]), (5., 105.));
            assert_eq!(v[&"total".into()], 10. + count * 100.);
            let a = state(&r, first);
            let b = state(&r, second);
            assert_eq!(
                (a.hp, a.energy, a.dynamic_values[&"received".into()]),
                (795., 1., 105.)
            );
            if all {
                assert_eq!(
                    (b.hp, b.energy, b.dynamic_values[&"received".into()]),
                    (895., 1., 105.)
                );
            } else {
                assert_eq!((b.hp, b.energy), (995., 0.));
            }
        }
    }
}

#[test]
fn an_addition_survives_cancellation_but_does_not_follow_a_revived_target() {
    use BattleEvent::*;
    let (hero, victim) = (UnitId(0), UnitId(1));
    let mut s = scene(vec![
        damage(80., Target::AllEnemies),
        damage(100., Target::AllEnemies),
    ]);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    install_profiles(&mut s);
    s.mechanics.triggers = vec![
        Trigger {
            uses: 1,
            ..listen(
                BeforeDamage,
                vec![
                    additional(5., false),
                    Effect::TrueDamage {
                        target: Target::EventTarget,
                        amount: Expression::Constant { value: 1000. },
                    },
                ],
            )
        },
        listen(BeforeGroupHit, vec![reward(1.)]),
        listen(BeforeFirstHit, vec![reward(10.)]),
        listen(
            AttackCompleted,
            vec![
                record("hits", EventValue::HitIndex),
                record("targets", EventValue::TargetCount),
                record("total", EventValue::AttackDamage),
            ],
        ),
        Trigger::new(victim, BeforeBeingAttacked, vec![reward(1.)]),
        Trigger::new(
            victim,
            UnitAttacked,
            vec![
                reward(10.),
                record("received", EventValue::TargetAttackDamage),
            ],
        ),
    ];
    let r = simulate(&s, 1).unwrap();
    let actor = state(&r, hero);
    let values = &actor.dynamic_values;
    assert_eq!(
        (values[&"hits".into()], values[&"targets".into()]),
        (1., 1.)
    );
    assert_eq!((actor.energy, values[&"total".into()]), (22., 105.));
    // 首击实扣的附伤留在整次攻击。原生命没有受击资格，新生命重新进入首次响应。
    let target = state(&r, victim);
    assert_eq!(
        (
            target.hp,
            target.energy,
            target.dynamic_values[&"received".into()]
        ),
        (400., 12., 100.)
    );
}

#[test]
fn additional_damage_can_notify_hit_without_extending_the_attack() {
    use BattleEvent::*;
    use EventValue::*;
    for counts_as_hit in [false, true] {
        let mut s = scene(vec![
            damage(12., Target::AbilityTarget),
            additional(3., counts_as_hit),
        ]);
        s.waves[0][0].initial_hp = 900.;
        s.waves[0].push(unit(UnitId(2), 1.));
        install_profiles(&mut s);
        s.mechanics.triggers = vec![
            listen(AttackStart, vec![reward(10.)]),
            listen(AttackSegmentEnd, vec![reward(20.)]),
            listen(
                Hit,
                vec![
                    reward(1.),
                    flagged(EventFlag::AdditionalDamage, vec![reward(2.)]),
                ],
            ),
            listen(
                DamageResolved,
                vec![flagged(
                    EventFlag::AdditionalDamage,
                    vec![
                        record("parent", AttackId),
                        record("amount", Damage),
                        reward(5.),
                    ],
                )],
            ),
            listen(
                AfterAttack,
                vec![
                    record("attack", AttackId),
                    record("targets", TargetCount),
                    record("hits", HitIndex),
                    record("segments", SegmentIndex),
                ],
            ),
        ];
        for id in [UnitId(1), UnitId(2)] {
            s.mechanics.triggers.push(Trigger {
                owner: id.into(),
                subject: None,
                ..listen(AfterBeingAttacked, vec![reward(1.)])
            });
        }
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, UnitId(0));
        // Start + segment + direct hit + two resolutions, plus two optional flagged hits.
        close(hero.energy, if counts_as_hit { 47. } else { 41. });
        let v = &hero.dynamic_values;
        close(v[&"parent".into()], v[&"attack".into()]);
        close(v[&"amount".into()], 3.);
        for key in ["attack", "targets", "hits", "segments"] {
            close(v[&key.into()], 1.);
        }
        close(state(&r, UnitId(1)).hp, 885.);
        close(state(&r, UnitId(1)).energy, 1.);
        close(state(&r, UnitId(2)).hp, 997.);
        close(state(&r, UnitId(2)).energy, 0.);
    }
}

#[test]
fn after_attack_additional_damage_keeps_parent_id_and_uses_listener_as_source() {
    use BattleEvent::*;
    let mut s = scene(vec![damage(12., Target::AbilityTarget)]);
    s.allies.push(unit(UnitId(1), 2.));
    crate::common::number_enemies(&mut s);
    install_profiles(&mut s);
    s.mechanics.triggers = vec![
        Trigger {
            owner: UnitId(1).into(),
            ..listen(AfterAttack, vec![additional(3., false)])
        },
        Trigger {
            subject: Some(UnitId(1).into()),
            ..listen(
                DamageResolved,
                vec![flagged(
                    EventFlag::AdditionalDamage,
                    vec![
                        record("parent", EventValue::AttackId),
                        record("amount", EventValue::Damage),
                    ],
                )],
            )
        },
        listen(AfterAttack, vec![record("attack", EventValue::AttackId)]),
    ];
    for event in [AttackStart, AttackSegmentEnd, Hit, AfterAttack] {
        s.mechanics.triggers.push(Trigger {
            subject: None,
            ..listen(event, vec![reward(1.)])
        });
    }
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    close(hero.energy, 4.);
    close(
        hero.dynamic_values[&"parent".into()],
        hero.dynamic_values[&"attack".into()],
    );
    close(hero.dynamic_values[&"amount".into()], 3.);
    close(state(&r, UnitId(2)).hp, 985.);
}

/// 监听器里的独立真伤没有攻击编号。由它触发的附伤也不能写入仍在栈上的父攻击。
#[test]
fn an_unattached_hit_keeps_its_additional_damage_and_follow_up_local() {
    use BattleEvent::*;
    let mut s = scene(vec![damage(30., Target::AllEnemies)]);
    install_profiles(&mut s);
    let mut extra = additional(5., true);
    if let Effect::AdditionalDamage { attack_type, .. } = &mut extra {
        *attack_type = AttackType::Insert;
    }
    s.mechanics.triggers = vec![
        Trigger {
            uses: 1,
            ..listen(
                Hit,
                vec![Effect::TrueDamage {
                    target: Target::EventTarget,
                    amount: Expression::Constant { value: 7. },
                }],
            )
        },
        listen(
            DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::HitAttackType {
                    attack_type: AttackType::TrueDamage,
                },
                then_effects: vec![extra],
                else_effects: vec![flagged(
                    EventFlag::AdditionalDamage,
                    vec![record("extra", EventValue::TargetAttackDamage)],
                )],
            }],
        ),
        listen(
            AttackCompleted,
            vec![
                record("outer", EventValue::AttackDamage),
                Effect::Conditional {
                    condition: Condition::AttackIncludesFollowUp,
                    then_effects: vec![reward(1.)],
                    else_effects: vec![],
                },
            ],
        ),
    ];
    let r = simulate(&s, 9).unwrap();
    close(state(&r, UnitId(1)).hp, 958.);
    let actor = state(&r, UnitId(0));
    close(actor.dynamic_values[&"extra".into()], 5.);
    close(actor.dynamic_values[&"outer".into()], 30.);
    close(actor.energy, 0.);
}

#[test]
fn standalone_additional_damage_can_kill_without_an_attack() {
    use BattleEvent::*;
    let mut s = scene(vec![additional(1000., false)]);
    install_profiles(&mut s);
    s.mechanics.triggers.push(listen(
        DamageResolved,
        vec![flagged(
            EventFlag::AdditionalDamage,
            vec![flagged(EventFlag::Lethal, vec![reward(1.)])],
        )],
    ));
    for event in [AttackStart, AttackSegmentEnd, Hit, AfterAttack] {
        s.mechanics.triggers.push(listen(event, vec![reward(10.)]));
    }
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.outcome, Outcome::Victory);
    close(state(&r, UnitId(0)).energy, 1.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn additional_damage_defaults_to_no_hit_notification() {
    let mut value = serde_json::to_value(additional(3., true)).unwrap();
    assert_eq!(value["type"], "additional_damage");
    value.as_object_mut().unwrap().remove("counts_as_hit");
    assert!(matches!(
        serde_json::from_value::<Effect>(value).unwrap(),
        Effect::AdditionalDamage {
            from_context: false,
            counts_as_hit: false,
            ..
        }
    ));
}

fn ally_listener(effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: UnitId(1).into(),
        ..listen(BattleEvent::AfterAttack, effects)
    }
}

fn visit_for_energy(amount: f64) -> Effect {
    Effect::ForEachAttackTarget {
        effects: vec![Effect::Energy {
            amount,
            target: Target::ContextTarget,
        }],
    }
}

#[test]
fn ally_after_attack_visits_each_living_recipient_once() {
    use EventValue::*;
    let mut s = scene(vec![
        damage(12., Target::AllEnemies),
        damage(8., Target::AllEnemies),
    ]);
    s.allies.push(unit(UnitId(1), 2.));
    crate::common::number_enemies(&mut s);
    s.waves[0][0].initial_energy = 20.;
    s.waves[0].extend([unit(UnitId(3), 1.), unit(UnitId(4), 1.)]);
    s.waves[0][1].initial_hp = 10.;
    install_profiles(&mut s);
    s.mechanics.triggers = vec![
        ally_listener(vec![
            record("targets", TargetCount),
            record("hits", HitIndex),
            Effect::ForEachAttackTarget {
                effects: vec![additional_to(3., false, Target::ContextTarget)],
            },
            visit_for_energy(7.),
            Effect::Energy {
                amount: 5.,
                target: Target::EventSource,
            },
        ]),
        Trigger {
            subject: Some(UnitId(1).into()),
            ..listen(
                BattleEvent::DamageResolved,
                vec![flagged(
                    EventFlag::AdditionalDamage,
                    vec![record("parent", AttackId), reward(1.)],
                )],
            )
        },
        Trigger {
            subject: None,
            ..listen(BattleEvent::AfterAttack, vec![reward(10.)])
        },
    ];
    let r = simulate(&s, 42).unwrap();
    let values = &state(&r, UnitId(1)).dynamic_values;
    close(values[&"targets".into()], 3.);
    close(values[&"hits".into()], 5.);
    // 一次攻击结束、两笔队友附伤、事件来源获得 5 点能量。
    close(state(&r, UnitId(0)).energy, 17.);
    close(state(&r, UnitId(0)).dynamic_values[&"parent".into()], 1.);
    close(state(&r, UnitId(2)).energy, 27.);
    close(state(&r, UnitId(4)).energy, 7.);
    close(state(&r, UnitId(2)).hp, 977.);
    close(state(&r, UnitId(4)).hp, 977.);
    close(state(&r, UnitId(3)).hp, 0.);
}

#[test]
fn ally_after_attack_rechecks_survivors_before_each_random_draw() {
    let mut s = scene(vec![damage(10., Target::AbilityTarget)]);
    s.allies.push(unit(UnitId(1), 2.));
    crate::common::number_enemies(&mut s);
    s.waves[0][0].initial_hp = 15.;
    s.waves[0].push(unit(UnitId(3), 1.));
    install_profiles(&mut s);
    s.mechanics.triggers.push(ally_listener(vec![
        Effect::Repeat {
            count: Expression::Constant { value: 2. },
            effects: vec![Effect::RetargetAttackRandom {
                effects: vec![additional_to(5., false, Target::ContextTarget)],
                empty_effects: vec![reward(11.)],
            }],
        },
        record("targets", EventValue::TargetCount),
    ]));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 0.);
    close(state(&r, UnitId(3)).hp, 1000.);
    close(state(&r, UnitId(1)).energy, 11.);
    close(state(&r, UnitId(1)).dynamic_values[&"targets".into()], 1.);
}

#[test]
fn ally_after_attack_restores_original_recipients_after_nested_attack() {
    let mut s = scene(vec![damage(10., Target::AbilityTarget)]);
    s.allies.push(unit(UnitId(1), 2.));
    crate::common::number_enemies(&mut s);
    s.waves[0].push(unit(UnitId(3), 1.));
    s.mechanics.triggers = vec![
        ally_listener(vec![
            Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies)],
            },
            visit_for_energy(7.),
            record("outer", EventValue::AttackId),
        ]),
        Trigger {
            subject: Some(UnitId(1).into()),
            ..listen(
                BattleEvent::AfterAttack,
                vec![visit_for_energy(2.), record("inner", EventValue::AttackId)],
            )
        },
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).energy, 9.);
    close(state(&r, UnitId(3)).energy, 2.);
    close(state(&r, UnitId(1)).dynamic_values[&"outer".into()], 1.);
    close(state(&r, UnitId(0)).dynamic_values[&"inner".into()], 2.);
}

#[test]
fn ally_after_attack_does_not_expose_recipients_to_other_events_or_opponents() {
    use BattleEvent::*;
    for effect in [
        visit_for_energy(7.),
        Effect::RetargetAttackRandom {
            effects: vec![reward(1.)],
            empty_effects: vec![],
        },
    ] {
        for (owner, event) in [
            (UnitId(1), Hit),
            (UnitId(1), AttackSegmentEnd),
            (UnitId(1), EnergyGained),
            (UnitId(1), ActionEnd),
            (UnitId(2), AfterAttack),
        ] {
            let mut s = scene(vec![damage(1., Target::AbilityTarget)]);
            s.allies.push(unit(UnitId(1), 2.));
            crate::common::number_enemies(&mut s);
            s.mechanics.triggers = vec![
                listen(AfterAttack, vec![reward(1.)]),
                Trigger {
                    owner: owner.into(),
                    ..listen(event, vec![effect.clone()])
                },
            ];
            assert_eq!(
                simulate(&s, 42).unwrap_err(),
                "attack target list does not belong to callback owner",
                "{owner} {event:?}"
            );
        }
    }
}

#[test]
fn manual_attack_totals_include_following_additional_damage_inside_a_loop() {
    for nested in [false, true] {
        let bonus = additional_to(20., false, Target::AllEnemies);
        let mut s = scene(vec![
            damage(100., Target::AllEnemies),
            Effect::AttackFinish,
            if nested {
                Effect::Repeat {
                    count: Expression::Constant { value: 1. },
                    effects: vec![bonus],
                }
            } else {
                bonus
            },
        ]);
        install_profiles(&mut s);
        s.mechanics.triggers.push(listen(
            BattleEvent::AttackCompleted,
            vec![record("total", EventValue::AttackDamage)],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 880.);
        close(state(&r, UnitId(0)).dynamic_values[&"total".into()], 120.);
    }
}

fn ice_profiles(s: &mut Scenario) {
    s.mechanics
        .battle_profiles
        .insert(UnitId(0), BattleProfile::new(1, None, Element::Ice));
    for id in [UnitId(0), UnitId(1)] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Ice, 0.)].into(),
                resistance: [(Element::Ice, 0.)].into(),
            },
        );
    }
}

fn hide_weakness(target: Target, element: Element) -> Effect {
    Effect::SetHiddenWeakness {
        target,
        element: Some(element),
    }
}

fn visible_weakness(result: &BattleResult, id: UnitId, element: Element) -> bool {
    state(result, id)
        .weaknesses
        .as_ref()
        .unwrap()
        .all
        .contains(&element)
}

#[test]
fn matching_element_reveals_hidden_weakness_across_damage_formulas_and_dots() {
    let target = Target::AllEnemies;
    let element = Element::Fire;
    let formula = |final_formula| Effect::FormulaDamage {
        nonlethal: false,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 10. },
        element: DamageElement::Fixed { element },
        attack_type: AttackType::Direct,
        final_formula,
        can_crit: false,
        target,
    };
    for hit in [
        Effect::InstantDot {
            element,
            ratio: 1.,
            target,
        },
        Effect::Detonate {
            ratio: 1.,
            element: Some(element),
            target,
        },
        formula(FinalFormulaType::Default),
        formula(FinalFormulaType::ByBaseDamage),
        formula(FinalFormulaType::ByPureDamage),
        Effect::AdditionalBreakDamage {
            element,
            ratio: Expression::Constant { value: 1. },
            break_damage: BreakDamage {
                level_multiplier: 5.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target,
        },
    ] {
        let mut s = scene(vec![]);
        install_profiles(&mut s);
        s.mechanics
            .natural_weaknesses
            .insert(UnitId(1), vec![Element::Ice]);
        s.mechanics.max_toughness.insert(UnitId(1), 20.);
        if matches!(hit, Effect::Detonate { .. }) {
            use battle_core::modifiers::{
                Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
            };
            s.mechanics.modifier_definitions.insert(
                "burn".into(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: Some(Lifetime {
                        event: BattleEvent::NormalTurnStartEnd,
                        unit: TickUnit::Owner,
                        ticks: 2,
                    }),
                    properties: vec![PropertyChange {
                        property: Property::Dot(element),
                        value: Expression::Constant { value: 1. },
                    }],
                },
            );
            s.mechanics.register_trigger(Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::AddModifier {
                    id: "burn".into(),
                    stacks: Expression::Constant { value: 1. },
                    target,
                }],
            ));
        }
        for (hidden, cancel) in [(element, false), (Element::Wind, false), (element, true)] {
            let mut s = s.clone();
            if cancel {
                s.waves[0][0].revival = Some(Revival {
                    charges: 1,
                    hp_fraction: 0.5,
                    av_penalty: 0.,
                });
                s.mechanics.register_trigger(Trigger {
                    uses: 1,
                    ..listen(BattleEvent::BeforeDamage, vec![empty_target_hp()])
                });
            }
            s.allies[0].actions[0].effects = vec![hide_weakness(target, hidden), hit.clone()];
            let r = simulate(&s, 1).unwrap();
            let enemy = state(&r, UnitId(1));
            close(enemy.hp, if cancel { 500. } else { 990. });
            let weaknesses = enemy.weaknesses.as_ref().unwrap();
            assert_eq!(
                weaknesses.all.contains(&hidden),
                !cancel && hidden == element,
                "{hit:?}"
            );
            assert!(weaknesses.natural.contains(&Element::Ice));
        }
    }
}

#[test]
fn removed_dot_reveals_hidden_weakness_only_if_a_nested_hit_lands() {
    use battle_core::modifiers::Property;

    let target = Target::AllEnemies;
    let element = Element::Fire;
    let mut s = scene(vec![]);
    install_profiles(&mut s);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![Element::Ice]);
    let dot = timed_status(
        &mut s,
        "fire",
        StatusKind::Debuff,
        2,
        &[Property::BaseDamageDot(element)],
        None,
        target,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/fire")
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .event = BattleEvent::NormalTurnStartEnd;
    s.allies[0].actions[0].effects = vec![
        dot,
        hide_weakness(target, element),
        Effect::Detonate {
            target,
            element: None,
            ratio: 1.,
        },
    ];
    for nested in [false, true] {
        let mut scene = s.clone();
        let mut effects = vec![Effect::RemoveDots { target }];
        if nested {
            effects.push(Effect::InstantDot {
                element,
                ratio: 1.,
                target,
            });
        }
        scene.mechanics.register_trigger(Trigger {
            uses: 1,
            ..listen(BattleEvent::BeforeDamage, effects)
        });
        let r = simulate(&scene, 1).unwrap();
        let enemy = state(&r, UnitId(1));
        assert!(enemy.modifiers.is_empty());
        close(enemy.hp, if nested { 990. } else { 1000. });
        assert_eq!(visible_weakness(&r, UnitId(1), element), nested);
    }
}

#[test]
fn revealing_hit_uses_the_weakness_and_publishes_it_before_damage_resolved() {
    use battle_core::modifiers::Property;

    let hide = hide_weakness(Target::AllEnemies, Element::Ice);
    let mut s = scene(vec![]);
    ice_profiles(&mut s);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![Element::Fire]);
    let bonus = timed_status(
        &mut s,
        "weak",
        StatusKind::Buff,
        2,
        &[Property::DamageBonusAgainstWeakness(Element::Ice)],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.allies[0].actions[0].effects = vec![bonus, hide.clone(), ice_follow_up()];
    for (event, amount) in [
        (BattleEvent::BeforeDamage, 1.),
        (BattleEvent::DamageResolved, 2.),
    ] {
        s.mechanics.register_trigger(listen(
            event,
            vec![Effect::Conditional {
                condition: Condition::MatchesSourceWeakness {
                    target: Target::EventTarget,
                },
                then_effects: vec![reward(amount)],
                else_effects: vec![],
            }],
        ));
    }
    // 结算回调重新隐藏同属性，外层命中结束时应保留这次写入。
    s.mechanics
        .register_trigger(listen(BattleEvent::DamageResolved, vec![hide]));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 2.);
    close(state(&r, UnitId(1)).hp, 920.);
    assert!(!visible_weakness(&r, UnitId(1), Element::Ice));
}

#[test]
fn cone_before_damage_runs_once_for_each_direct_formula() {
    for final_formula in [
        FinalFormulaType::Default,
        FinalFormulaType::ByPureDamage,
        FinalFormulaType::ByBaseDamage,
    ] {
        let mut s = scene(vec![Effect::FormulaDamage {
            nonlethal: false,
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 0. },
            flat: Expression::Constant { value: 10. },
            element: DamageElement::Fixed {
                element: Element::Ice,
            },
            attack_type: AttackType::Pursued,
            final_formula,
            can_crit: false,
            target: Target::AllEnemies,
        }]);
        ice_profiles(&mut s);
        s.mechanics.triggers.push(listen(
            BattleEvent::BeforeDamage,
            vec![
                record("pending", EventValue::HitIndex),
                Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                },
            ],
        ));
        let r = simulate(&s, 1).unwrap();
        let hero = state(&r, UnitId(0));
        close(hero.energy, 1.);
        close(hero.dynamic_values[&"pending".into()], 1.);
    }
}

#[test]
fn cone_cancelled_hit_does_not_count_after_revival() {
    let mut s = scene(vec![damage(100., Target::AllEnemies)]);
    s.waves[0].push(unit(UnitId(2), 1.));
    for enemy in &mut s.waves[0] {
        enemy.revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 0.,
        });
    }
    s.mechanics.triggers.push(Trigger {
        uses: 1,
        ..listen(
            BattleEvent::BeforeDamage,
            vec![Effect::TrueDamage {
                amount: Expression::Constant { value: 1500. },
                target: Target::EventTarget,
            }],
        )
    });
    s.mechanics.triggers.push(listen(
        BattleEvent::AttackCompleted,
        vec![
            record("hits", EventValue::HitIndex),
            record("targets", EventValue::TargetCount),
        ],
    ));
    let r = simulate(&s, 1).unwrap();
    let values = &state(&r, UnitId(0)).dynamic_values;
    close(values[&"hits".into()], 1.);
    close(values[&"targets".into()], 1.);
}

fn shared_hp_scene(hit: Effect) -> Scenario {
    let owner = UnitId(1);
    let part = UnitId(2);
    let mut s = scene(vec![hit]);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.waves[0].push(unit(part, 1.));
    install_profiles(&mut s);
    s.mechanics.enemy_reserves.insert(part, owner);
    s.mechanics.shared_hp_reserves.insert(part);
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::BattleStart,
        vec![Effect::SummonEnemyAt {
            reserve: 0,
            position: EnemyPlacement::BeforeCaster,
            inherit_hp: false,
            delay_ratio: 1.,
        }],
    ));
    s
}

fn empty_target_hp() -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 1. },
        minimum_hp: 0.,
        target: Target::EventTarget,
    }
}

fn strike_part(effects: Vec<Effect>) -> Scenario {
    shared_hp_scene(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot: 0,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    })
}

fn revive_on_part_hit(mut s: Scenario, event: BattleEvent, resolved: f64) -> BattleResult {
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: None,
        ..listen(
            event,
            vec![
                Effect::Energy {
                    target: Target::EventTarget,
                    amount: 1.,
                },
                empty_target_hp(),
            ],
        )
    });
    s.mechanics
        .register_trigger(listen(BattleEvent::DamageResolved, vec![reward(1.)]));
    let r = simulate(&s, 0).unwrap();
    let owner = state(&r, UnitId(1));
    let part = state(&r, UnitId(2));
    close(part.energy, 1.);
    assert_eq!(owner.revivals_left, 0);
    close(owner.hp, 500.);
    close(part.hp, 500.);
    close(state(&r, UnitId(0)).energy, resolved);
    r
}

#[test]
fn before_damage_cancels_part_hit_when_shared_hp_owner_revives() {
    let target = Target::ContextTarget;
    let dot = Effect::InstantDot {
        element: Element::Fire,
        ratio: 1.,
        target,
    };
    for (event, hit) in [
        (BattleEvent::BeforeDamage, damage(100., target)),
        (BattleEvent::BeforeDamage, dot.clone()),
        (BattleEvent::BeforeDotHit, dot),
    ] {
        revive_on_part_hit(strike_part(vec![hit]), event, 0.);
    }
}

#[test]
fn reviving_only_the_part_cancels_its_hit_without_spending_the_owners_charge() {
    let mut s = strike_part(vec![damage(100., Target::ContextTarget)]);
    s.waves[0][1].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        owner: UnitId(2).into(),
        uses: 1,
        ..listen(BattleEvent::BeforeDamage, vec![Effect::ForceDefeatSelf])
    });
    let r = simulate(&s, 0).unwrap();
    assert_eq!(state(&r, UnitId(2)).revivals_left, 0);
    assert_eq!(state(&r, UnitId(1)).revivals_left, 1);
    close(state(&r, UnitId(1)).hp, 1000.);
}

#[test]
fn owner_revival_cancels_pending_super_break_or_burn_on_the_part() {
    let target = Target::ContextTarget;
    let part = UnitId(2);
    let mut s = strike_part(vec![
        hide_weakness(target, Element::Fire),
        Effect::ElementalToughness {
            amount: 10.,
            element: Element::Fire,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: Some(1.),
            break_damage: BreakDamage {
                level_multiplier: 100.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target,
        },
        Effect::Detonate {
            ratio: 1.,
            element: Some(Element::Fire),
            target,
        },
    ]);
    s.waves[0][1].stats.toughness_broken = false;
    s.mechanics.toughness.insert(part, 10.);
    s.mechanics.max_toughness.insert(part, 10.);
    s.mechanics
        .natural_weaknesses
        .insert(part, vec![Element::Ice]);
    let early = timed_status(
        &mut s,
        "early",
        StatusKind::Buff,
        2,
        &[battle_core::modifiers::Property::SuperBreakBeforeBreak],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![early],
    ));

    // 仅在击破成功并开始引爆时重新隐藏，分别检查首次削韧和后续灼烧。
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BeforeBurnDamage,
        vec![hide_weakness(Target::EventTarget, Element::Fire)],
    ));

    // 无中断时，击破 150、提前转化 100、引爆灼烧 100。引爆前复活保留前两笔结算。
    let control = simulate(&s, 0).unwrap();
    close(state(&control, part).hp, 650.);
    assert!(visible_weakness(&control, part, Element::Fire));
    let cancelled = revive_on_part_hit(s.clone(), BattleEvent::BeforeDamage, 0.);
    close(state(&cancelled, part).toughness, 10.);
    assert!(!visible_weakness(&cancelled, part, Element::Fire));
    for event in [BattleEvent::BeforeBurnDamage, BattleEvent::BeforeDotHit] {
        let burned = revive_on_part_hit(s.clone(), event, 2.);
        close(state(&burned, part).toughness, 0.);
        assert!(!visible_weakness(&burned, part, Element::Fire));
    }
}

#[test]
fn later_before_damage_cancels_staged_part_dot_and_its_share_on_owner_revival() {
    let owner = UnitId(1);
    let part = UnitId(2);
    let mut s = shared_hp_scene(Effect::InstantDot {
        element: Element::Fire,
        ratio: 1.,
        target: Target::AllEnemies,
    });
    s.mechanics
        .natural_weaknesses
        .insert(part, vec![Element::Ice]);
    s.allies[0].actions[0]
        .effects
        .insert(0, hide_weakness(Target::AllEnemies, Element::Fire));
    war_buff(&mut s, "share", &[]);
    s.mechanics.damage_shares.insert("share".into(), 0.5);
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "share".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllAllies,
        }],
    ));
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..listen(
            BattleEvent::BeforeDamage,
            vec![Effect::Energy {
                amount: 1.,
                target: Target::EventTarget,
            }],
        )
    });
    s.mechanics.register_trigger(listen(
        BattleEvent::DamageResolved,
        vec![flagged(EventFlag::SharedDamage, vec![reward(1.)])],
    ));
    // 部位先命中，部位与主体各分到 5 点，随后主体还会直接受到 10 点。
    let control = simulate(&s, 0).unwrap();
    close(state(&control, owner).hp, 980.);
    close(state(&control, UnitId(0)).energy, 1.);
    assert!(visible_weakness(&control, part, Element::Fire));
    s.mechanics.register_trigger(Trigger {
        owner: owner.into(),
        ..listen(
            BattleEvent::BeforeDamage,
            vec![flagged(EventFlag::TargetIsSelf, vec![empty_target_hp()])],
        )
    });
    let r = simulate(&s, 0).unwrap();
    close(state(&r, part).energy, 1.);
    close(state(&r, UnitId(0)).energy, 0.);
    assert_eq!(state(&r, owner).revivals_left, 0);
    close(state(&r, owner).hp, 500.);
    close(state(&r, part).hp, 500.);
    assert!(!visible_weakness(&r, part, Element::Fire));
}

#[test]
fn cone_derived_damage_reads_the_same_running_total_without_other_listeners() {
    for extra in [false, true] {
        let mut s = scene(vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            hits: 2,
            can_crit: false,
            target: Target::AllEnemies,
        }]);
        ice_profiles(&mut s);
        s.mechanics.triggers.push(listen(
            BattleEvent::DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::Not {
                    condition: Box::new(Condition::EventFlag {
                        flag: EventFlag::AdditionalDamage,
                    }),
                },
                then_effects: vec![Effect::DerivedDamage {
                    source: Target::SelfUnit,
                    amount: Expression::Multiply {
                        left: Box::new(Expression::Event {
                            field: EventValue::TargetAttackDamage,
                        }),
                        right: Box::new(Expression::Constant { value: 0.1 }),
                    },
                    final_formula: FinalFormulaType::ByBaseDamage,
                    target: Target::EventTarget,
                }],
                else_effects: vec![],
            }],
        ));
        if extra {
            s.mechanics.triggers.push(listen(
                BattleEvent::UnitAttacked,
                vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            ));
        }
        let r = simulate(&s, 1).unwrap();
        // 首段 100 产生 10 点附伤，第二段累计 210 产生 21 点附伤。
        close(state(&r, UnitId(1)).hp, 769.);
    }
}

fn ice_follow_up() -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 40. },
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Insert,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

#[test]
fn nested_hit_uses_its_own_element_and_category_then_restores_the_outer_attack() {
    for explicit in [false, true] {
        let mut s = scene(vec![ice_follow_up()]);
        ice_profiles(&mut s);
        s.mechanics
            .element_profiles
            .get_mut(&UnitId(0))
            .unwrap()
            .damage_bonus
            .insert(Element::Ice, 0.5);
        let plain = damage(10., Target::EventTarget);
        let child = if explicit {
            Effect::AttackInstance {
                effects: vec![plain],
            }
        } else {
            plain
        };
        s.mechanics.triggers = vec![
            Trigger {
                uses: 1,
                ..listen(BattleEvent::BeforeDamage, vec![child])
            },
            listen(
                BattleEvent::DamageResolved,
                vec![Effect::Conditional {
                    condition: Condition::HitAttackType {
                        attack_type: AttackType::Insert,
                    },
                    then_effects: vec![record("outer", EventValue::Damage)],
                    else_effects: vec![record("inner", EventValue::Damage)],
                }],
            ),
        ];
        let r = simulate(&s, 42).unwrap();
        // 冰属性追击享受 50% 加成，监听器发起的普通攻击按自身基础量结算。
        close(state(&r, UnitId(1)).hp, 930.);
        let values = &state(&r, UnitId(0)).dynamic_values;
        close(values[&"inner".into()], 10.);
        close(values[&"outer".into()], 60.);
    }
}

#[test]
fn instant_dot_inside_implicit_follow_up_keeps_its_own_hit_type() {
    let mut s = scene(vec![Effect::Request {
        kind: RequestKind::FollowUp,
        action: Some("chase".into()),
        target: Target::SelfUnit,
    }]);
    s.max_actions = 2;
    install_profiles(&mut s);
    let dot = Effect::InstantDot {
        element: Element::Fire,
        ratio: 1.,
        target: Target::AllEnemies,
    };
    s.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("chase", vec![damage(5., Target::AllEnemies), dot.clone()])
    });
    for (event, amount) in [
        (BattleEvent::BeforeDamage, 1.),
        (BattleEvent::BeforeDotHit, 2.),
        (BattleEvent::DamageResolved, 4.),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            event,
            vec![Effect::Conditional {
                condition: Condition::IncomingFollowUp,
                then_effects: vec![reward(amount)],
                else_effects: vec![Effect::Conditional {
                    condition: Condition::HitAttackType {
                        attack_type: AttackType::Dot,
                    },
                    then_effects: vec![Effect::Energy {
                        target: Target::EventTarget,
                        amount,
                    }],
                    else_effects: vec![],
                }],
            }],
        ));
    }
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 985.);
    close(state(&r, UnitId(0)).energy, 5.);
    close(state(&r, UnitId(1)).energy, 7.);

    // 普通动作中显式指定的别名也应在三个事件中生效，作用域结束后恢复原类别。
    s.allies[0].actions[0].effects = vec![
        Effect::WithAttackTypeAlias {
            original: AttackType::Dot,
            regarded_as: AttackType::Insert,
            effects: vec![dot.clone()],
        },
        dot,
    ];
    s.max_actions = 1;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 980.);
    close(state(&r, UnitId(0)).energy, 7.);
    close(state(&r, UnitId(1)).energy, 7.);
}

#[test]
fn incoming_follow_up_uses_the_report_for_resolved_damage() {
    let plain = damage(7., Target::AllEnemies);
    let aliased = Effect::WithAttackTypeAlias {
        original: AttackType::Direct,
        regarded_as: AttackType::Insert,
        effects: vec![plain.clone()],
    };
    for first in [ice_follow_up(), aliased] {
        let mut s = scene(vec![first, plain.clone()]);
        ice_profiles(&mut s);
        for (event, amount) in [
            (BattleEvent::BeforeDamage, 1.),
            (BattleEvent::DamageResolved, 10.),
        ] {
            s.mechanics.triggers.push(listen(
                event,
                vec![Effect::Conditional {
                    condition: Condition::IncomingFollowUp,
                    then_effects: vec![Effect::Energy {
                        amount,
                        target: Target::SelfUnit,
                    }],
                    else_effects: vec![],
                }],
            ));
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).energy, 11.);
    }
}
