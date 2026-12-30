//! 在嵌套命中、冲掉旧生命和整次受击的边界检查收尾任务。
use super::*;

fn later(root: bool, effects: Vec<Effect>) -> Effect {
    Effect::AtHitEnd { root, effects }
}

fn tagged(tag: u32, amount: f64) -> Effect {
    Effect::WithDamageTag {
        tag,
        effects: vec![damage(amount, Target::AllEnemies)],
    }
}

fn on_tag(tag: u32, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::DamageTag { tag },
        then_effects,
        else_effects: vec![],
    }
}

#[test]
fn inner_hit_drains_locally_then_the_root_runs_in_registration_order() {
    let mut s = scene(vec![tagged(1, 30.)]);
    s.mechanics.triggers = vec![
        listen(
            BattleEvent::Hit,
            vec![
                on_tag(
                    1,
                    vec![
                        later(
                            true,
                            vec![
                                read("outer", "progress"),
                                record("first", EventValue::Damage),
                            ],
                        ),
                        tagged(2, 7.),
                        read("immediate", "progress"),
                    ],
                ),
                on_tag(
                    2,
                    vec![
                        later(
                            true,
                            vec![read("second", "first"), record("inner", EventValue::Damage)],
                        ),
                        later(false, vec![record("progress", EventValue::Damage)]),
                    ],
                ),
            ],
        ),
        listen(
            BattleEvent::DamageResolved,
            vec![on_tag(1, vec![record("progress", EventValue::Damage)])],
        ),
    ];
    let result = simulate(&s, 5).unwrap();
    let values = &state(&result, UnitId(0)).dynamic_values;
    for (key, amount) in [
        ("immediate", 7.),
        ("outer", 30.),
        ("second", 30.),
        ("inner", 7.),
    ] {
        close(values[&key.into()], amount);
    }
}

#[test]
fn delayed_damage_targets_the_original_unit_and_keeps_its_damage_reading() {
    let mut s = scene(vec![tagged(1, 16.)]);
    s.waves[0].push(unit(UnitId(2), 1.));
    s.mechanics.triggers = vec![listen(
        BattleEvent::DamageResolved,
        vec![on_tag(
            1,
            vec![later(
                true,
                vec![Effect::TrueDamage {
                    target: Target::EventTarget,
                    amount: Expression::Event {
                        field: EventValue::Damage,
                    },
                }],
            )],
        )],
    )];
    let result = simulate(&s, 2).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        close(state(&result, id).hp, 968.);
    }
}

/// 死亡前排入的任务随旧生命失效。复活响应可用新生命，并保留致死伤害读数。
#[test]
fn revival_owns_the_new_life_but_reads_the_lethal_hit() {
    let mut s = scene(vec![damage(1000., Target::AllEnemies)]);
    let target = UnitId(1);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.triggers = vec![
        listen(BattleEvent::Hit, vec![later(false, vec![reward(10.)])]),
        Trigger {
            owner: target.into(),
            subject: Some(target.into()),
            ..listen(
                BattleEvent::Revive,
                vec![later(
                    false,
                    vec![record("lethal", EventValue::Damage), reward(3.)],
                )],
            )
        },
    ];
    let result = simulate(&s, 6).unwrap();
    close(state(&result, UnitId(0)).energy, 0.);
    let unit = state(&result, target);
    close(unit.hp, 500.);
    close(unit.energy, 3.);
    close(unit.dynamic_values[&"lethal".into()], 1000.);
}

/// 两次抽中同一目标，监听者用每次命中的独立读数回能，第二次按最新余额限幅。
#[test]
fn repeated_hits_keep_their_ordinal_and_pay_a_third_party_against_its_live_cap() {
    use battle_core::expression::TargetContextField;
    let mut s = scene(vec![Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Random,
            repeat: true,
            count: Some(2),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![Effect::DynamicDamage {
            scale: Scale::Attack,
            ratio: Expression::TargetContext {
                field: TargetContextField::TargetIndex,
            },
            flat: Expression::Constant { value: 0. },
            hits: 1,
            can_crit: false,
            target: Target::ContextTarget,
        }],
    }]);
    let mut listener = unit(UnitId(1), 1.);
    listener.initial_energy = 85.;
    s.allies.push(listener);
    number_enemies(&mut s);
    s.mechanics.register_trigger(Trigger {
        owner: UnitId(1).into(),
        ..listen(
            BattleEvent::Hit,
            vec![later(
                true,
                vec![Effect::DynamicEnergy {
                    target: Target::SelfUnit,
                    amount: Expression::Event {
                        field: EventValue::Damage,
                    },
                }],
            )],
        )
    });
    for (event, key) in [
        (BattleEvent::EnergyGained, "gain"),
        (BattleEvent::EnergyOverflow, "overflow"),
    ] {
        s.mechanics.register_trigger(Trigger {
            owner: UnitId(1).into(),
            subject: Some(UnitId(1).into()),
            ..listen(event, vec![record(key, EventValue::ResourceAmount)])
        });
    }
    let result = simulate(&s, 6).unwrap();
    close(state(&result, UnitId(2)).hp, 970.);
    close(state(&result, UnitId(0)).energy, 0.);
    let recipient = state(&result, UnitId(1));
    close(recipient.energy, 100.);
    close(recipient.dynamic_values[&"gain".into()], 5.);
    close(recipient.dynamic_values[&"overflow".into()], 15.);
}

#[test]
fn revived_pool_discards_the_old_parts_deferred_job() {
    let mut s = strike_part(vec![damage(1100., Target::ContextTarget)]);
    s.mechanics.register_trigger(listen(
        BattleEvent::Hit,
        vec![later(true, vec![reward(1.)])],
    ));
    let result = simulate(&s, 1).unwrap();
    close(state(&result, UnitId(1)).hp, 500.);
    close(state(&result, UnitId(0)).energy, 0.);
}

#[test]
fn end_of_attack_reactions_can_run_but_unrelated_actions_report_missing_hit() {
    let mut s = scene(vec![damage(8., Target::AllEnemies)]);
    for event in [BattleEvent::AfterBeingAttacked, BattleEvent::UnitAttacked] {
        s.mechanics.register_trigger(Trigger {
            owner: UnitId(1).into(),
            subject: Some(UnitId(1).into()),
            ..listen(event, vec![later(true, vec![reward(2.)])])
        });
    }
    let result = simulate(&s, 0).unwrap();
    close(state(&result, UnitId(1)).energy, 4.);
    let invalid = scene(vec![later(true, vec![reward(4.)])]);
    assert!(simulate(&invalid, 0)
        .unwrap_err()
        .contains("hit end requires a damage callback"));
}

/// 登记前后、两条监听之间和两个通知之间换命，都不能把原命中的后续任务交给新生命。
#[test]
fn source_revival_cancels_a_third_partys_deferred_damage() {
    use BattleEvent::{DamageResolved, Hit};
    let revive = Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 1. },
        minimum_hp: 0.,
        target: Target::EventSource,
    };
    let repeat = later(
        true,
        vec![Effect::TrueDamage {
            target: Target::EventTarget,
            amount: Expression::Event {
                field: EventValue::Damage,
            },
        }],
    );
    let observer = |event, effects| Trigger {
        owner: UnitId(1).into(),
        uses: 1,
        ..listen(event, effects)
    };
    for (revived, triggers) in [
        (false, vec![observer(Hit, vec![repeat.clone()])]),
        (
            true,
            vec![observer(Hit, vec![repeat.clone(), revive.clone()])],
        ),
        (
            true,
            vec![observer(Hit, vec![revive.clone(), repeat.clone()])],
        ),
        (
            true,
            vec![
                observer(Hit, vec![revive.clone()]),
                observer(Hit, vec![repeat.clone()]),
            ],
        ),
        (
            true,
            vec![
                listen(Hit, vec![Effect::ForceDefeatSelf]),
                observer(DamageResolved, vec![repeat]),
            ],
        ),
    ] {
        let mut s = scene(vec![damage(10., Target::AllEnemies)]);
        s.allies.push(unit(UnitId(1), 1.));
        number_enemies(&mut s);
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.triggers = triggers;
        let result = simulate(&s, 6).unwrap();
        close(
            state(&result, UnitId(0)).hp,
            if revived { 500. } else { 1000. },
        );
        close(
            state(&result, UnitId(2)).hp,
            if revived { 990. } else { 980. },
        );
    }
}

/// 损血和生命变化共享实扣来源。前者触发复活后，后者仍可通知旁观者，派生任务失效。
#[test]
fn hp_change_reuses_the_original_source_across_loss_callbacks() {
    let observer = UnitId(1);
    let target = UnitId(2);
    for revive in [false, true] {
        let mut s = scene(vec![damage(10., Target::AllEnemies)]);
        s.allies.push(unit(observer, 1.));
        number_enemies(&mut s);
        s.allies[0].revival = revive.then_some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.triggers = vec![
            Trigger {
                owner: target.into(),
                subject: Some(target.into()),
                ..listen(
                    BattleEvent::HpLost,
                    vec![Effect::ConsumeHp {
                        cost: HpCost::Max { ratio: 1. },
                        minimum_hp: 0.,
                        target: Target::EventSource,
                    }],
                )
            },
            Trigger {
                owner: observer.into(),
                subject: Some(target.into()),
                ..listen(
                    BattleEvent::HpChanged,
                    vec![reward(1.), later(true, vec![reward(2.)])],
                )
            },
        ];
        let result = simulate(&s, 6).unwrap();
        close(state(&result, UnitId(0)).hp, if revive { 500. } else { 0. });
        close(
            state(&result, observer).energy,
            if revive { 1. } else { 3. },
        );
        close(state(&result, target).hp, 990.);
    }
}

/// 同一生命倒下后，存活的旁观者仍可结算已经命中的奖励。
#[test]
fn a_dead_source_still_belongs_to_the_original_hit() {
    let mut s = scene(vec![damage(10., Target::AllEnemies)]);
    s.allies.push(unit(UnitId(1), 1.));
    number_enemies(&mut s);
    s.mechanics.triggers = vec![
        listen(BattleEvent::Hit, vec![Effect::ForceDefeatSelf]),
        Trigger {
            owner: UnitId(1).into(),
            ..listen(
                BattleEvent::DamageResolved,
                vec![later(false, vec![reward(1.)])],
            )
        },
    ];
    let result = simulate(&s, 6).unwrap();
    close(state(&result, UnitId(0)).hp, 0.);
    close(state(&result, UnitId(1)).energy, 1.);
    close(state(&result, UnitId(2)).hp, 990.);
}

#[test]
fn each_pending_task_rechecks_its_own_participants_after_the_previous_task() {
    for root in [false, true] {
        for (loss, revived) in [
            (Target::EventSource, UnitId(0)),
            (Target::SelfUnit, UnitId(1)),
            (Target::AllyLowestHp, UnitId(2)),
            (Target::EventTarget, UnitId(3)),
        ] {
            let mut s = scene(vec![damage(10., Target::AllEnemies)]);
            s.allies.extend([unit(UnitId(1), 1.), unit(UnitId(2), 1.)]);
            number_enemies(&mut s);
            // 2 是旁观者。只有它的复活不影响命中的来源、执行者和目标。
            s.allies[2].initial_hp = 250.;
            let unit = s
                .allies
                .iter_mut()
                .chain(s.waves[0].iter_mut())
                .find(|u| u.id == revived)
                .unwrap();
            unit.revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
            s.mechanics.register_trigger(Trigger {
                owner: UnitId(1).into(),
                uses: 1,
                ..listen(
                    BattleEvent::Hit,
                    vec![
                        later(
                            root,
                            vec![Effect::ConsumeHp {
                                cost: HpCost::Max { ratio: 1. },
                                minimum_hp: 0.,
                                target: loss,
                            }],
                        ),
                        later(root, vec![record("last", EventValue::Damage)]),
                    ],
                )
            });
            let result = simulate(&s, 6).unwrap();
            close(state(&result, revived).hp, 500.);
            let values = &state(&result, UnitId(1)).dynamic_values;
            assert_eq!(
                values.get(&"last".into()).copied(),
                (revived == UnitId(2)).then_some(10.),
                "{loss:?} root={root}"
            );
        }
    }
}

/// 子攻击结束后才轮到根队列。两项任务和任务再登记的附伤都读写同一份子攻击累计。
#[test]
fn root_queue_preserves_the_child_attack_for_counted_and_chained_additions() {
    use EventValue::*;
    for explicit in [false, true] {
        let mut s = scene(vec![tagged(1, 30.)]);
        install_profiles(&mut s);
        let inner = if explicit {
            Effect::AttackInstance {
                effects: vec![tagged(2, 7.), tagged(3, 11.)],
            }
        } else {
            tagged(2, 7.)
        };
        let extra = |tag, amount| Effect::WithDamageTag {
            tag,
            effects: vec![additional(amount, true)],
        };
        s.mechanics.triggers = vec![
            listen(
                BattleEvent::Hit,
                vec![
                    on_tag(
                        1,
                        vec![inner, later(true, vec![record("parent", AttackDamage)])],
                    ),
                    on_tag(
                        2,
                        vec![
                            later(
                                true,
                                vec![
                                    record("before", AttackDamage),
                                    record("index", HitIndex),
                                    extra(4, 5.),
                                ],
                            ),
                            later(true, vec![record("after", AttackDamage)]),
                        ],
                    ),
                    on_tag(
                        4,
                        vec![
                            record("first_id", AttackId),
                            record("first_index", HitIndex),
                            later(true, vec![extra(5, 3.)]),
                        ],
                    ),
                    on_tag(
                        5,
                        vec![record("last_id", AttackId), record("sum", AttackDamage)],
                    ),
                ],
            ),
            listen(
                BattleEvent::BeforeDamage,
                vec![on_tag(4, vec![record("preview", AttackId)])],
            ),
            listen(
                BattleEvent::AfterAttack,
                vec![
                    record("outer_id", AttackId),
                    record("outer_end", AttackDamage),
                ],
            ),
        ];
        let result = simulate(&s, 8).unwrap();
        let values = &state(&result, UnitId(0)).dynamic_values;
        let inner_total = if explicit { 18. } else { 7. };
        for (key, expected) in [
            ("before", inner_total),
            ("index", 1.),
            ("first_index", 1.),
            ("after", inner_total + 5.),
            ("sum", inner_total + 8.),
            ("preview", 2.),
            ("first_id", 2.),
            ("last_id", 2.),
            ("parent", 30.),
            ("outer_id", 1.),
            ("outer_end", 30.),
        ] {
            close(values[&key.into()], expected);
        }
        close(state(&result, UnitId(1)).hp, 962. - inner_total);
    }
}

/// 嵌套真伤的事件没有攻击编号。根队列归还外层时，附伤及其追击标记都留在空作用域。
#[test]
fn an_unattached_task_cannot_credit_the_attack_draining_the_queue() {
    let mut s = scene(vec![tagged(1, 30.)]);
    install_profiles(&mut s);
    let mut extra = additional(5., true);
    if let Effect::AdditionalDamage { attack_type, .. } = &mut extra {
        *attack_type = AttackType::Insert;
    }
    s.mechanics.triggers = vec![
        listen(
            BattleEvent::Hit,
            vec![
                on_tag(
                    1,
                    vec![Effect::WithDamageTag {
                        tag: 2,
                        effects: vec![Effect::TrueDamage {
                            target: Target::EventTarget,
                            amount: Expression::Constant { value: 7. },
                        }],
                    }],
                ),
                on_tag(2, vec![later(true, vec![extra])]),
            ],
        ),
        listen(
            BattleEvent::AttackCompleted,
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
    close(actor.dynamic_values[&"outer".into()], 30.);
    close(actor.energy, 0.);
}

#[test]
fn deferred_death_and_its_root_task_share_the_lethal_child_attack() {
    use EventValue::*;
    let first = UnitId(1);
    let second = UnitId(2);
    let mut s = scene(vec![Effect::WithDamageTag {
        tag: 1,
        effects: vec![damage(30., Target::EnemyLowestHp)],
    }]);
    s.waves[0][0].initial_hp = 100.;
    s.waves[0].push(unit(second, 1.));
    install_profiles(&mut s);
    s.mechanics.triggers = vec![
        listen(
            BattleEvent::Hit,
            vec![
                on_tag(
                    1,
                    vec![Effect::DeferDeathSettlement {
                        effects: vec![Effect::AttackInstance {
                            effects: vec![tagged(2, 100.)],
                        }],
                    }],
                ),
                on_tag(
                    3,
                    vec![record("extra_id", AttackId), record("sum", AttackDamage)],
                ),
            ],
        ),
        Trigger {
            subject: Some(first.into()),
            ..listen(
                BattleEvent::BeforeIncapacitation,
                vec![
                    record("lethal_id", AttackId),
                    record("lethal_hit", HitIndex),
                    record("settled", AttackDamage),
                    later(
                        true,
                        vec![Effect::WithDamageTag {
                            tag: 3,
                            effects: vec![additional(5., true)],
                        }],
                    ),
                ],
            )
        },
        listen(
            BattleEvent::AttackCompleted,
            vec![record("parent", AttackDamage)],
        ),
    ];
    let r = simulate(&s, 6).unwrap();
    let values = &state(&r, UnitId(0)).dynamic_values;
    for (key, expected) in [
        ("lethal_id", 2.),
        ("lethal_hit", 1.),
        ("settled", 200.),
        ("extra_id", 2.),
        ("sum", 205.),
        ("parent", 30.),
    ] {
        close(values[&key.into()], expected);
    }
    close(state(&r, first).hp, 0.);
    close(state(&r, second).hp, 895.);
}

/// 延后任务开始后发生的换命也会撤销余下步骤。已写入的资源仍归旁观者。
#[test]
fn a_nested_callback_can_cancel_the_rest_of_one_hit_task() {
    for root in [false, true] {
        let mut s = scene(vec![damage(10., Target::AllEnemies)]);
        s.allies.push(unit(UnitId(1), 1.));
        number_enemies(&mut s);
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.triggers = vec![
            Trigger {
                owner: UnitId(1).into(),
                ..listen(
                    BattleEvent::Hit,
                    vec![later(
                        root,
                        vec![
                            reward(2.),
                            Effect::Repeat {
                                count: Expression::Constant { value: 2. },
                                effects: vec![reward(4.)],
                            },
                        ],
                    )],
                )
            },
            Trigger {
                uses: 1,
                subject: Some(UnitId(1).into()),
                ..listen(BattleEvent::EnergyGained, vec![Effect::ForceDefeatSelf])
            },
        ];
        let r = simulate(&s, 6).unwrap();
        close(state(&r, UnitId(0)).hp, 500.);
        close(state(&r, UnitId(1)).energy, 2.);
        close(state(&r, UnitId(2)).hp, 990.);
    }
}

/// 监听者可以读取旧命中的数值。以原来源追加真伤时，换命使这次出手失效。
#[test]
fn derived_damage_keeps_the_original_source_but_allows_its_death() {
    for revive in [false, true] {
        let mut s = scene(vec![damage(10., Target::AllEnemies)]);
        s.allies.push(unit(UnitId(1), 1.));
        number_enemies(&mut s);
        s.allies[0].revival = revive.then_some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.triggers = vec![
            listen(BattleEvent::Hit, vec![Effect::ForceDefeatSelf]),
            Trigger {
                owner: UnitId(1).into(),
                uses: 1,
                ..listen(
                    BattleEvent::DamageResolved,
                    vec![
                        Effect::EventSourceTrueDamage {
                            amount: Expression::Event {
                                field: EventValue::Damage,
                            },
                        },
                        record("seen", EventValue::Damage),
                    ],
                )
            },
        ];
        let r = simulate(&s, 6).unwrap();
        close(state(&r, UnitId(0)).hp, if revive { 500. } else { 0. });
        close(state(&r, UnitId(1)).dynamic_values[&"seen".into()], 10.);
        close(state(&r, UnitId(2)).hp, if revive { 990. } else { 980. });
    }
}
