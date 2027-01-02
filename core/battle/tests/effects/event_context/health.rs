//! 主动耗血、实际扣血与治疗溢出的组合测试。
use super::{hook, hp_response, record, reward, when};
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("skill", effects)];
    let mut s = scenario(
        vec![hero, unit(UnitId(1), 2.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    s.max_actions = 1;
    s
}

fn spend(cost: HpCost, minimum_hp: f64, target: Target) -> Effect {
    Effect::ConsumeHp {
        cost,
        minimum_hp,
        target,
    }
}

fn heal(flat: f64, target: Target) -> Effect {
    Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.0,
        flat,
        target,
    }
}

#[test]
fn support_replacement_uses_raw_amount_and_preserves_other_recipients() {
    let mut s = scene(vec![
        heal(100.0, Target::AllAllies),
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 600.0,
            max_total: 1000.0,
            duration_turns: 2,
            target: Target::AllAllies,
        },
    ]);
    s.mechanics.support_costs.insert(
        UnitId(1),
        SupportCost {
            hp_steps: None,
            ratio: 0.5,
            max_hp_fraction: 0.25,
        },
    );
    s.mechanics.opening_ally_shield_percent = vec![0, 10];
    s.allies[0].stats.healing_bonus = 0.2;
    s.allies[1].stats.incoming_healing_bonus = 0.5;
    s.mechanics.triggers = vec![Trigger {
        subject: Some(UnitId(1).into()),
        ..hook(UnitId(1), BattleEvent::HpConsumed, vec![reward(1.0)])
    }];
    let result = simulate(&s, 42).unwrap();
    let ally = state(&result, UnitId(1));
    close(ally.hp, 1000.0 - 50.0 - 85.0 - 250.0);
    close(ally.energy, 3.0);
    close(ally.shield, 0.0);
    close(state(&result, UnitId(0)).shield, 600.0);
}

#[test]
fn consumption_uses_payers_hp_skips_shield_and_stops_at_floor() {
    let mut s = scene(vec![
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 200.0,
            max_total: 200.0,
            duration_turns: 2,
            target: Target::AllAllies,
        },
        spend(HpCost::Max { ratio: 0.02 }, 1.0, Target::AllAllies),
        spend(HpCost::Current { ratio: 0.15 }, 1.0, Target::AllAllies),
        Effect::AttackFinish,
    ]);
    s.allies[1].stats.max_hp = 2000.0;
    s.allies[1].initial_hp = 30.0;
    s.allies[1].stats.damage_reduction = 0.9;
    s.mechanics.ally_damage_factor = 0.1;
    s.mechanics.triggers = vec![
        hook(
            UnitId(1),
            BattleEvent::HpLost,
            vec![when(EventFlag::HpConsumption, reward(1.0))],
        ),
        Trigger {
            subject: Some(UnitId(1).into()),
            ..hook(
                UnitId(0),
                BattleEvent::HpConsumed,
                vec![
                    record("requested", EventValue::RequestedHpCost),
                    record("paid", EventValue::HpConsumed),
                    when(EventFlag::SourceIsSelf, reward(2.0)),
                ],
            )
        },
        hook(UnitId(0), BattleEvent::Hit, vec![reward(10.0)]),
        hook(
            UnitId(1),
            BattleEvent::AfterBeingAttacked,
            vec![reward(10.0)],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    close(hero.hp, 833.0);
    close(hero.energy, 2.0);
    close(hero.dynamic_values[&"requested".into()], 40.0);
    close(hero.dynamic_values[&"paid".into()], 29.0);
    let ally = state(&r, UnitId(1));
    close(ally.hp, 1.0);
    close(ally.shield, 200.0);
    close(ally.energy, 1.0);
}

#[test]
fn zero_allowed_consumption_can_restore_or_enter_incapacitation() {
    for restore in [true, false] {
        let mut s = scene(vec![spend(
            HpCost::Current { ratio: 1.0 },
            0.0,
            Target::SelfUnit,
        )]);
        if restore {
            s.mechanics
                .triggers
                .push(hook(UnitId(0), BattleEvent::HpLost, vec![hp_response()]));
        }
        s.mechanics.triggers.push(hook(
            UnitId(1),
            BattleEvent::Death,
            vec![
                when(EventFlag::HpConsumption, reward(1.0)),
                record("loss", EventValue::HpLoss),
            ],
        ));
        s.mechanics
            .triggers
            .push(hook(UnitId(1), BattleEvent::Kill, vec![reward(10.0)]));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, if restore { 1000.0 } else { 0.0 });
        close(state(&r, UnitId(1)).energy, if restore { 0.0 } else { 1.0 });
        if !restore {
            close(state(&r, UnitId(1)).dynamic_values[&"loss".into()], 1000.0);
        }
    }
}

#[test]
fn setting_front_hp_from_either_direction_meets_the_same_threshold() {
    let target = Target::SelfUnit;
    for before in [1., 104.] {
        let mut s = scene(vec![
            Effect::SetHpFraction {
                fraction: 0.1,
                target,
            },
            Effect::Conditional {
                condition: Condition::FrontHpAtMost { fraction: 0.1 },
                then_effects: vec![reward(5.)],
                else_effects: vec![],
            },
        ]);
        s.mechanics.ally_positions = vec![
            BattlePosition::Line {
                row: BattleRow::Front,
                slot: 0,
            },
            BattlePosition::Line {
                row: BattleRow::Back,
                slot: 0,
            },
        ];
        s.allies[0].stats.max_hp = 104.;
        s.allies[0].initial_hp = before;
        s.mechanics.register_trigger(hook(
            UnitId(0),
            BattleEvent::HpConsumed,
            vec![record("spent", EventValue::HpConsumed)],
        ));
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, UnitId(0));
        assert_eq!((hero.hp, hero.energy), (10.4, 5.));
        assert_eq!(
            hero.dynamic_values.get(&"spent".into()).copied(),
            (before > 10.4).then_some(before - 10.4)
        );
    }
}

#[test]
fn healing_keeps_a_finite_balance_and_reports_the_original_gap() {
    for (before, cap, amount) in [
        (16.4, 100.8, 100.),
        (3. * 2.0_f64.powi(970), f64::MAX, f64::MAX),
    ] {
        let mut s = scene(vec![heal(amount, Target::SelfUnit)]);
        s.allies[0].initial_hp = before;
        s.allies[0].stats.max_hp = cap;
        s.mechanics.register_trigger(hook(
            UnitId(0),
            BattleEvent::Heal,
            vec![
                record("effective", EventValue::EffectiveHealing),
                record("overflow", EventValue::Overhealing),
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, UnitId(0));
        assert_eq!(hero.hp, cap);
        assert_eq!(hero.dynamic_values[&"effective".into()], cap - before);
        assert_eq!(
            hero.dynamic_values[&"overflow".into()],
            amount - (cap - before)
        );
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            serde_json::to_value(hero).unwrap()["hp"].as_f64(),
            Some(cap)
        );
    }
}

#[test]
fn healing_reports_per_recipient_values_including_full_hp() {
    let mut s = scene(vec![heal(100.0, Target::AllAllies)]);
    s.allies[0].stats.healing_bonus = 0.2;
    s.allies[1].stats.incoming_healing_bonus = 0.3;
    s.allies[1].initial_hp = 950.0;
    let mut effects = vec![];
    for (key, field) in [
        ("raw", EventValue::Healing),
        ("actual", EventValue::EffectiveHealing),
        ("overflow", EventValue::Overhealing),
    ] {
        effects.push(Effect::SetDynamicValue {
            key: key.into(),
            value: Expression::Event { field },
            target: Target::EventTarget,
        });
    }
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..hook(UnitId(0), BattleEvent::Heal, effects)
    });
    let r = simulate(&s, 42).unwrap();
    for (id, raw, actual) in [(UnitId(0), 120.0, 0.0), (UnitId(1), 150.0, 50.0)] {
        let u = state(&r, id);
        close(u.hp, 1000.0);
        close(u.dynamic_values[&"raw".into()], raw);
        close(u.dynamic_values[&"actual".into()], actual);
        close(u.dynamic_values[&"overflow".into()], raw - actual);
    }
}

#[test]
fn nested_heal_uses_actual_cost_and_preserves_outer_event() {
    let mut s = scene(vec![spend(
        HpCost::Amount {
            value: Expression::Constant { value: 100.0 },
        },
        1.0,
        Target::SelfUnit,
    )]);
    s.allies[0].initial_hp = 41.0;
    s.allies[1].stats.healing_bonus = 0.5;
    s.mechanics.triggers = vec![
        hook(
            UnitId(1),
            BattleEvent::HpConsumed,
            vec![
                Effect::DynamicHeal {
                    amount: Expression::Event {
                        field: EventValue::HpConsumed,
                    },
                    target: Target::EventTarget,
                },
                record("paid", EventValue::HpLoss),
            ],
        ),
        hook(
            UnitId(1),
            BattleEvent::Heal,
            vec![
                record("restored", EventValue::EffectiveHealing),
                record("overflow", EventValue::Overhealing),
            ],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 61.0);
    let values = &state(&r, UnitId(1)).dynamic_values;
    close(values[&"paid".into()], 40.0);
    close(values[&"restored".into()], 60.0);
    close(values[&"overflow".into()], 0.0);
}

#[test]
fn consumption_and_received_attack_share_one_action_limit() {
    let mut s = scene(vec![damage(10.0, Target::AllEnemies), Effect::AttackFinish]);
    s.waves[0][0].actions = vec![action(
        "attack",
        vec![damage(10.0, Target::AllEnemies), Effect::AttackFinish],
    )];
    s.waves[0][0].stats.speed = 200.0;
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::AfterBeingAttacked,
            vec![
                spend(HpCost::Max { ratio: 0.1 }, 1.0, Target::SelfUnit),
                super::limited(LimitScope::Action, reward(10.0)),
            ],
        ),
        hook(
            UnitId(0),
            BattleEvent::HpConsumed,
            vec![when(
                EventFlag::TargetIsSelf,
                super::limited(LimitScope::Action, reward(1.0)),
            )],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 890.0);
    close(state(&r, UnitId(0)).energy, 1.0);
}

#[test]
fn negative_amounts_and_floor_are_rejected() {
    for effect in [
        heal(-1.0, Target::SelfUnit),
        spend(HpCost::Current { ratio: -0.1 }, 1.0, Target::SelfUnit),
        spend(HpCost::Max { ratio: 0.2 }, -1.0, Target::SelfUnit),
    ] {
        assert!(simulate(&scene(vec![effect]), 42)
            .unwrap_err()
            .contains("negative"));
    }
}

fn other_healing(s: &mut Scenario, amount: f64) -> Effect {
    use battle_core::modifiers::{Property, PropertyChange};
    let rule = war_buff(s, "incoming", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("incoming")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::IncomingHealingFromOthers,
            value: Expression::Constant { value: amount },
        });
    rule
}

#[test]
fn incoming_from_others_applies_before_effective_healing_and_overflow() {
    for (penalty, expected) in [(0.7, 30.), (0.9, 10.)] {
        for (source, raw) in [(UnitId(0), 100.), (UnitId(1), expected)] {
            let mut s = scene(vec![reward(0.)]);
            let mark = other_healing(&mut s, -penalty);
            s.allies[0].initial_hp = 995.;
            s.mechanics.register_trigger(Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![mark],
            ));
            s.mechanics.register_trigger(Trigger {
                subject: Some(UnitId(0).into()),
                ..hook(
                    source,
                    BattleEvent::ActionStart,
                    vec![heal(100., Target::EventSource)],
                )
            });
            s.mechanics.register_trigger(Trigger {
                subject: Some(source.into()),
                ..hook(
                    UnitId(0),
                    BattleEvent::Heal,
                    vec![
                        record("raw", EventValue::Healing),
                        record("actual", EventValue::EffectiveHealing),
                        record("extra", EventValue::Overhealing),
                        reward(1.),
                    ],
                )
            });
            let r = simulate(&s, 42).unwrap();
            let u = state(&r, UnitId(0));
            close(u.hp, 1000.);
            close(u.energy, 1.);
            close(u.dynamic_values[&"raw".into()], raw);
            close(u.dynamic_values[&"actual".into()], 5.);
            close(u.dynamic_values[&"extra".into()], raw - 5.);
        }
    }
}

fn healing_sprite(owner: UnitId, id: UnitId) -> Memosprite {
    Memosprite {
        owner,
        unit: unit(id, 1.),
        position: BattlePosition::Beyond,
        dismiss_on_owner_death: true,
        currency_wars: None,
    }
}

#[test]
fn incoming_from_others_uses_the_selected_healers_owner_without_changing_the_heal_source() {
    let sprite = UnitId(3);
    let mut s = scene(vec![
        Effect::SummonMemosprite { id: sprite },
        Effect::HealBy {
            healer: Target::OwnedMemosprite,
            amount: Expression::Constant { value: 100. },
            target: Target::AllAllies,
        },
    ]);
    s.mechanics
        .memosprites
        .push(healing_sprite(UnitId(0), sprite));
    let mark = other_healing(&mut s, -0.7);
    for u in &mut s.allies {
        u.initial_hp = 500.;
        s.mechanics.triggers.push(Trigger::new(
            u.id,
            BattleEvent::BattleStart,
            vec![mark.clone()],
        ));
    }
    s.mechanics.triggers.push(Trigger {
        subject: Some(sprite.into()),
        ..hook(UnitId(0), BattleEvent::Heal, vec![reward(1.)])
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 600.);
    close(state(&r, UnitId(1)).hp, 530.);
    close(state(&r, UnitId(0)).energy, 2.);
}

fn rescue_scene(healer: UnitId, sprite_owner: UnitId, effects: Vec<Effect>) -> Scenario {
    let patient = UnitId(0);
    let sprite = UnitId(3);
    let mut s = scene(vec![reward(0.)]);
    s.allies[0].initial_hp = 500.;
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(600., Target::EnemyLowestHp)])];
    s.mechanics
        .memosprites
        .push(healing_sprite(sprite_owner, sprite));
    let mark = other_healing(&mut s, -1.);
    s.mechanics.triggers = vec![
        Trigger::new(patient, BattleEvent::BattleStart, vec![mark]),
        Trigger::new(
            sprite_owner,
            BattleEvent::BattleStart,
            vec![Effect::SummonMemosprite { id: sprite }],
        ),
        Trigger {
            subject: Some(patient.into()),
            ..hook(healer, BattleEvent::BeforeIncapacitation, effects)
        },
        Trigger {
            subject: Some(healer.into()),
            ..hook(
                UnitId(1),
                BattleEvent::Heal,
                vec![
                    reward(1.),
                    record("raw", EventValue::Healing),
                    record("actual", EventValue::EffectiveHealing),
                ],
            )
        },
    ];
    s
}

fn rescue() -> Effect {
    Effect::PreventDeathByHealer {
        ratio: 0.,
        flat: 100.,
    }
}

#[test]
fn incoming_from_others_uses_the_declared_owner_during_rescue() {
    let patient = UnitId(0);
    let ally = UnitId(1);
    let sprite = UnitId(3);
    for (healer, sprite_owner, expected, sprite_alive) in [
        (sprite, patient, 100., true),
        (sprite, ally, 0., true),
        (patient, patient, 100., true),
        (ally, patient, 0., false),
    ] {
        let s = rescue_scene(healer, sprite_owner, vec![rescue()]);
        let r = simulate(&s, 42).unwrap();
        let observer = state(&r, ally);
        close(observer.energy, 1.);
        close(observer.dynamic_values[&"raw".into()], expected);
        close(observer.dynamic_values[&"actual".into()], expected);
        close(state(&r, patient).hp, expected);
        assert_eq!(state(&r, sprite).alive, sprite_alive);
    }
}

#[test]
fn pending_owner_stays_out_of_regular_healing_targets() {
    let s = rescue_scene(
        UnitId(3),
        UnitId(0),
        vec![heal(100., Target::MemospriteOwner)],
    );
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(0)).alive);
    close(state(&r, UnitId(1)).energy, 0.);
}

#[test]
fn dismissed_memosprite_cannot_finish_rescuing_its_owner() {
    let owner = UnitId(0);
    let sprite = UnitId(3);
    let dismiss = Effect::DismissMemosprite { id: sprite };
    let before = rescue_scene(sprite, owner, vec![dismiss.clone(), rescue()]);
    let mut during = rescue_scene(sprite, owner, vec![rescue()]);
    let debuff = timed_status(
        &mut during,
        "debuff",
        StatusKind::Debuff,
        1,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    during
        .mechanics
        .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, vec![debuff]));
    during.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        ..hook(sprite, BattleEvent::ModifierRemoved, vec![dismiss])
    });
    for mut s in [before, during] {
        // 退场必须由召回触发，避免主人阵亡时的自动退场掩盖遗漏的回调。
        s.mechanics.memosprites[0].dismiss_on_owner_death = false;
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, sprite).alive);
        assert!(!state(&r, owner).alive);
        close(state(&r, UnitId(1)).energy, 0.);
    }
}

#[test]
fn incoming_from_others_checks_current_reception_when_periodic_healing_ticks() {
    use battle_core::modifiers::{Lifetime, Property, PropertyChange, TickUnit};
    let mut s = scene(vec![reward(0.)]);
    s.allies[0].initial_hp = 500.;
    s.allies[0].stats.incoming_healing_bonus = 0.1;
    s.allies[1].stats.healing_bonus = 0.2;
    let mark = other_healing(&mut s, -0.7);
    let mut hot = war_buff(&mut s, "regen", &[]);
    let Effect::AddModifier { target, .. } = &mut hot else {
        unreachable!()
    };
    *target = Target::AllyLowestHp;
    let def = s.mechanics.modifier_definitions.get_mut("regen").unwrap();
    def.properties.push(PropertyChange {
        property: Property::PeriodicHealing,
        value: Expression::Constant { value: 100. },
    });
    def.lifetime = Some(Lifetime {
        event: BattleEvent::NormalTurnStartEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.mechanics.triggers = vec![
        Trigger::new(UnitId(1), BattleEvent::BattleStart, vec![hot]),
        Trigger::new(UnitId(0), BattleEvent::BattleStart, vec![mark]),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 560.);
}

#[test]
fn guard_and_change_distinguish_recovery_from_ordinary_healing() {
    let observer = UnitId(1);
    for rescue in [
        Some(Effect::RestoreEventHpPoints { amount: 300. }),
        Some(Effect::PreventDeathHeal { fraction: 0.3 }),
        None,
    ] {
        let mut s = scene(vec![
            spend(HpCost::Current { ratio: 0.25 }, 0., Target::SelfUnit),
            heal(10., Target::SelfUnit),
            spend(HpCost::Current { ratio: 1. }, 0., Target::SelfUnit),
        ]);
        for (event, amount, recovery) in [
            (BattleEvent::HpGuardCheck, 1., 10.),
            (BattleEvent::HpChanged, 2., 20.),
            (BattleEvent::Heal, 0., 50.),
        ] {
            s.mechanics.register_trigger(hook(
                observer,
                event,
                vec![
                    reward(amount),
                    when(EventFlag::RecoveredFromZero, reward(recovery)),
                ],
            ));
        }
        if let Some(save) = rescue {
            s.mechanics.register_trigger(hook(
                observer,
                BattleEvent::BeforeIncapacitation,
                vec![save, when(EventFlag::RecoveredFromZero, reward(50.))],
            ));
        } else {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.3,
                av_penalty: 0.,
            });
        }
        let result = simulate(&s, 42).unwrap();
        close(state(&result, UnitId(0)).hp, 300.);
        // 四次生命变化，两次防护检查。两种事件各有一次零血恢复。
        close(state(&result, observer).energy, 40.);
    }
}

#[test]
fn point_rescue_binds_the_healer_and_patient_before_optional_dispel() {
    use battle_core::{mechanics::attributes::Attribute, modifiers::Property};
    let patient = UnitId(0);
    let ally = UnitId(1);
    for (healer, dispel_after, expected) in [(patient, true, 160.), (ally, false, 180.)] {
        let mut s = scene(vec![spend(
            HpCost::Current { ratio: 1. },
            0.,
            Target::SelfUnit,
        )]);
        s.allies[0].initial_hp = 80.;
        s.allies[1].stats.healing_bonus = 0.25;
        // 合成负面让受疗加成增加 100%，用治疗量区分驱散顺序。
        let wound = timed_status(
            &mut s,
            "wound",
            StatusKind::Debuff,
            3,
            &[Property::Bonus(Attribute::IncomingHealingBonus)],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let save = Effect::PreventDeathHealPoints {
            amount: if dispel_after {
                Expression::Constant { value: 80. }
            } else {
                Expression::Event {
                    field: EventValue::HpLoss,
                }
            },
            dispel_after,
        };
        s.mechanics.triggers = vec![
            hook(patient, BattleEvent::BattleStart, vec![wound]),
            hook(
                healer,
                BattleEvent::BeforeIncapacitation,
                vec![save.clone(), save],
            ),
            Trigger {
                subject: Some(healer.into()),
                ..hook(
                    ally,
                    BattleEvent::Heal,
                    vec![
                        reward(1.),
                        record("actual", EventValue::EffectiveHealing),
                        Effect::Energy {
                            amount: 2.,
                            target: Target::EventTarget,
                        },
                    ],
                )
            },
            hook(ally, BattleEvent::ModifierRemoved, vec![reward(10.)]),
        ];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, patient).hp, expected);
        close(state(&r, patient).energy, 2.);
        close(state(&r, ally).dynamic_values[&"actual".into()], expected);
        close(state(&r, ally).energy, if dispel_after { 11. } else { 1. });
    }
}

#[test]
fn point_rescue_rejects_ordinary_actions_and_negative_healing() {
    let save = |value| Effect::PreventDeathHealPoints {
        amount: Expression::Constant { value },
        dispel_after: false,
    };
    let error = simulate(&scene(vec![save(20.)]), 42).unwrap_err();
    assert!(
        error.contains("rescue requires before_incapacitation"),
        "{error}"
    );
    let mut s = scene(vec![spend(
        HpCost::Current { ratio: 1. },
        0.,
        Target::SelfUnit,
    )]);
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::BeforeIncapacitation,
        vec![save(-1.)],
    ));
    let error = simulate(&s, 42).unwrap_err();
    assert!(
        error.contains("negative") && error.contains("base healing"),
        "{error}"
    );
}
