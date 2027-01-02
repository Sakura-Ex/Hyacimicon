//! 能量和战技点按事件区分请求、实际收支和溢出。
use super::{hook, record, reward};
use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession},
    expression::Expression as E,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::*,
};

fn num(value: f64) -> E {
    E::Constant { value }
}
fn points(value: f64) -> Effect {
    Effect::SkillPoints { amount: num(value) }
}
fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("basic", effects)];
    let mut s = scenario(
        vec![hero, unit(UnitId(1), 1.0)],
        vec![vec![unit(UnitId(2), 2.0)]],
    );
    s.max_actions = 1;
    s
}

fn with_ultimate(initial: f64, effects: Vec<Effect>) -> Scenario {
    let mut s = scene(effects);
    s.ally_skill_points.initial = 2;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        sp_cost: 1,
        ..action("burst", vec![damage(10., Target::AbilityTarget)])
    });
    s.mechanics
        .resources
        .insert(UnitId(0), ResourceDefinition::paid(initial, 12., 6.));
    s
}

fn charge(amount: E) -> Effect {
    Effect::UltimateResource {
        amount,
        target: Target::SelfUnit,
    }
}

#[test]
fn ultimate_resource_clamps_separately_and_never_emits_energy_events() {
    for (delta, before, after) in [(20., 12., 6.), (0.5, 6., 0.), (-10., 0., 0.)] {
        let mut s = with_ultimate(5.5, vec![charge(E::Variable { key: "gain".into() })]);
        s.mechanics
            .dynamic_values
            .insert(UnitId(0), [("gain".into(), delta)].into());
        for event in [BattleEvent::EnergySpent, BattleEvent::EnergyGained] {
            s.mechanics.triggers.push(hook(
                UnitId(1),
                event,
                vec![record("energy", EventValue::ResourceAmount)],
            ));
        }
        let first = simulate(&s, 42).unwrap();
        assert_eq!(state(&first, UnitId(0)).ultimate_resource, Some(before));
        s.max_actions = 2;
        s.max_av = 110.;
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, UnitId(0));
        assert_eq!(hero.ultimate_resource, Some(after));
        close(hero.energy, 0.);
        assert!(!state(&r, UnitId(1))
            .dynamic_values
            .contains_key(&"energy".into()));
        assert_eq!(r.ally_skill_points, if before >= 6. { 1 } else { 2 });
    }
}

#[test]
fn queued_ultimate_rechecks_its_own_resource_before_either_payment() {
    let mut s = with_ultimate(6., vec![reward(0.)]);
    s.allies[0].initial_energy = 100.;
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![
            Effect::Request {
                kind: RequestKind::Ultimate,
                action: Some("burst".into()),
                target: Target::SelfUnit,
            },
            charge(num(-0.5)),
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 1000.);
    close(state(&r, UnitId(0)).energy, 100.);
    assert_eq!(state(&r, UnitId(0)).ultimate_resource, Some(5.5));
    assert_eq!(r.ally_skill_points, 2);
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_pays_the_ultimate_resource_once_from_either_decision_window() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let s = with_ultimate(6.5, vec![reward(0.)]);
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    for point in ["insert", "normal_turn"] {
        let mut steps = vec![];
        if point == "normal_turn" {
            steps.push(json!({"point":"insert","choice":{"kind":"skip"}}));
        }
        steps.push(json!({
            "point":point, "choice":{"kind":"action","actor":0,"action":"burst"},
            "expect":[
                {"offset":0,"kind":"request_queued","actor":0,"amount":6.5},
                {"offset":1,"kind":"ultimate_resource_cost","actor":0,"target":0,"action":"burst","amount":6},
                {"offset":2,"kind":"ultimate_turn_start","actor":0,"amount":0.5}
            ],
            "expect_after":{"units":[{"id":0,"energy":0,"ultimate_resource":0.5}]}
        }));
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1, "steps":steps, "random_outcomes":[],
            "expect_opening":{"units":[{"id":0,"energy":0,"ultimate_resource":6.5}]},
            "expect_result":{"actions":1,"state":{"ally_skill_points":1,"units":[
                {"id":0,"ultimate_resource":0.5},{"id":2,"hp":990}
            ]}}
        }))
        .unwrap();
        let report = replay(&file, 42, &script).unwrap();
        let events = &report.battle_result().events;
        assert!(!events.iter().any(|event| event.kind == "energy_cost"));
    }
}

#[test]
fn ultimate_resource_requires_a_unique_owner_valid_limits_and_one_payment_source() {
    let base = with_ultimate(0., vec![]);
    for (initial, maximum, cost) in [
        (-1., 12., 6.),
        (13., 12., 6.),
        (f64::NAN, 12., 6.),
        (0., f64::INFINITY, 6.),
        (0., 12., 0.),
        (0., 12., 13.),
        (0., 12., f64::NAN),
    ] {
        let mut s = base.clone();
        s.mechanics
            .resources
            .insert(UnitId(0), ResourceDefinition::paid(initial, maximum, cost));
        assert!(BattleSession::new(&s, 42).is_err());
    }
    let mut s = base.clone();
    s.waves.push(vec![unit(UnitId(0), 1.)]);
    assert!(BattleSession::new(&s, 42).is_err());
    let mut s = base.clone();
    let paid = s.mechanics.resources.remove(&UnitId(0)).unwrap();
    s.mechanics.resources.insert(UnitId(9), paid);
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("unknown unit 9 in mechanics.resources"));
    let paid = s.mechanics.resources.remove(&UnitId(9)).unwrap();
    s.mechanics.resources.insert(UnitId(1), paid);
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("requires an ultimate"));
    let mut s = base;
    s.allies[0].actions[1].energy_cost = 1.;
    assert!(BattleSession::new(&s, 42)
        .err()
        .unwrap()
        .contains("energy_cost"));
    let missing = scene(vec![charge(num(0.5))]);
    assert!(simulate(&missing, 42)
        .unwrap_err()
        .contains("missing ultimate resource"));
}

#[test]
fn invalid_energy_is_rejected_before_the_first_action_even_for_later_waves() {
    for invalid in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut s = scene(vec![]);
        s.waves.push(vec![unit(UnitId(3), 1.0)]);
        s.waves[1][0].actions[0].energy_cost = invalid;
        let error = BattleSession::new(&s, 42).err().unwrap();
        assert!(error.contains("energy_cost") && error.contains("UnitId(3)"));

        s.waves[1][0].actions[0].energy_cost = 0.0;
        s.waves[1][0].actions[0].energy_gain = invalid;
        assert!(BattleSession::new(&s, 42)
            .err()
            .unwrap()
            .contains("energy_gain"));

        let mut s = scene(vec![]);
        s.allies[0].initial_energy = invalid;
        assert!(BattleSession::new(&s, 42).is_err());
        s.allies[0].initial_energy = 0.0;
        s.allies[0].max_energy = invalid;
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn filling_ordinary_energy_unlocks_an_ultimate_at_the_exact_cap() {
    use battle_core::engine::BattleStep;

    let target = Target::SelfUnit;
    for fill in [
        Effect::ActivateUltimate { target },
        Effect::FillUltimate { target },
    ] {
        let mut s = scene(vec![fill]);
        let hero = &mut s.allies[0];
        hero.initial_energy = 16.1;
        hero.max_energy = 100.8;
        hero.actions.push(Action {
            kind: ActionKind::Ultimate,
            energy_cost: hero.max_energy,
            ..action("burst", vec![damage(1., Target::AllEnemies)])
        });
        s.mechanics.register_trigger(hook(
            UnitId(0),
            BattleEvent::EnergyChanged,
            vec![
                record("request", EventValue::RequestedEnergy),
                record("delta", EventValue::EnergyDelta),
                record("overflow", EventValue::EnergyOverflowAmount),
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, UnitId(0));
        assert_eq!(hero.energy, 100.8);
        assert_eq!(hero.dynamic_values[&"request".into()], 100.8 - 16.1);
        assert_eq!(hero.dynamic_values[&"delta".into()], 100.8 - 16.1);
        assert_eq!(hero.dynamic_values[&"overflow".into()], 0.);

        s.max_actions = 2;
        let mut session = BattleSession::new(&s, 42).unwrap();
        let mut offered = false;
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            if d.legal.iter().any(|op| op.actor == 0 && op.action == 1) {
                offered = true;
                break;
            }
            let (id, choice) = (d.id, d.legal.first().cloned());
            session.submit(id, choice).unwrap();
        }
        assert!(offered);
    }
}

#[test]
fn fixed_energy_can_still_be_spent_from_a_fractional_cap() {
    let mut s = scene(vec![
        reward(-0.5),
        Effect::DynamicEnergy {
            amount: num(-0.5),
            target: Target::SelfUnit,
        },
    ]);
    s.allies[0].max_energy = 1.5;
    s.allies[0].initial_energy = 2.0;
    assert!(BattleSession::new(&s, 42).is_err());
    s.allies[0].initial_energy = 1.5;
    s.allies[1].max_energy = 0.0;
    close(state(&simulate(&s, 42).unwrap(), UnitId(0)).energy, 0.5);
}

#[test]
fn regular_energy_effect_requires_a_nonnegative_evaluated_amount() {
    let s = scene(vec![Effect::RegenerateEnergy {
        amount: num(-0.5),
        target: Target::SelfUnit,
    }]);
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("negative regular energy gain"));
}

fn boost_hero_regeneration(s: &mut Scenario) {
    s.mechanics.modifier_definitions.insert(
        "rate".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::EnergyRegenRate),
                value: num(0.5),
            }],
        },
    );
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "rate".into(),
            stacks: num(1.0),
            target: Target::SelfUnit,
        }],
    ));
}

#[test]
fn external_energy_cannot_ready_or_pay_for_a_dedicated_ultimate() {
    for capacity in [100., 0.] {
        let mut s = with_ultimate(5.5, vec![charge(num(0.5))]);
        boost_hero_regeneration(&mut s);
        s.allies[0].max_energy = capacity;
        s.allies[0].initial_hp = 500.;
        s.allies[1].stats.speed = 125.;
        s.allies[1].actions[0] = action(
            "recharge",
            vec![
                Effect::RegenerateEnergy {
                    amount: num(60.),
                    target: Target::AllyLowestHp,
                },
                Effect::Energy {
                    amount: 10.,
                    target: Target::AllyLowestHp,
                },
            ],
        );
        // 队友先补 60 × 1.5 + 10 普通能量。本人普攻加半点专属资源后，终结技才可插入。
        for (actions, balance, hp) in [(1, 5.5, 1000.), (2, 6., 1000.), (3, 0., 990.)] {
            s.max_actions = actions;
            let r = simulate(&s, 42).unwrap();
            let hero = state(&r, UnitId(0));
            close(hero.energy, capacity);
            assert_eq!(hero.ultimate_resource, Some(balance));
            close(state(&r, UnitId(2)).hp, hp);
        }
    }
}

#[test]
fn fixed_energy_skips_regeneration_bonus_and_regular_energy_uses_recipient_rate() {
    let mut s = with_ultimate(3.5, vec![reward(10.0), charge(num(0.5))]);
    s.allies[0].actions[0].energy_gain = 20.0;
    boost_hero_regeneration(&mut s);
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::RegenerateEnergy {
            amount: num(10.0),
            target: Target::AllAllies,
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 55.0);
    assert_eq!(state(&r, UnitId(0)).ultimate_resource, Some(4.));
    close(state(&r, UnitId(1)).energy, 10.0);
}

#[test]
fn dynamic_hit_energy_uses_each_recipient_rate_and_counts_the_caster_once_per_segment() {
    use battle_core::{
        elements::{DamageElement, Element},
        expression::TargetHealthField,
        variables::VariableDefinition,
    };

    let mut s = scene(vec![]);
    boost_hero_regeneration(&mut s);
    s.allies[0].initial_energy = 90.;
    s.allies[1].stats.max_hp = 1600.;
    s.allies[1].initial_hp = 1600.;
    let caster = UnitId(2);
    let weight = VariableDefinition {
        name: "weight",
        initial: 0.25,
    }
    .bind(&mut s.mechanics.variables_for(caster))
    .unwrap();
    let weighted = |base: E| E::Multiply {
        left: base.into(),
        right: weight.read().into(),
    };
    let target = Target::ContextTarget;
    let hit = Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![
            Effect::FormulaDamage {
                target,
                scale: Scale::Attack,
                ratio: num(0.),
                flat: weighted(E::Multiply {
                    left: E::TargetHealth {
                        target,
                        field: TargetHealthField::MaxHp,
                    }
                    .into(),
                    right: num(0.125).into(),
                }),
                element: DamageElement::Fixed {
                    element: Element::Fire,
                },
                attack_type: AttackType::Direct,
                final_formula: FinalFormulaType::ByBaseDamage,
                can_crit: false,
                nonlethal: false,
            },
            Effect::RegenerateEnergy {
                target,
                amount: weighted(num(8.)),
            },
        ],
    };
    // 合成动作另给施放者分段回能，每段只结算一次。
    let caster_gain = Effect::RegenerateEnergy {
        target: Target::ActionCaster,
        amount: weighted(num(4.)),
    };
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 200.;
    enemy.actions = vec![action(
        "split",
        vec![
            hit.clone(),
            caster_gain.clone(),
            weight.set(num(0.75)),
            hit,
            caster_gain,
        ],
    )];

    let snapshot = |key: &str, value| Effect::SetDynamicValue {
        target: Target::SelfUnit,
        key: key.into(),
        value,
    };
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..hook(
            caster,
            BattleEvent::EnergyChanged,
            vec![
                super::when(
                    EventFlag::SourceIsSelf,
                    record("request", EventValue::RequestedEnergy),
                ),
                snapshot(
                    "caster_energy",
                    E::TargetEnergy {
                        target: Target::SelfUnit,
                    },
                ),
                snapshot(
                    "recipient_hp",
                    E::TargetHealth {
                        target: Target::EventTarget,
                        field: TargetHealthField::Hp,
                    },
                ),
                record("delta", EventValue::EnergyDelta),
                record("overflow", EventValue::EnergyOverflowAmount),
            ],
        )
    });
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    let ally = state(&r, UnitId(1));
    let attacker = state(&r, caster);
    close(hero.hp, 875.);
    close(ally.hp, 1400.);
    close(hero.energy, 100.);
    close(ally.energy, 8.);
    close(attacker.energy, 4.);
    let last = &attacker.dynamic_values;
    // 首击入账 3 点，第二击请求 9 点，剩余容量为 7 点。
    close(last[&"request".into()], 9.);
    close(last[&"delta".into()], 7.);
    close(last[&"overflow".into()], 2.);
    // 第二击已扣血，施放者此时只拿到第一段的回能。
    close(last[&"recipient_hp".into()], 875.);
    close(last[&"caster_energy".into()], 1.);
}

#[test]
fn tagged_energy_uses_each_recipients_cap_and_separates_actual_gain_from_overflow() {
    let target = Target::ContextTarget;
    let fraction = |value| E::Multiply {
        left: Box::new(E::TargetMaxEnergy { target }),
        right: Box::new(num(value)),
    };
    let mut s = scene(vec![Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects: vec![
            Effect::DynamicEnergy {
                target,
                amount: E::Subtract {
                    left: Box::new(fraction(0.5)),
                    right: Box::new(E::TargetEnergy { target }),
                },
            },
            Effect::TaggedEnergy {
                amount: fraction(0.75),
                target,
                tag: 42,
            },
        ],
    }]);
    boost_hero_regeneration(&mut s);
    for (id, cap, initial) in [(0, 80., 78.), (1, 160., 10.)] {
        s.allies[id].max_energy = cap;
        s.allies[id].initial_energy = initial;
        let owner = s.allies[id].id;
        for (event, key, field) in [
            (
                BattleEvent::EnergyChanged,
                "request",
                EventValue::RequestedEnergy,
            ),
            (
                BattleEvent::EnergyGained,
                "actual",
                EventValue::ResourceAmount,
            ),
            (
                BattleEvent::EnergyOverflow,
                "excess",
                EventValue::ResourceAmount,
            ),
        ] {
            s.mechanics.triggers.push(Trigger {
                subject: Some(owner.into()),
                ..hook(
                    owner,
                    event,
                    vec![super::when(EventFlag::EnergyTag(42), record(key, field))],
                )
            });
        }
    }
    let result = simulate(&s, 42).unwrap();
    for (id, cap, request, actual, excess) in [
        (UnitId(0), 80., 60., 40., 20.),
        (UnitId(1), 160., 120., 80., 40.),
    ] {
        let unit = state(&result, id);
        close(unit.energy, cap);
        close(unit.dynamic_values[&"request".into()], request);
        close(unit.dynamic_values[&"actual".into()], actual);
        close(unit.dynamic_values[&"excess".into()], excess);
    }
}

#[test]
fn tagged_energy_keeps_the_outer_request_when_a_full_recipient_triggers_another_gain() {
    let mut s = scene(vec![Effect::TaggedEnergy {
        target: Target::SelfUnit,
        amount: num(6.),
        tag: 0,
    }]);
    s.allies[0].initial_energy = 100.;
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::EnergyChanged,
        vec![
            super::when(EventFlag::EnergyTag(0), reward(7.)),
            super::when(
                EventFlag::EnergyTag(0),
                record("outer", EventValue::RequestedEnergy),
            ),
            super::when(
                EventFlag::EnergyTag(0),
                record("applied", EventValue::ResourceAmount),
            ),
        ],
    ));
    let result = simulate(&s, 42).unwrap();
    let helper = state(&result, UnitId(1));
    close(helper.energy, 7.);
    close(helper.dynamic_values[&"outer".into()], 6.);
    close(helper.dynamic_values[&"applied".into()], 0.);
}

#[test]
fn tagged_energy_can_trigger_a_dedicated_balance_without_crediting_ordinary_energy() {
    let mut s = with_ultimate(0., vec![reward(0.)]);
    s.allies[0].max_energy = 0.;
    s.allies[0].initial_hp = 500.;
    let grant = |tag, value| Effect::TaggedEnergy {
        target: Target::AllyLowestHp,
        amount: num(value),
        tag,
    };
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![
            grant(42, 0.),
            grant(42, 16.),
            grant(7, 16.),
            grant(42, -10.),
        ],
    ));
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::EnergyChanged,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::EventSourceIsTeammate,
                    Condition::EventResourceInTeam,
                    Condition::EventFlag {
                        flag: EventFlag::TargetIsSelf,
                    },
                    Condition::EventFlag {
                        flag: EventFlag::EnergyTag(42),
                    },
                    Condition::Compare {
                        left: E::Event {
                            field: EventValue::RequestedEnergy,
                        },
                        comparison: Comparison::GreaterEqual,
                        right: num(0.),
                    },
                ],
            },
            then_effects: vec![charge(num(1.))],
            else_effects: vec![],
        }],
    ));
    for event in [
        BattleEvent::EnergyGained,
        BattleEvent::EnergySpent,
        BattleEvent::EnergyOverflow,
    ] {
        s.mechanics
            .triggers
            .push(hook(UnitId(0), event, vec![charge(num(1.))]));
    }
    let result = simulate(&s, 42).unwrap();
    let hero = state(&result, UnitId(0));
    close(hero.energy, 0.);
    assert_eq!(hero.ultimate_resource, Some(2.));
}

#[test]
fn tagged_energy_preserves_a_signed_drain_and_excludes_ordinary_costs_and_gains() {
    let mut s = scene(vec![Effect::TaggedEnergy {
        amount: num(-30.),
        target: Target::SelfUnit,
        tag: 3,
    }]);
    s.allies[0].initial_energy = 13.;
    s.allies[0].actions[0].energy_cost = 10.;
    s.allies[0].actions[0].energy_gain = 8.;
    boost_hero_regeneration(&mut s);
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::EnergySpent,
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::EnergyTag(3),
            },
            then_effects: vec![
                record("drain", EventValue::RequestedEnergy),
                record("spent", EventValue::ResourceAmount),
            ],
            else_effects: vec![record("cost", EventValue::RequestedEnergy)],
        }],
    ));
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::EnergyGained,
        vec![
            record("gain", EventValue::RequestedEnergy),
            super::when(EventFlag::EnergyTag(3), reward(1.)),
        ],
    ));
    let result = simulate(&s, 42).unwrap();
    let helper = state(&result, UnitId(1));
    close(helper.energy, 0.);
    close(helper.dynamic_values[&"drain".into()], -30.);
    close(helper.dynamic_values[&"spent".into()], 3.);
    close(helper.dynamic_values[&"cost".into()], -10.);
    close(helper.dynamic_values[&"gain".into()], 12.);
    close(state(&result, UnitId(0)).energy, 12.);
}

#[test]
fn requested_energy_rejects_skill_point_events() {
    let mut s = scene(vec![points(1.)]);
    s.ally_skill_points.initial = 0;
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::SkillPointsGained,
        vec![record("request", EventValue::RequestedEnergy)],
    ));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("requested energy requires an energy event"));
}

#[test]
fn caps_report_only_actual_amounts_and_do_not_spend_opposing_points() {
    let mut s = scene(vec![
        points(-9.0),
        points(-1.0),
        points(12.0),
        points(1.0),
        reward(50.0),
        reward(10.0),
    ]);
    s.ally_skill_points.initial = 3;
    s.enemy_skill_points.initial = 2;
    s.allies[0].initial_energy = 93.0;
    s.mechanics.triggers = vec![
        hook(
            UnitId(1),
            BattleEvent::SkillPointsSpent,
            vec![record("paid", EventValue::ResourceAmount), reward(1.0)],
        ),
        hook(
            UnitId(1),
            BattleEvent::SkillPointsGained,
            vec![record("gained", EventValue::ResourceAmount), reward(1.0)],
        ),
        Trigger {
            subject: Some(UnitId(0).into()),
            ..hook(
                UnitId(1),
                BattleEvent::EnergyGained,
                vec![record("energy", EventValue::ResourceAmount), reward(1.0)],
            )
        },
    ];
    let r = simulate(&s, 42).unwrap();
    let helper = state(&r, UnitId(1));
    close(helper.energy, 3.0);
    close(helper.dynamic_values[&"paid".into()], 3.0);
    close(helper.dynamic_values[&"gained".into()], 5.0);
    close(helper.dynamic_values[&"energy".into()], 7.0);
    assert_eq!((r.ally_skill_points, r.enemy_skill_points), (5, 2));
}

#[test]
fn ordinary_and_prepaid_actions_each_report_payment_once() {
    for inserted in [false, true] {
        let mut s = scene(vec![reward(0.0)]);
        s.ally_skill_points.initial = 3;
        s.allies[0].initial_energy = 30.0;
        let paid = Action {
            kind: if inserted {
                ActionKind::Ultimate
            } else {
                ActionKind::Basic
            },
            sp_cost: 2,
            sp_gain: 1,
            energy_cost: 30.0,
            ..action("paid", vec![reward(0.0)])
        };
        if inserted {
            s.allies[0].actions.push(paid);
            s.mechanics.triggers.push(hook(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::Ultimate,
                    action: Some("paid".into()),
                    target: Target::SelfUnit,
                }],
            ));
        } else {
            s.allies[0].actions = vec![paid];
        }
        for (event, key) in [
            (BattleEvent::SkillPointsSpent, "sp"),
            (BattleEvent::EnergySpent, "energy"),
            (BattleEvent::SkillPointsGained, "gain"),
        ] {
            s.mechanics.triggers.push(hook(
                UnitId(1),
                event,
                vec![record(key, EventValue::ResourceAmount), reward(1.0)],
            ));
        }
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, UnitId(1));
        close(u.energy, 3.0);
        close(u.dynamic_values[&"sp".into()], 2.0);
        close(u.dynamic_values[&"energy".into()], 30.0);
        close(u.dynamic_values[&"gain".into()], 1.0);
        assert_eq!(r.ally_skill_points, 2);
        close(r.elapsed_av, if inserted { 0.0 } else { 100.0 });
    }
}

#[test]
fn elapsed_recharge_ignores_revival_penalty_and_boundary_rechecks() {
    let mut s = scene(vec![damage(1500.0, Target::AllEnemies)]);
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 25.0,
    });
    s.allies[0].max_energy = 1000.0;
    s.max_actions = 2;
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::TimeAdvanced,
        vec![Effect::DynamicEnergy {
            amount: E::Multiply {
                left: Box::new(E::Event {
                    field: EventValue::ElapsedAv,
                }),
                right: Box::new(num(2.0)),
            },
            target: Target::SelfUnit,
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 200.0);
    close(r.penalty_av, 25.0);
    close(state(&r, UnitId(0)).energy, 400.0);
}

#[test]
fn reserve_refill_debits_before_requesting_each_skill_point() {
    let owner = UnitId(0);
    for (on_debit, remaining) in [(true, 0.), (false, 1.)] {
        let mut s = scene(vec![]);
        // 首次行动后继续到回合结束，在下一次行动前停止。
        s.max_actions = 2;
        s.max_av = 150.;
        s.ally_skill_points.initial = 4;
        s.mechanics
            .dynamic_values
            .insert(owner, [("bank".into(), 1.)].into());
        s.mechanics.register_trigger(hook(
            owner,
            BattleEvent::TurnEnd,
            vec![Effect::RefillSkillPoints {
                reserve: "bank".into(),
            }],
        ));
        let credit = vec![Effect::RecoverSkillPoints {
            amount: 1,
            reserve: "bank".into(),
            cap: 5,
        }];
        // 扣储备时仍有一个空位。等到实得通知时，额外恢复的点数才会存入储备。
        let mut trigger = if on_debit {
            Trigger::on_dynamic_value_change(owner, "bank", credit)
        } else {
            hook(owner, BattleEvent::SkillPointsGained, credit)
        };
        trigger.uses = 1;
        s.mechanics.register_trigger(trigger);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 5);
        close(state(&r, owner).dynamic_values[&"bank".into()], remaining);
    }
}

#[test]
fn fractional_skill_points_are_invalid() {
    assert!(simulate(&scene(vec![points(0.5)]), 42)
        .unwrap_err()
        .contains("integer"));
}

#[test]
fn release_threshold_and_actual_payment_can_differ() {
    let mut s = scene(vec![]);
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        ..action("burst", vec![damage(1., Target::AbilityTarget)])
    });
    s.mechanics.resources.insert(
        UnitId(0),
        ResourceDefinition {
            initial: 8.,
            maximum: 12.,
            promoted_maximum: None,
            threshold: 9.,
            cost: Some(3.),
            dynamic_key: None,
        },
    );
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).ultimate_resource.unwrap(), 8.);
    s.mechanics.resources.get_mut(&UnitId(0)).unwrap().initial = 10.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).ultimate_resource.unwrap(), 7.);
    for cost in [0., -1., 10., f64::NAN] {
        s.mechanics.resources.get_mut(&UnitId(0)).unwrap().cost = Some(cost);
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn resource_maps_preserve_thresholds_and_reject_duplicate_owners() {
    use battle_core::diagnostics::ScenarioFile;
    use serde_json::json;
    let mut input = serde_json::to_value(scene(vec![])).unwrap();
    input["mechanics"]["resources"] = json!({
        "0": {"initial":1.5,"maximum":12,"threshold":6,"cost":6},
        "1": {"initial":0,"maximum":10,"threshold":8,"cost":3}
    });
    let bytes = serde_json::to_vec(&input).unwrap();
    let decoded: Scenario = serde_json::from_slice(&bytes).unwrap();
    let file = ScenarioFile::from_slice(&bytes).unwrap();
    for game in [&decoded, &file.battle] {
        let rules = &game.mechanics.resources;
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[&UnitId(0)].initial, 1.5);
        assert_eq!(rules[&UnitId(0)].threshold, 6.);
        assert_eq!(rules[&UnitId(0)].cost, Some(6.));
        assert_eq!(rules[&UnitId(1)].threshold, 8.);
        assert_eq!(rules[&UnitId(1)].cost, Some(3.));
    }

    input["mechanics"]["ultimate_resources"] =
        json!({"other":{"initial":1.,"maximum":6.,"cost":6.}});
    let removed = serde_json::to_vec(&input).unwrap();
    assert!(serde_json::from_slice::<Scenario>(&removed).is_err());
    assert!(ScenarioFile::from_slice(&removed).is_err());

    let duplicate = br#"{"mechanics":{"resources":{
        "1":{"initial":0,"maximum":10,"threshold":8,"cost":3},
        "1":{"initial":0,"maximum":5,"threshold":2,"cost":2}
    }}}"#;
    let expected = r#"duplicate scenario key "1""#;
    assert!(serde_json::from_slice::<Scenario>(duplicate)
        .unwrap_err()
        .to_string()
        .contains(expected));
    assert!(ScenarioFile::from_slice(duplicate)
        .unwrap_err()
        .contains(expected));
}

#[test]
fn dynamic_value_change_filters_holder_and_key_after_first_assignment() {
    let write = |key: &str, value| Effect::SetDynamicValue {
        key: key.into(),
        value: num(value),
        target: Target::AllAllies,
    };
    let mut s = scene(vec![
        write("meter", 3.),
        write("other", 1.),
        write("meter", 3.),
        write("other", 2.),
        write("meter", 7.),
    ]);
    let holder = UnitId(1);
    let effects = vec![
        Effect::Energy {
            target: Target::EventSource,
            amount: 1.,
        },
        Effect::DynamicEnergy {
            target: Target::EventTarget,
            amount: E::Variable {
                key: "meter".into(),
            },
        },
        record("delta", EventValue::DynamicValueDelta),
    ];
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(holder, "meter", effects));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 1.);
    close(state(&r, holder).energy, 7.);
    close(state(&r, holder).dynamic_values[&"delta".into()], 4.);
}

#[test]
fn dynamic_value_change_keeps_clamped_snapshots_across_nested_writes() {
    use EventValue::{DynamicValueAfter, DynamicValueBefore, DynamicValueDelta};
    let owner = UnitId(0);
    let key = VariableKey::new(0, "charge");
    let mut s = with_ultimate(0., vec![key.set(num(20.))]);
    s.mechanics.register_variable_key(owner, key).unwrap();
    s.mechanics
        .dynamic_values
        .insert(owner, [(key.into(), 4.)].into());
    let balance = s.mechanics.resources.get_mut(&owner).unwrap();
    balance.cost = None;
    balance.dynamic_key = Some(key.into());
    let listen = |effects| Trigger::on_dynamic_value_change(owner, key, effects);
    s.mechanics.register_trigger(listen(vec![
        reward(1.),
        record("last_delta", DynamicValueDelta),
    ]));
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..listen(vec![
            charge(num(1.)), // 已到上限。
            charge(num(-20.)),
            record("before", DynamicValueBefore),
            record("after", DynamicValueAfter),
            record("delta", DynamicValueDelta),
        ])
    });
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, owner);
    close(hero.energy, 2.);
    assert_eq!(hero.ultimate_resource, Some(0.));
    let values = &hero.dynamic_values;
    close(values[&"last_delta".into()], -12.);
    close(values[&"before".into()], 4.);
    close(values[&"after".into()], 12.);
    close(values[&"delta".into()], 8.);
}

#[test]
fn dynamic_value_change_detects_entry_and_exit_with_explicit_endpoints() {
    use EventValue::{DynamicValueAfter, DynamicValueBefore};
    let bound = |field, comparison, value| Condition::Compare {
        left: E::Event { field },
        comparison,
        right: num(value),
    };
    let inside = |field| Condition::All {
        conditions: vec![
            bound(field, Comparison::GreaterEqual, 2.),
            bound(field, Comparison::Less, 4.),
        ],
    };
    let crossing = |outside, within, amount| Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::Not {
                    condition: inside(outside).into(),
                },
                inside(within),
            ],
        },
        then_effects: vec![reward(amount)],
        else_effects: vec![],
    };
    let owner = UnitId(0);
    for (old, new, expected) in [(0., 2., 1.), (2., 3., 0.), (3., 4., 10.), (4., 1., 0.)] {
        let mut s = scene(vec![Effect::SetDynamicValue {
            key: "level".into(),
            target: Target::SelfUnit,
            value: num(new),
        }]);
        s.mechanics
            .dynamic_values
            .insert(owner, [("level".into(), old)].into());
        let effects = vec![
            crossing(DynamicValueBefore, DynamicValueAfter, 1.),
            crossing(DynamicValueAfter, DynamicValueBefore, 10.),
        ];
        s.mechanics
            .register_trigger(Trigger::on_dynamic_value_change(owner, "level", effects));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, owner).energy, expected);
    }
}

#[test]
fn dynamic_value_change_fields_require_a_matching_event() {
    for field in [
        EventValue::DynamicValueBefore,
        EventValue::DynamicValueAfter,
        EventValue::DynamicValueDelta,
    ] {
        let s = scene(vec![record("snapshot", field)]);
        assert_eq!(
            simulate(&s, 42).unwrap_err(),
            "event value requires dynamic value change"
        );
    }
}

#[test]
fn both_sides_observe_shared_punchlines_even_without_a_moment_axis() {
    let mut s = scene(vec![
        Effect::GainPunchlines { amount: 7. },
        Effect::GainPunchlines { amount: 0. },
    ]);
    let enemy = UnitId(2);
    s.mechanics.register_trigger(hook(
        enemy,
        BattleEvent::BattleStart,
        vec![Effect::GainPunchlines { amount: 13. }],
    ));
    for owner in [UnitId(0), enemy] {
        s.mechanics.register_trigger(hook(
            owner,
            BattleEvent::PunchlinesGained,
            vec![
                reward(1.),
                record("delta", EventValue::ResourceAmount),
                record("total", EventValue::PunchlineTotal),
            ],
        ));
    }
    s.mechanics.register_trigger(hook(
        UnitId(1),
        BattleEvent::PunchlinesGained,
        vec![Effect::DynamicEnergy {
            target: Target::EventSource,
            amount: E::Event {
                field: EventValue::ResourceAmount,
            },
        }],
    ));
    let r = simulate(&s, 1).unwrap();
    for (id, energy) in [(UnitId(0), 9.), (enemy, 15.)] {
        let u = state(&r, id);
        close(u.energy, energy);
        close(u.dynamic_values[&"delta".into()], 7.);
        close(u.dynamic_values[&"total".into()], 20.);
    }
}
#[test]
fn nested_punchlines_keep_the_outer_total() {
    let mut s = scene(vec![Effect::GainPunchlines { amount: 3. }]);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..hook(
            UnitId(2),
            BattleEvent::PunchlinesGained,
            vec![
                Effect::GainPunchlines { amount: 2. },
                record("outer", EventValue::PunchlineTotal),
            ],
        )
    });
    s.mechanics.register_trigger(hook(
        UnitId(1),
        BattleEvent::PunchlinesGained,
        vec![Effect::DynamicEnergy {
            target: Target::SelfUnit,
            amount: E::Event {
                field: EventValue::PunchlineTotal,
            },
        }],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).dynamic_values[&"outer".into()], 3.);
    close(state(&r, UnitId(1)).energy, 8.);
}

#[test]
fn spending_punchlines_records_whole_points_and_refunds_through_the_shared_event() {
    for (initial, taken, total) in [(0., 0., 1.), (2.5, 2., 5.5), (5., 3., 9.)] {
        let mut s = scene(vec![
            Effect::GainPunchlines { amount: initial },
            Effect::SpendPunchlines {
                amount: 3,
                result: "paid".into(),
            },
            Effect::GainDynamicPunchlines {
                amount: E::Multiply {
                    left: num(2.).into(),
                    right: E::Variable { key: "paid".into() }.into(),
                },
            },
            Effect::GainPunchlines { amount: 1. },
        ]);
        s.mechanics.register_trigger(hook(
            UnitId(2),
            BattleEvent::PunchlinesGained,
            vec![reward(1.), record("total", EventValue::PunchlineTotal)],
        ));
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(0)).dynamic_values[&"paid".into()], taken);
        let listener = state(&r, UnitId(2));
        close(listener.energy, if taken > 0. { 3. } else { 1. });
        close(listener.dynamic_values[&"total".into()], total);
    }
}
#[test]
fn spending_from_an_empty_pool_overwrites_a_previous_result() {
    let spend = Effect::SpendPunchlines {
        amount: 1,
        result: "paid".into(),
    };
    let s = scene(vec![
        Effect::GainPunchlines { amount: 1. },
        spend.clone(),
        spend,
    ]);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).dynamic_values[&"paid".into()], 0.);
}

#[test]
fn opposing_points_keep_the_source_and_report_the_affected_team_and_actual_amount() {
    let actor = UnitId(2);
    for (initial, change, after, actual) in [
        (3, 2., 5, 2.),
        (4, 2., 5, 1.),
        (5, 2., 5, 0.),
        (3, -1., 2, 1.),
        (0, -1., 0, 0.),
    ] {
        let mut s = scene(vec![reward(0.)]);
        s.ally_skill_points.initial = initial;
        s.enemy_skill_points.initial = 2;
        let enemy = &mut s.waves[0][0];
        enemy.stats.speed = 200.;
        enemy.actions = vec![action(
            "change",
            vec![
                Effect::TeamSkillPoints {
                    side: TargetSide::Opposing,
                    amount: num(change),
                },
                Effect::Conditional {
                    condition: Condition::TurnRosterSpentAtLeast { amount: 1 },
                    then_effects: vec![reward(10.)],
                    else_effects: vec![],
                },
            ],
        )];
        let event = if change > 0. {
            BattleEvent::SkillPointsGained
        } else {
            BattleEvent::SkillPointsSpent
        };
        s.mechanics.triggers = vec![
            Trigger {
                subject: Some(actor.into()),
                ..hook(
                    UnitId(0),
                    event,
                    vec![Effect::Conditional {
                        condition: Condition::EventResourceInTeam,
                        then_effects: vec![
                            Effect::DynamicEnergy {
                                target: Target::EventSource,
                                amount: E::Event {
                                    field: EventValue::ResourceAmount,
                                },
                            },
                            reward(1.),
                        ],
                        else_effects: vec![],
                    }],
                )
            },
            hook(
                actor,
                event,
                vec![Effect::Conditional {
                    condition: Condition::EventResourceInTeam,
                    then_effects: vec![reward(20.)],
                    else_effects: vec![],
                }],
            ),
            hook(
                UnitId(1),
                BattleEvent::SkillPointsRestored,
                vec![record("requested", EventValue::ResourceAmount)],
            ),
        ];
        let r = simulate(&s, 42).unwrap();
        assert_eq!((r.ally_skill_points, r.enemy_skill_points), (after, 2));
        close(state(&r, actor).energy, actual);
        close(state(&r, UnitId(0)).energy, f64::from(actual > 0.));
        let saved = &state(&r, UnitId(1)).dynamic_values;
        assert_eq!(
            saved.get(&"requested".into()).copied(),
            (change > 0.).then_some(change)
        );
    }
}

#[test]
fn draining_the_other_side_cannot_pay_for_a_roster_spend_condition() {
    for (side, points, energy) in [
        (TargetSide::Friendly, (2, 2), 1.),
        (TargetSide::Opposing, (3, 1), 0.),
    ] {
        let mut s = scene(vec![
            Effect::TeamSkillPoints {
                side,
                amount: num(-1.),
            },
            Effect::Conditional {
                condition: Condition::TurnRosterSpentAtLeast { amount: 1 },
                then_effects: vec![reward(1.)],
                else_effects: vec![],
            },
        ]);
        s.ally_skill_points.initial = 3;
        s.enemy_skill_points.initial = 2;
        let r = simulate(&s, 42).unwrap();
        assert_eq!((r.ally_skill_points, r.enemy_skill_points), points);
        close(state(&r, UnitId(0)).energy, energy);
    }
}

#[test]
fn energy_change_distinguishes_requests_actual_deltas_and_upper_overflow() {
    for (initial, requested, delta, overflow) in [
        (90., 25., 10., 15.),
        (100., 8., 0., 8.),
        (5., -25., -5., 0.),
        (0., -1., 0., 0.),
        (4., 0., 0., 0.),
    ] {
        let mut s = scene(vec![Effect::TaggedEnergy {
            amount: num(requested),
            target: Target::SelfUnit,
            tag: 3,
        }]);
        s.allies[0].initial_energy = initial;
        s.mechanics.triggers.push(hook(
            UnitId(1),
            BattleEvent::EnergyChanged,
            vec![
                record("requested", EventValue::RequestedEnergy),
                record("delta", EventValue::EnergyDelta),
                record("overflow", EventValue::EnergyOverflowAmount),
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        let values = &state(&r, UnitId(1)).dynamic_values;
        close(values[&"requested".into()], requested);
        close(values[&"delta".into()], delta);
        close(values[&"overflow".into()], overflow);
        close(state(&r, UnitId(0)).energy, initial + delta);
    }
}
