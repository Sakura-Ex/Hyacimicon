//! 分摊份额沿用所属命中的类别和攻击编号。
use super::*;
use battle_core::modifiers::Property;

fn share(s: &mut Scenario, guard: UnitId) {
    let apply = timed_status(
        s,
        "guard",
        StatusKind::Buff,
        1,
        &[],
        None,
        Target::AllAllies,
    )
    .unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/guard".into(), 0.5);
    s.mechanics
        .register_trigger(Trigger::new(guard, BattleEvent::BattleStart, vec![apply]));
}

fn follow_up_rewards(target: Target) -> Vec<Effect> {
    let award = |condition, amount| Effect::Conditional {
        condition,
        then_effects: vec![Effect::Energy { amount, target }],
        else_effects: vec![],
    };
    vec![
        award(Condition::IncomingFollowUp, 1.),
        award(
            Condition::HitAttackType {
                attack_type: AttackType::Insert,
            },
            10.,
        ),
    ]
}

#[test]
fn each_original_hit_and_its_share_keep_their_own_follow_up_type() {
    use FinalFormulaType::*;
    let (attacker, first, guard) = (UnitId(0), UnitId(1), UnitId(2));
    for final_formula in [Default, ByBaseDamage, ByPureDamage] {
        for first_is_follow_up in [true, false] {
            let mut s = scene(vec![Effect::FormulaDamage {
                nonlethal: false,
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 10. },
                element: DamageElement::Fixed {
                    element: Element::Ice,
                },
                attack_type: AttackType::Ultimate,
                final_formula,
                can_crit: false,
                target: Target::AllEnemies,
            }]);
            s.waves[0].push(unit(guard, 1.));
            install_profiles(&mut s);
            share(&mut s, guard);
            let alias = timed_status(
                &mut s,
                "alias",
                StatusKind::Buff,
                1,
                &[Property::UltimateAsFollowUp],
                None,
                if first_is_follow_up {
                    Target::SelfUnit
                } else {
                    Target::EventSource
                },
            )
            .unwrap();
            let switch = if first_is_follow_up {
                s.mechanics.register_trigger(Trigger::new(
                    attacker,
                    BattleEvent::BattleStart,
                    vec![alias],
                ));
                Effect::RemoveModifier {
                    id: "cw/status/alias".into(),
                    target: Target::EventSource,
                    from_any_source: true,
                }
            } else {
                alias
            };
            s.mechanics.register_trigger(Trigger::new(
                guard,
                BattleEvent::BeforeBeingAttacked,
                vec![flagged(EventFlag::TargetIsSelf, vec![switch])],
            ));
            // 原命中给各自目标回能，分摊份额给施放者回能，分别检查两种追击条件。
            s.mechanics.register_trigger(listen(
                BattleEvent::DamageResolved,
                vec![Effect::Conditional {
                    condition: Condition::EventFlag {
                        flag: EventFlag::SharedDamage,
                    },
                    then_effects: follow_up_rewards(Target::SelfUnit),
                    else_effects: follow_up_rewards(Target::EventTarget),
                }],
            ));
            #[cfg(feature = "diagnostics")]
            let r = {
                let result = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
                let hits: Vec<_> = result
                    .events
                    .iter()
                    .filter(|e| e.kind == "damage")
                    .map(|e| (e.attack_type, e.regarded_attack_type))
                    .collect();
                let expected = |alias: bool| {
                    (
                        Some(AttackType::Ultimate),
                        alias.then_some(AttackType::Insert),
                    )
                };
                assert_eq!(
                    hits,
                    [
                        expected(first_is_follow_up),
                        expected(first_is_follow_up),
                        expected(!first_is_follow_up)
                    ]
                );
                result
            };
            #[cfg(not(feature = "diagnostics"))]
            let r = simulate(&s, 42).unwrap();
            let (a, b) = if first_is_follow_up {
                (11., 0.)
            } else {
                (0., 11.)
            };
            close(state(&r, first).energy, a);
            close(state(&r, guard).energy, b);
            close(state(&r, attacker).energy, a);
            close(state(&r, first).hp, 995.);
            close(state(&r, guard).hp, 985.);
        }
    }
}

fn sweep() -> Scenario {
    let (guard, ally, enemy) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(guard, 1.), unit(ally, 1.)],
        vec![vec![unit(enemy, 200.)]],
    );
    s.max_actions = 1;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(10., Target::AllEnemies)])];
    s.allies[0].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("show", vec![])
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        performers: vec![AhaPerformer {
            owner: guard,
            number: 1,
            action: "show".into(),
            promoted_action: None,
        }],
        ..Default::default()
    });
    install_profiles(&mut s);
    s.mechanics.register_trigger(Trigger::new(
        enemy,
        BattleEvent::AttackCompleted,
        vec![
            reward(1.),
            record("attack", EventValue::AttackId),
            record("total", EventValue::AttackDamage),
            record("hits", EventValue::HitIndex),
        ],
    ));
    s
}

fn elation_addition(source: Target) -> Effect {
    Effect::ElationDamageBy {
        source,
        target: Target::AllEnemies,
        element: Element::Wind,
        ratio: 1.,
        additional: true,
    }
}

#[test]
fn shared_after_attack_damage_notifies_each_ally_once() {
    let (guard, ally, enemy) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = sweep();
    share(&mut s, guard);
    s.mechanics.register_trigger(Trigger::new(
        enemy,
        BattleEvent::DamageResolved,
        vec![flagged(
            EventFlag::SharedDamage,
            vec![
                record("share", EventValue::AttackId),
                record("share_hit", EventValue::HitIndex),
            ],
        )],
    ));
    for owner in [guard, ally] {
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::AllyHpLostOncePerAttack,
            vec![flagged(EventFlag::TargetIsSelf, vec![reward(1.)])],
        ));
    }
    let elation = elation_addition(Target::EventSource);
    for effect in [additional(100., false), elation] {
        let mut trial = s.clone();
        trial.mechanics.register_trigger(Trigger::new(
            enemy,
            BattleEvent::AfterAttack,
            vec![effect],
        ));
        let r = simulate(&trial, 42).unwrap();
        close(state(&r, guard).energy, 1.);
        close(state(&r, ally).energy, 1.);
        close(state(&r, guard).hp, 835.);
        close(state(&r, ally).hp, 945.);
        let attacker = state(&r, enemy);
        close(attacker.energy, 1.);
        close(attacker.dynamic_values[&"total".into()], 220.);
        close(attacker.dynamic_values[&"hits".into()], 2.);
        close(
            attacker.dynamic_values[&"share".into()],
            attacker.dynamic_values[&"attack".into()],
        );
        close(attacker.dynamic_values[&"share_hit".into()], 2.);

        // 同一动作内另起一次攻击，两人各收到第二次通知。
        trial.waves[0][0].actions[0].effects = vec![
            Effect::AttackInstance {
                effects: vec![damage(10., Target::AllEnemies)],
            };
            2
        ];
        let twice = simulate(&trial, 42).unwrap();
        close(state(&twice, guard).energy, 2.);
        close(state(&twice, ally).energy, 2.);
        close(state(&twice, enemy).energy, 2.);
        close(state(&twice, guard).hp, 670.);
        close(state(&twice, ally).hp, 890.);
    }
}

fn sweeps_with_additions(after_attack: bool) -> [Scenario; 2] {
    let source = if after_attack {
        Target::EventSource
    } else {
        Target::SelfUnit
    };
    [additional(100., true), elation_addition(source)].map(|effect| {
        let mut s = sweep();
        s.allies[1].initial_hp = 60.;
        if after_attack {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(2),
                BattleEvent::AfterAttack,
                vec![effect],
            ));
        } else {
            s.waves[0][0].actions[0].effects.push(effect);
        }
        s
    })
}

fn share_attack_hits(s: &mut Scenario) {
    share(s, UnitId(0));
    s.mechanics
        .attack_damage_shares
        .insert("cw/status/guard".into(), AttackShareRecipient::Alive);
}

#[test]
fn attack_only_sharing_covers_additions_during_and_after_the_attack() {
    for mut s in [false, true].into_iter().flat_map(sweeps_with_additions) {
        share_attack_hits(&mut s);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::DamageResolved,
            vec![flagged(EventFlag::SharedDamage, vec![reward(1.)])],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).energy, 2.);
        close(state(&r, UnitId(0)).hp, 835.);
        close(state(&r, UnitId(1)).hp, 5.);
        assert!(state(&r, UnitId(1)).alive);
        let values = &state(&r, UnitId(2)).dynamic_values;
        close(values[&"total".into()], 220.);
        close(values[&"hits".into()], 2.);
    }
}

fn guard_once(s: &mut Scenario) {
    s.mechanics.ally_positions = [0, 1]
        .map(|slot| BattlePosition::Line {
            row: BattleRow::Front,
            slot,
        })
        .into();
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BeforeFrontCharacterDamage,
            vec![reward(1.), Effect::GuardAttackTarget],
        )
    });
}

#[test]
fn attack_guard_blocks_additions_before_sharing_and_before_hp_loss() {
    for mut s in [false, true].into_iter().flat_map(sweeps_with_additions) {
        guard_once(&mut s);
        for split in [false, true] {
            if split {
                share(&mut s, UnitId(0));
            }
            let r = simulate(&s, 42).unwrap();
            close(state(&r, UnitId(0)).energy, 1.);
            close(state(&r, UnitId(0)).hp, 890.);
            close(state(&r, UnitId(1)).hp, 60.);
            close(state(&r, UnitId(2)).dynamic_values[&"total".into()], 110.);
        }
    }
}

#[test]
fn additions_preview_the_same_attack_and_hit_as_the_resolution() {
    for mut s in [false, true].into_iter().flat_map(sweeps_with_additions) {
        for (event, id, hit) in [
            (BattleEvent::BeforeDamage, "preview", "preview_hit"),
            (BattleEvent::DamageResolved, "resolved", "resolved_hit"),
        ] {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(2),
                event,
                vec![flagged(
                    EventFlag::AdditionalDamage,
                    vec![
                        record(id, EventValue::AttackId),
                        record(hit, EventValue::HitIndex),
                    ],
                )],
            ));
        }
        let r = simulate(&s, 42).unwrap();
        let values = &state(&r, UnitId(2)).dynamic_values;
        for key in ["preview", "resolved"] {
            close(values[&key.into()], 1.);
        }
        for key in ["preview_hit", "resolved_hit"] {
            close(values[&key.into()], 2.);
        }
    }
}

#[test]
fn nested_attack_uses_its_own_guard_and_hit_list_before_restoring_the_parent() {
    let mut s = sweep();
    s.allies[1].initial_hp = 200.;
    share_attack_hits(&mut s);
    guard_once(&mut s);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            UnitId(2),
            BattleEvent::AfterAttack,
            vec![
                Effect::AttackInstance {
                    effects: vec![damage(10., Target::EnemyLowestHp), additional(100., true)],
                },
                read("child", "attack"),
                read("child_hits", "hits"),
                elation_addition(Target::EventSource),
            ],
        )
    });
    let r = simulate(&s, 42).unwrap();
    // 父攻击两笔都被抵挡。子攻击独立分摊 5 和 50，另一人还承受两次全体附伤。
    close(state(&r, UnitId(1)).hp, 145.);
    close(state(&r, UnitId(0)).hp, 735.);
    let values = &state(&r, UnitId(2)).dynamic_values;
    close(values[&"child".into()], 2.);
    close(values[&"child_hits".into()], 1.);
    close(values[&"attack".into()], 1.);
    close(values[&"hits".into()], 2.);
    close(values[&"total".into()], 110.);
}

#[test]
fn listener_hits_do_not_extend_the_parent_share_list() {
    let mut s = sweep();
    s.allies[0].initial_hp = 900.;
    s.waves[0][0].actions[0].effects = vec![damage(10., Target::EnemyLowestHp)];
    share_attack_hits(&mut s);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::AfterAttack,
        vec![damage(10., Target::AllEnemies), additional(100., true)],
    ));
    let r = simulate(&s, 42).unwrap();
    // 只有监听器另起的群攻命中过第二人，分摊 5。父攻击的附伤由第二人全额承受。
    close(state(&r, UnitId(0)).hp, 775.);
    close(state(&r, UnitId(1)).hp, 895.);
}

#[test]
fn a_replacement_stops_the_remaining_notifications_without_undoing_the_debit() {
    use BattleEvent::*;
    let victim = UnitId(1);
    let guard = UnitId(2);
    for split in [false, true] {
        for (event, expected) in [(HpLost, 0.), (Hit, 1.), (DamageResolved, 11.)] {
            let mut s = scene(vec![damage(100., Target::EnemyLowestHp)]);
            s.waves[0][0].initial_hp = 200.;
            s.waves[0][0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
            if split {
                s.waves[0].push(unit(guard, 1.));
                share(&mut s, guard);
            }
            s.mechanics.register_trigger(Trigger::new(
                victim,
                BattleEvent::BattleStart,
                vec![Effect::Shield {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 10.,
                    max_total: 10.,
                    duration_turns: 1,
                    target: Target::SelfUnit,
                }],
            ));
            // 护卫先结算。这里只观察原命中的通知，HpLost 由损血者本人响应。
            let original = |signal, effect| {
                let subject = match signal {
                    HpLost | ShieldBroken => victim,
                    _ => UnitId(0),
                };
                let effects = if signal == DamageResolved {
                    vec![Effect::Conditional {
                        condition: Condition::EventFlag {
                            flag: EventFlag::SharedDamage,
                        },
                        then_effects: vec![],
                        else_effects: vec![effect],
                    }]
                } else {
                    vec![effect]
                };
                Trigger {
                    owner: if signal == HpLost { victim } else { UnitId(0) }.into(),
                    uses: if signal == HpLost { 1 } else { 0 },
                    subject: Some(subject.into()),
                    ..listen(signal, effects)
                }
            };
            for (signal, amount) in [(Hit, 1.), (DamageResolved, 10.), (ShieldBroken, 20.)] {
                s.mechanics
                    .register_trigger(original(signal, reward(amount)));
            }
            s.mechanics
                .register_trigger(original(event, empty_target_hp()));
            if event != HpLost {
                s.mechanics.register_trigger(original(event, reward(30.)));
            }
            s.mechanics.register_trigger(listen(
                AttackCompleted,
                vec![
                    record("sum", EventValue::AttackDamage),
                    record("hits", EventValue::HitIndex),
                ],
            ));
            let r = simulate(&s, 5).unwrap();
            let hero = state(&r, UnitId(0));
            close(hero.dynamic_values[&"hits".into()], 1.);
            close(hero.dynamic_values[&"sum".into()], 100.);
            close(state(&r, victim).hp, 500.);
            assert_eq!(hero.energy, expected, "{event:?}, split={split}");
            if split {
                close(state(&r, guard).hp, 950.);
            }
        }
    }
}

#[test]
fn revival_reads_the_lethal_record_with_the_new_life_active() {
    let victim = UnitId(1);
    let mut s = scene(vec![damage(120., Target::AllEnemies)]);
    s.waves[0][0].initial_hp = 50.;
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(victim.into()),
        ..Trigger::new(
            victim,
            BattleEvent::Revive,
            vec![
                record("amount", EventValue::Damage),
                record("actual", EventValue::HpLoss),
                record("origin", EventValue::AttackId),
            ],
        )
    });
    let r = simulate(&s, 3).unwrap();
    let revived = state(&r, victim);
    close(revived.hp, 500.);
    for (key, amount) in [("amount", 120.), ("actual", 50.), ("origin", 1.)] {
        close(revived.dynamic_values[&key.into()], amount);
    }
}
