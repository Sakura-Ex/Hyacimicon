//! 实时转化按状态所属单位读取，随生命值与场上人数变化。
mod play_wave;

use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::{Expression as X, FieldValue, HitValue, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{HitFilter, HitStat, ModifierDefinition, Property, PropertyChange, StackMode},
};

fn constant(value: f64) -> X {
    X::Constant { value }
}

#[test]
fn comparison_uses_the_same_strict_boundary_in_formulas_as_in_conditions() {
    for (comparison, expected) in [
        (Comparison::Less, 0.),
        (Comparison::LessEqual, 1.),
        (Comparison::Equal, 1.),
        (Comparison::NotEqual, 0.),
        (Comparison::Greater, 0.),
        (Comparison::GreaterEqual, 1.),
    ] {
        let x = X::Test {
            left: Box::new(constant(0.5)),
            comparison,
            right: Box::new(constant(0.5)),
        };
        close(x.evaluate(&|_| None).unwrap(), expected);
    }
    assert!(X::Field {
        field: FieldValue::EnemyCount
    }
    .evaluate(&|_| None)
    .is_err());
}

#[test]
fn holder_conversions_recheck_each_recipient_and_count_only_living_opponents() {
    let (a, b, c, d) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    let mut s = scenario(
        vec![unit(a, 100.), unit(b, 90.)],
        vec![vec![unit(c, 1.), unit(d, 1.)]],
    );
    s.max_actions = 2;
    s.waves[0][1].initial_hp = 1.;
    s.allies[1].initial_hp = 500.;
    let excess = X::Test {
        left: Box::new(X::TargetHealth {
            target: Target::SelfUnit,
            field: TargetHealthField::Hp,
        }),
        comparison: Comparison::Greater,
        right: Box::new(constant(500.)),
    };
    let rule = ModifierDefinition {
        lifetime: None,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        properties: vec![
            PropertyChange {
                property: Property::HolderConversion(Attribute::DamageBonus),
                value: excess,
            },
            PropertyChange {
                property: Property::conversion(Attribute::DamageBonus),
                value: X::Field {
                    field: FieldValue::EnemyCount,
                },
            },
        ],
    };
    s.mechanics
        .modifier_definitions
        .insert("marker".into(), rule);
    let strike = damage(10., Target::AllEnemies);
    s.allies[0].actions = vec![action(
        "give",
        vec![
            Effect::AddModifier {
                id: "marker".into(),
                stacks: constant(1.),
                target: Target::AllAllies,
            },
            strike.clone(),
        ],
    )];
    s.allies[1].actions = vec![action(
        "hit",
        vec![
            strike.clone(),
            Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.,
                flat: 1.,
                target: Target::SelfUnit,
            },
            strike,
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    // 第一次命中时有两个敌人。换人后只剩一个，生命超过阈值后再加一份。
    close(state(&r, c).hp, 1000. - 40. - 20. - 30.);
}

fn hit_scene(value: X) -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 125.)],
        vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.waves[0][1].initial_hp = 500.;
    s.mechanics.modifier_definitions.insert(
        "bonus".into(),
        ModifierDefinition {
            lifetime: None,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 2,
            properties: vec![PropertyChange {
                property: Property::HitBonus {
                    filter: HitFilter::Any,
                    stat: HitStat::Damage,
                },
                value,
            }],
        },
    );
    s.allies[0].actions = vec![action(
        "strike",
        vec![
            Effect::AddModifier {
                id: "bonus".into(),
                stacks: constant(2.),
                target: Target::SelfUnit,
            },
            damage(100., Target::AllEnemies),
            damage(100., Target::AllEnemies),
        ],
    )];
    s
}

#[test]
fn hit_conditions_short_circuit_and_recheck_each_target_after_damage() {
    let s = hit_scene(X::When {
        condition: Box::new(Condition::All {
            conditions: vec![
                Condition::Compare {
                    left: X::Hit {
                        field: HitValue::Stacks,
                    },
                    comparison: Comparison::Equal,
                    right: constant(2.),
                },
                Condition::Compare {
                    left: X::TargetHealth {
                        target: Target::ContextTarget,
                        field: TargetHealthField::Hp,
                    },
                    comparison: Comparison::Greater,
                    right: constant(700.),
                },
                Condition::Any {
                    conditions: vec![
                        Condition::Not {
                            condition: Box::new(Condition::Slowed {
                                target: Target::ContextTarget,
                            }),
                        },
                        Condition::Compare {
                            left: X::Divide {
                                left: Box::new(constant(1.)),
                                right: Box::new(constant(0.)),
                            },
                            comparison: Comparison::Greater,
                            right: constant(0.),
                        },
                    ],
                },
            ],
        }),
        value: Box::new(X::Multiply {
            left: Box::new(X::attribute(Attribute::Speed).capped_steps(
                100,
                std::num::NonZeroU16::new(10).unwrap(),
                3,
            )),
            right: Box::new(constant(0.5)),
        }),
    });
    let result = simulate(&s, 1).unwrap();
    // 首个目标首击吃到两档、两层加成，第二击恰好落在严格阈值上。
    close(state(&result, UnitId(1)).hp, 600.);
    close(state(&result, UnitId(2)).hp, 300.);
}

#[test]
fn hit_expressions_reject_ambient_targets_and_defaulted_variables() {
    for (value, message) in [
        (
            X::TargetEnergy {
                target: Target::AbilityTarget,
            },
            "unsupported hit target",
        ),
        (
            X::VariableOrDefault {
                key: "fallback".into(),
                default: 1.,
            },
            "unsupported expression",
        ),
        (
            X::When {
                condition: Box::new(Condition::InAction),
                value: Box::new(constant(1.)),
            },
            "unsupported condition",
        ),
        (
            X::When {
                condition: Box::new(Condition::Any {
                    conditions: vec![
                        Condition::All { conditions: vec![] },
                        Condition::HasModifier {
                            id: "named".into(),
                            target: Target::ContextTarget,
                        },
                    ],
                }),
                value: Box::new(constant(1.)),
            },
            "unsupported condition",
        ),
    ] {
        let mut s = hit_scene(value);
        // 即便没有施加该状态，也必须在建场时拒绝隐藏在短路分支里的非法读取。
        s.allies[0].actions[0].effects = vec![damage(10., Target::AllEnemies)];
        let error = simulate(&s, 1).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
    assert!(X::Hit {
        field: HitValue::Stacks
    }
    .evaluate(&|_| None)
    .is_err());
}

#[test]
fn complete_steps_clamp_below_base_and_above_cap() {
    let step = std::num::NonZeroU16::new(10).unwrap();
    for (speed, expected) in [(90., 0.), (109.99, 0.), (110., 1.), (150., 3.)] {
        let steps = constant(speed).capped_steps(100, step, 3);
        close(steps.evaluate(&|_| None).unwrap(), expected);
    }
}

#[test]
fn imprisonment_reads_the_current_victim_and_ends_on_dispel() {
    let mut s = hit_scene(X::Hit {
        field: HitValue::Imprisoned,
    });
    let prison = crate::common::timed_status(
        &mut s,
        "restraint",
        StatusKind::Control,
        2,
        &[Property::Imprisonment],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    let effects = &mut s.allies[0].actions[0].effects;
    effects.insert(1, prison);
    effects.insert(
        3,
        Effect::Dispel {
            kind: StatusKind::Control,
            count: None,
            target: Target::AllEnemies,
        },
    );
    let result = simulate(&s, 7).unwrap();
    // 低血目标仅首击获得两层命中加成，另一目标的两击均无加成。
    close(state(&result, UnitId(1)).hp, 800.);
    close(state(&result, UnitId(2)).hp, 100.);
    s.mechanics
        .status_rules
        .get_mut("cw/status/restraint")
        .unwrap()
        .kind = StatusKind::Debuff;
    let error = simulate(&s, 7).unwrap_err();
    assert!(
        error.contains("imprisonment requires a control status"),
        "{error}"
    );
}

#[test]
fn banger_field_reads_the_current_owner_after_each_gain() {
    let (a, b, enemy) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(a, 120.), unit(b, 80.)],
        vec![vec![unit(enemy, 1.)]],
    );
    s.max_actions = 1;
    s.allies[1].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("moment", vec![])
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        performers: vec![AhaPerformer {
            owner: b,
            number: 1,
            action: "moment".into(),
            promoted_action: None,
        }],
        ..Default::default()
    });
    let read = Effect::DynamicEnergy {
        amount: X::Field {
            field: FieldValue::Banger,
        },
        target: Target::SelfUnit,
    };
    // Only b receives the opening grant. The three reads for a must be 0, 4 and 11.
    s.allies[0].actions[0].effects = vec![
        read.clone(),
        Effect::GainBanger { amount: 4. },
        read.clone(),
        Effect::GainBanger { amount: 7. },
        read,
    ];
    let result = simulate(&s, 1).unwrap();
    close(state(&result, a).energy, 15.);
}

#[test]
fn shield_bonus_follows_the_last_layer_from_the_same_live_provider() {
    use battle_core::mechanics::attributes::Read;
    let (a, b, enemy) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(a, 1.), unit(b, 100.)],
        vec![vec![unit(enemy, 1.)]],
    );
    s.max_actions = 3;
    s.mechanics.modifier_definitions.insert(
        "ward".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::CritDamageWhileShieldedBySource,
                value: constant(0.4),
            }],
        },
    );
    let layer = |duration_turns| Effect::LayeredShield {
        key: 7,
        mode: ShieldMode::Replace,
        amount: constant(12.),
        max_total: constant(40.),
        duration_turns,
        target: Target::AllAllies,
    };
    let provider = vec![
        Effect::AddModifier {
            id: "ward".into(),
            target: Target::AllAllies,
            stacks: constant(1.),
        },
        layer(2),
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 10.,
            max_total: 100.,
            duration_turns: 3,
            target: Target::AllAllies,
        },
    ];
    s.allies[1].actions[0].effects = vec![Effect::DynamicEnergy {
        amount: X::Attribute {
            stat: Attribute::CritDamage,
            read: Read::Total,
        },
        target: Target::SelfUnit,
    }];
    for absent in [false, true] {
        let mut effects = provider.clone();
        if absent {
            effects.push(Effect::ForceDefeatSelf);
        }
        s.mechanics.triggers = vec![
            Trigger::new(a, BattleEvent::BattleStart, effects),
            Trigger::new(b, BattleEvent::BattleStart, vec![layer(0)]),
        ];
        let result = simulate(&s, 1).unwrap();
        let recipient = state(&result, b);
        // Two layers, one unkeyed layer, then just the other provider's layer.
        close(recipient.energy, if absent { 3. } else { 1.4 + 1.4 + 1. });
        close(recipient.shield, 12.);
    }
}

#[test]
fn base_hp_ratio_keeps_entry_health_and_white_health_separate() {
    let hero = UnitId(0);
    let mut s = scenario(vec![unit(hero, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.mechanics.modifier_definitions.insert(
        "health".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![
                PropertyChange {
                    property: Property::BaseHpRatio,
                    value: constant(0.2),
                },
                PropertyChange {
                    property: Property::MaxHpRatio,
                    value: constant(0.1),
                },
            ],
        },
    );
    s.allies[0].actions[0].effects = vec![Effect::AddModifier {
        id: "health".into(),
        target: Target::SelfUnit,
        stacks: constant(1.),
    }];
    assert!(simulate(&s, 1).unwrap_err().contains("base_hp"));
    for invalid in [-1., f64::NAN, f64::INFINITY] {
        s.mechanics.base_hp.insert(hero, invalid);
        assert!(simulate(&s, 1).unwrap_err().contains("base_hp"));
    }
    s.mechanics.base_hp.insert(hero, 400.);
    let result = simulate(&s, 1).unwrap();
    close(state(&result, hero).max_hp, 1000. * 1.1 + 400. * 0.2);
    close(state(&result, hero).hp, 1000.);
}

#[test]
fn modifier_source_filter_binds_the_hit_pair_and_rejects_ambient_sources() {
    use battle_core::model::{BattleEvent, StatusKind, Trigger};
    let bonus = |source| X::When {
        condition: Box::new(Condition::HasModifierFrom {
            id: "cw/status/mark".into(),
            target: Target::ContextTarget,
            source,
        }),
        value: Box::new(constant(0.5)),
    };
    let mut s = hit_scene(bonus(Target::SelfUnit));
    let mark = crate::common::timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.allies[0].actions[0].effects.insert(0, mark);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "cw/status/mark".into(),
            stacks: constant(1.),
            target: Target::SelfUnit,
        }],
    ));
    // 两个目标都有标记，只有第二个目标的标记来自出手者。
    let result = simulate(&s, 1).unwrap();
    close(state(&result, UnitId(1)).hp, 1000. - 2. * 100.);
    close(state(&result, UnitId(2)).hp, 500. - 2. * 200.);

    let error = simulate(&hit_scene(bonus(Target::EventSource)), 1).unwrap_err();
    assert!(
        error.contains("unsupported hit target EventSource"),
        "{error}"
    );
}

#[test]
fn battle_side_checks_the_actual_hit_pair() {
    for (ally, expected) in [(true, 800.), (false, 600.)] {
        let s = hit_scene(X::When {
            condition: Box::new(Condition::All {
                conditions: vec![
                    Condition::OnBattleSide {
                        target: Target::SelfUnit,
                        ally: true,
                    },
                    Condition::OnBattleSide {
                        target: Target::ContextTarget,
                        ally,
                    },
                ],
            }),
            value: Box::new(constant(0.5)),
        });
        let result = simulate(&s, 1).unwrap();
        close(state(&result, UnitId(1)).hp, expected);
    }
}

#[test]
fn battle_side_keeps_the_player_side_fixed_when_the_enemy_acts() {
    let mut enemy = unit(UnitId(1), 100.);
    enemy.actions = vec![action(
        "probe",
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::OnBattleSide {
                        target: Target::SelfUnit,
                        ally: false,
                    },
                    Condition::OnBattleSide {
                        target: Target::AbilityTarget,
                        ally: true,
                    },
                ],
            },
            then_effects: vec![damage(20., Target::AbilityTarget)],
            else_effects: vec![damage(10., Target::AbilityTarget)],
        }],
    )];
    let mut s = scenario(vec![unit(UnitId(0), 1.)], vec![vec![enemy]]);
    s.max_actions = 1;
    let result = simulate(&s, 1).unwrap();
    close(state(&result, UnitId(0)).hp, 980.);
}

mod team_position;

#[test]
fn weakness_source_uses_the_hit_pair_and_preserves_errors_under_not() {
    use battle_core::{
        elements::Element,
        weakness::{WeaknessElement, WeaknessSource},
    };

    let bonus = |target, provider| X::When {
        condition: Box::new(Condition::Not {
            condition: Box::new(Condition::HasWeakness {
                target,
                element: WeaknessElement::Unit(provider),
                source: WeaknessSource::Natural,
            }),
        }),
        value: Box::new(constant(0.5)),
    };
    // 攻击者只有雷弱点。按每个受击者的属性重读，第二个目标的火属性触发加成。
    let mut s = hit_scene(bonus(Target::SelfUnit, Target::ContextTarget));
    s.mechanics.battle_profiles = [
        (UnitId(1), BattleProfile::new(42, None, Element::Thunder)),
        (UnitId(2), BattleProfile::new(43, None, Element::Fire)),
    ]
    .into();
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(0), vec![Element::Thunder]);
    let result = simulate(&s, 7).unwrap();
    close(state(&result, UnitId(1)).hp, 800.);
    close(state(&result, UnitId(2)).hp, 100.);

    s.mechanics.natural_weaknesses.remove(&UnitId(0));
    assert_eq!(
        simulate(&s, 7).unwrap_err(),
        "missing natural weaknesses for condition target UnitId(0)"
    );
    for (target, provider, invalid) in [
        (Target::AbilityTarget, Target::SelfUnit, "AbilityTarget"),
        (Target::ContextTarget, Target::EventSource, "EventSource"),
    ] {
        let error = simulate(&hit_scene(bonus(target, provider)), 7).unwrap_err();
        assert!(
            error.contains(&format!("unsupported hit target {invalid}")),
            "{error}"
        );
    }
}
