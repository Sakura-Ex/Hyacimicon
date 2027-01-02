//! 状态变量按持有者、来源和当前实例隔离。
use crate::common::{close, scenario, state, unit};
use battle_core::{
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression::{self, Constant},
    model::{Target::*, *},
    modifiers::{ModifierDefinition, StackMode},
};

const HERO: UnitId = UnitId(0);

fn scene(stack_mode: StackMode) -> Scenario {
    let mut s = scenario(vec![unit(HERO, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.mechanics.modifier_definitions.insert(
        "mark".into(),
        ModifierDefinition {
            stack_mode,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    s
}

fn mark(target: Target) -> Effect {
    Effect::AddModifier {
        target,
        id: "mark".into(),
        stacks: Constant { value: 1. },
    }
}

fn count(holder: Target) -> ModifierVariable {
    ModifierVariable {
        id: "mark".into(),
        key: "count".into(),
        source: SelfUnit,
        holder,
    }
}

fn gain(amount: Expression) -> Effect {
    Effect::DynamicEnergy {
        amount,
        target: SelfUnit,
    }
}

#[test]
fn copy_between_holders_selects_the_bound_source_and_leaves_unit_values_alone() {
    let mut s = scene(StackMode::AddBySource);
    s.waves[0].push(unit(UnitId(2), 1.));
    let each_enemy = |effects| Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects,
    };
    let outgoing = count(ContextTarget);
    for (source, value) in [(UnitId(1), 3.), (UnitId(2), 8.)] {
        s.mechanics.register_trigger(Trigger::new(
            source,
            BattleEvent::BattleStart,
            vec![each_enemy(vec![
                mark(ContextTarget),
                outgoing.set(Constant { value }),
            ])],
        ));
    }

    let incoming = ModifierVariable {
        source: ContextTarget,
        ..count(SelfUnit)
    };
    s.mechanics
        .dynamic_values
        .insert(HERO, [(incoming.key.clone(), 17.)].into());
    s.allies[0].actions[0].effects = vec![
        mark(AllEnemies),
        each_enemy(vec![
            outgoing.set(incoming.read()),
            incoming.set(Constant { value: 0. }),
        ]),
        each_enemy(vec![Effect::DynamicEnergy {
            amount: outgoing.read(),
            target: ContextTarget,
        }]),
    ];
    let result = simulate(&s, 3).unwrap();
    close(state(&result, HERO).dynamic_values[&incoming.key], 17.);
    for (id, expected) in [(UnitId(1), 3.), (UnitId(2), 8.)] {
        close(state(&result, id).energy, expected);
        assert!(state(&result, id).dynamic_values.is_empty());
    }
}

#[test]
fn fork_preserves_zero_and_full_stack_refresh_but_reapplication_starts_empty() {
    let mut s = scene(StackMode::AddBySource);
    let counter = count(SelfUnit);
    let step = ModifierVariable {
        key: "step".into(),
        ..count(SelfUnit)
    };
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BattleStart,
        vec![
            mark(SelfUnit),
            counter.set(Constant { value: 0. }),
            step.set(Constant { value: 2. }),
        ],
    ));
    s.allies[0].actions[0].effects = vec![
        mark(SelfUnit),
        counter.set(Expression::Add {
            left: Box::new(counter.read_or(10.)),
            right: Box::new(step.read()),
        }),
        gain(counter.read()),
        Effect::RemoveModifier {
            id: "mark".into(),
            from_any_source: false,
            target: SelfUnit,
        },
        mark(SelfUnit),
        gain(counter.read_or(5.)),
    ];
    let mut root = BattleSession::new(&s, 5).unwrap();
    assert!(matches!(root.advance().unwrap(), BattleStep::Decision(_)));
    for branch in [root.fork().unwrap(), root] {
        let result = branch
            .run_with_choices(&mut || false, &mut |_, legal| legal.first().cloned())
            .unwrap();
        close(state(&result, HERO).energy, 7.);
    }
}

#[test]
fn only_a_unique_instance_can_be_read_or_written() {
    let counter = count(SelfUnit);
    let mut s = scene(StackMode::Independent);
    s.allies[0].actions[0].effects = vec![
        mark(SelfUnit),
        counter.set(Constant { value: 4. }),
        gain(counter.read()),
    ];
    close(state(&simulate(&s, 3).unwrap(), HERO).energy, 4.);
    for (copies, reason) in [(0, "missing"), (2, "ambiguous")] {
        for effect in [
            gain(counter.read_or(0.)),
            counter.set(Constant { value: 1. }),
        ] {
            let mut effects = vec![mark(SelfUnit); copies];
            effects.push(effect);
            s.allies[0].actions[0].effects = effects;
            assert_eq!(
                simulate(&s, 3).unwrap_err(),
                format!("{reason} modifier mark from 0 on 0")
            );
        }
    }
}

#[test]
fn replacement_requires_a_fresh_value_for_a_valid_key() {
    let counter = count(SelfUnit);
    let mut s = scene(StackMode::ReplaceBySource);
    s.allies[0].actions[0].effects = vec![
        mark(SelfUnit),
        counter.set(Constant { value: 4. }),
        mark(SelfUnit),
        gain(counter.read()),
    ];
    assert_eq!(
        simulate(&s, 3).unwrap_err(),
        format!("missing modifier variable {} on mark", counter.key)
    );
    let blank = ModifierVariable {
        key: " ".into(),
        ..counter
    };
    for effect in [gain(blank.read_or(0.)), blank.set(Constant { value: 1. })] {
        s.allies[0].actions[0].effects = vec![mark(SelfUnit), effect];
        assert_eq!(
            simulate(&s, 3).unwrap_err(),
            "empty modifier variable key on mark"
        );
    }
}

#[test]
fn update_only_skips_missing_keys_but_accepts_zero_on_the_selected_instance() {
    let mut s = scene(StackMode::AddBySource);
    let holder = UnitId(1);
    let counter = count(ContextTarget);
    s.mechanics
        .dynamic_values
        .insert(HERO, [("step".into(), 3.)].into());
    s.mechanics
        .dynamic_values
        .insert(holder, [(counter.key.clone(), 9.)].into());
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            holder,
            "count",
            vec![gain(Constant { value: 1. })],
        ));
    s.allies[0].actions[0].effects = vec![Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![
            mark(ContextTarget),
            // 缺键时连右侧的严格读取也跳过，单位同名变量不参与判断。
            counter.set_if_defined(counter.read()),
            gain(counter.read_or(7.)),
            counter.set(Constant { value: 0. }),
            counter.set_if_defined(Expression::Add {
                left: counter.read().into(),
                right: Expression::Variable { key: "step".into() }.into(),
            }),
            gain(counter.read()),
            counter.set_if_defined(Constant { value: 2. }),
            gain(counter.read()),
        ],
    }];
    let result = simulate(&s, 3).unwrap();
    close(state(&result, HERO).energy, 12.);
    close(state(&result, holder).dynamic_values[&counter.key], 9.);
    close(state(&result, holder).energy, 0.);
}

#[test]
fn a_change_listener_can_copy_the_new_total_into_another_instance_key() {
    let mut s = scene(StackMode::AddBySource);
    let counter = count(SelfUnit);
    let mirror = ModifierVariable {
        key: "copy".into(),
        ..counter.clone()
    };
    let add = counter.set(Expression::Add {
        left: counter.read_or(0.).into(),
        right: Constant { value: 2. }.into(),
    });
    let copy = |value| Effect::SetDynamicValue {
        target: SelfUnit,
        key: mirror.key.clone(),
        value,
    };
    let current = Expression::Variable {
        key: mirror.key.clone(),
    };
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            HERO,
            "copy",
            vec![mirror.set(current)],
        ));
    s.allies[0].actions[0].effects = vec![
        mark(SelfUnit),
        copy(Constant { value: 0. }),
        add.clone(),
        copy(counter.read()),
        gain(mirror.read()),
        add,
        copy(counter.read()),
        gain(mirror.read()),
        counter.set_if_defined(Expression::Maximum {
            left: counter.read().into(),
            right: Constant { value: 3. }.into(),
        }),
        gain(counter.read()),
    ];
    let result = simulate(&s, 3).unwrap();
    close(state(&result, HERO).energy, 10.);
    close(state(&result, HERO).dynamic_values[&mirror.key], 4.);
}

#[test]
fn modifier_aggregation_uses_live_instances_and_their_individual_limits() {
    use battle_core::expression::ModifierAggregation::{MaxStackLimit, SumStacks};

    let mut s = scene(StackMode::Independent);
    let apply = |source, stacks, limit| Effect::ApplyModifier {
        id: "mark".into(),
        target: ContextTarget,
        stacks: Constant { value: stacks },
        options: Box::new(ModifierOptions {
            source: Some(source),
            max_stacks: Some(Constant { value: limit }),
            ..Default::default()
        }),
    };
    let read = |operation, source| Expression::ModifierAggregate {
        target: ContextTarget,
        id: "mark".into(),
        source,
        operation,
    };
    let save = |key: &str, value| Effect::SetDynamicValue {
        target: SelfUnit,
        key: key.into(),
        value,
    };
    let sum = read(SumStacks, None);
    let limit = read(MaxStackLimit, None);
    s.allies[0].actions[0].effects = vec![Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![
            save("empty", sum.clone()),
            apply(SelfUnit, 2., 5.),
            apply(SelfUnit, 6., 4.),
            save("limit", limit.clone()),
            apply(ContextTarget, 1., 9.),
            save(
                "scaled",
                Expression::Multiply {
                    left: sum.into(),
                    right: Expression::Variable {
                        key: "limit".into(),
                    }
                    .into(),
                },
            ),
            save("limit", limit),
            save("own", read(SumStacks, Some(SelfUnit))),
            save(
                "first",
                Expression::ModifierStacks {
                    id: "mark".into(),
                    target: ContextTarget,
                },
            ),
        ],
    }];
    let result = simulate(&s, 3).unwrap();
    let values = &state(&result, HERO).dynamic_values;
    for (key, expected) in [
        ("empty", 0.),
        ("scaled", 35.),
        ("limit", 9.),
        ("own", 6.),
        ("first", 2.),
    ] {
        close(values[&key.into()], expected);
    }
}

#[test]
fn missing_stack_limit_and_ambiguous_update_are_errors() {
    use battle_core::expression::ModifierAggregation::MaxStackLimit;

    let mut s = scene(StackMode::Independent);
    s.allies[0].actions[0].effects = vec![gain(Expression::ModifierAggregate {
        id: "mark".into(),
        target: SelfUnit,
        source: None,
        operation: MaxStackLimit,
    })];
    assert_eq!(
        simulate(&s, 3).unwrap_err(),
        "missing modifier mark for stack limit on 0"
    );
    for (copies, reason) in [(0, "missing"), (2, "ambiguous")] {
        let mut effects = vec![mark(SelfUnit); copies];
        effects.push(count(SelfUnit).set_if_defined(Constant { value: 1. }));
        s.allies[0].actions[0].effects = effects;
        assert_eq!(
            simulate(&s, 3).unwrap_err(),
            format!("{reason} modifier mark from 0 on 0")
        );
    }
}
