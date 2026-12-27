//! 验证持有者局部编号、变量键与回放名称之间的映射。
use crate::common::{action, scenario, state, unit};
use battle_core::model::UnitId;
use battle_core::{
    engine::simulate,
    model::{ResourceDefinition, Scenario},
};
use battle_core::{
    expression::Expression,
    model::{Effect, Target},
    variables::{ValueKey, VariableDefinition, VariableId, VariableRegistrar},
};

#[derive(Default)]
struct Registrar(Vec<(ValueKey, f64)>);

impl VariableRegistrar for Registrar {
    fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String> {
        let key = ValueKey::from(format!("scope.{name}"));
        if self.0.iter().any(|(k, _)| k == &key) {
            // 默认构建的键仅保存数字标识，装配错误直接引用传入的声明名。
            return Err(format!("scope.{name}"));
        }
        self.0.push((key, initial));
        Ok(VariableId::new((self.0.len() - 1) as u16))
    }
}

battle_core::variables! {
    Fields(enabled: bool) {
        count as "unit.count" = if enabled { 3. } else { 0. };
        turns as "remaining" = 1.;
    }
}

#[test]
fn variables_bind_scoped_names_and_reuse_them_for_reads_and_writes() {
    assert_eq!(Fields::NAMES, ["unit.count", "remaining"]);
    assert_eq!(Fields::definitions(false)[0].initial, 0.);
    let mut setup = Registrar::default();
    let vars = Fields::bind(&mut setup, true).unwrap();
    assert_eq!(
        setup.0,
        [
            ("scope.unit.count".into(), 3.),
            ("scope.remaining".into(), 1.)
        ]
    );
    let size = std::mem::size_of::<VariableId>();
    #[cfg(not(feature = "diagnostics"))]
    assert_eq!(size, 2);
    #[cfg(feature = "diagnostics")]
    assert!(size <= 16);
    assert_eq!(std::mem::size_of_val(&vars.count), size);
    assert_eq!(vars.count.id().index(), 0);
    assert_eq!(vars.turns.id().index(), 1);
    assert!(matches!(vars.count.read(), Expression::LocalVariable { id } if id == vars.count.id()));
    assert!(
        matches!(vars.count.set(vars.turns.read_or(7.)), Effect::SetLocalVariable {
        id, value: Expression::LocalVariableOrDefault { id: source, default: 7. }
    } if id == vars.count.id() && source == vars.turns.id())
    );
}

#[test]
fn scoped_binding_keeps_the_final_registered_name() {
    struct Scoped<'a>(&'a mut battle_core::model::Mechanics);

    impl VariableRegistrar for Scoped<'_> {
        fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String> {
            self.0
                .variables_for(UnitId(0))
                .variable(&format!("scope.{name}"), initial)
        }
    }

    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    let fields = Fields::bind(&mut Scoped(&mut s.mechanics), true).unwrap();
    s.allies[0].actions = vec![action("copy", vec![fields.turns.set(fields.count.read())])];
    let result = simulate(&s, 42).unwrap();
    let values = &state(&result, UnitId(0)).dynamic_values;
    assert_eq!(values[&"scope.remaining".into()], 3.);
}

#[test]
fn variables_reject_invalid_definitions_before_registering_them() {
    let mut setup = Registrar::default();
    for (name, initial) in [(" ", 1.), ("count", f64::NAN), ("count", f64::INFINITY)] {
        assert!((VariableDefinition { name, initial })
            .bind(&mut setup)
            .is_err());
    }
    assert!(setup.0.is_empty());
}

#[test]
fn variables_propagate_alias_collisions_to_the_install_transaction() {
    battle_core::variables! {
        Aliases {
            count = 1.;
            other as "count" = 2.;
        }
    }
    let mut setup = Registrar::default();
    assert!(matches!(Aliases::bind(&mut setup), Err(key) if key == "scope.count"));
    assert_eq!(setup.0, [("scope.count".into(), 1.)]);
}

fn num(value: f64) -> Expression {
    Expression::Constant { value }
}

fn sample() -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 2;
    for (i, &owner) in [UnitId(0), UnitId(1)].iter().enumerate() {
        let fields = Fields::bind(&mut s.mechanics.variables_for(owner), i == 0).unwrap();
        assert_eq!(fields.count.id().index(), 0);
        s.allies[i].actions = vec![action(
            "count",
            vec![
                fields.count.set(Expression::Add {
                    left: fields.count.read().into(),
                    right: fields.turns.read_or(100.).into(),
                }),
                Effect::SetDynamicValue {
                    key: "remaining".into(),
                    target: Target::SelfUnit,
                    value: fields.count.read(),
                },
                fields.count.set(Expression::Add {
                    left: fields.turns.read().into(),
                    right: num(10.).into(),
                }),
            ],
        )];
    }
    s
}

#[test]
fn local_ids_are_per_owner_and_keyed_access_uses_the_same_values() {
    let result = simulate(&sample(), 42).unwrap();
    for (owner, count, remaining) in [(UnitId(0), 14., 4.), (UnitId(1), 11., 1.)] {
        let values = &state(&result, owner).dynamic_values;
        assert_eq!(values[&"unit.count".into()], count);
        assert_eq!(values[&"remaining".into()], remaining);
        assert_eq!(values.len(), 2);
    }
}

#[test]
fn matching_fields_use_each_recipient_and_preserve_empty_slots() {
    use battle_core::model::VariableKey;

    let mut s = sample();
    s.max_actions = 1;
    let count = VariableKey::new(0, "unit.count");
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .remove(&count.into());
    s.allies[0].actions[0].effects = vec![
        count.set(count.read_or(7.)),
        Effect::SetDynamicValue {
            key: "copy".into(),
            target: Target::AllAllies,
            value: count.read(),
        },
    ];
    let result = simulate(&s, 42).unwrap();
    assert_eq!(state(&result, UnitId(0)).dynamic_values[&"copy".into()], 7.);
    assert_eq!(state(&result, UnitId(1)).dynamic_values[&"copy".into()], 0.);
}

#[test]
fn transformation_reuses_the_owners_handle_for_the_same_slot_and_name() {
    use battle_core::model::{Action, ActionKind, Transformation, VariableKey};

    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 3;
    let fields = Fields::bind(&mut s.mechanics.variables_for(UnitId(0)), true).unwrap();
    s.mechanics
        .register_variable_key(UnitId(2), VariableKey::new(0, "unit.count"))
        .unwrap();
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("enter", vec![])
    });
    s.mechanics.transformations.insert(
        UnitId(0),
        Transformation {
            entity_id: UnitId(2),
            entity_actions: vec![
                crate::common::idle(),
                Action {
                    kind: ActionKind::FollowUp,
                    ..action("exit", vec![])
                },
            ],
            enter_effects: vec![fields.count.set(Expression::Add {
                left: fields.count.read().into(),
                right: num(1.).into(),
            })],
            returned_values: vec![],
            turns: 1,
            speed: 100.,
            speed_increment: 0.,
            speed_cap: 100.,
            speed_bonus_ratio: 0.,
            weakness: battle_core::elements::Element::Physical,
            actions: vec![("wait".into(), vec![])],
            required: Default::default(),
            finisher: "exit".into(),
            end_effects: vec![],
            renew_after_finisher: None,
            remaining_resource: "remaining".into(),
        },
    );
    let result = simulate(&s, 42).unwrap();
    assert_eq!(
        state(&result, UnitId(2)).dynamic_values[&"unit.count".into()],
        4.
    );
    assert_eq!(
        state(&result, UnitId(0)).dynamic_values[&"unit.count".into()],
        3.
    );
    #[cfg(feature = "diagnostics")]
    {
        use battle_core::model::{Comparison, Condition};
        let wrong = VariableKey::new(0, "other.charge");
        s.mechanics
            .transformations
            .get_mut(&UnitId(0))
            .unwrap()
            .required
            .insert(
                "wait".into(),
                vec![Condition::All {
                    conditions: vec![Condition::Compare {
                        left: Expression::Add {
                            left: wrong.read_or(0.).into(),
                            right: num(1.).into(),
                        },
                        comparison: Comparison::Greater,
                        right: num(0.),
                    }],
                }],
            );
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains("field mismatch") && error.contains("wait"),
            "{error}"
        );
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn foreign_fields_reject_reads_defaults_and_writes_even_after_replay() {
    use battle_core::model::VariableKey;

    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    let key = VariableKey::new(0, "other.count");
    s.mechanics.register_variable_key(UnitId(1), key).unwrap();
    let fields = Fields::bind(&mut s.mechanics.variables_for(UnitId(0)), true).unwrap();
    let copy = |target, value| Effect::SetDynamicValue {
        key: "copy".into(),
        target,
        value,
    };
    // 施放者的槽有值，敌人的同号槽为空。两边都必须先核对字段。
    for (effect, actual) in [
        (copy(Target::SelfUnit, key.read()), "unit.count"),
        (copy(Target::SelfUnit, key.read_or(7.)), "unit.count"),
        (key.set(num(5.)), "unit.count"),
        (
            copy(Target::SelfUnit, Expression::LocalVariable { id: key.id() }),
            "unit.count",
        ),
        (copy(Target::AllEnemies, fields.count.read()), "other.count"),
        (
            copy(Target::AllEnemies, fields.count.read_or(7.)),
            "other.count",
        ),
    ] {
        s.allies[0].actions[0].effects = vec![effect];
        let raw = serde_json::to_vec(&s).unwrap();
        let restored: Scenario = serde_json::from_slice(&raw).unwrap();
        let error = simulate(&restored, 42).unwrap_err();
        assert!(error.contains("local variable 0 field mismatch"), "{error}");
        assert!(error.contains(actual), "{error}");
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn bound_write_checks_the_actor_even_when_the_slot_is_empty() {
    use battle_core::model::VariableKey;

    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics
        .register_variable_key(UnitId(0), VariableKey::new(0, "other.count"))
        .unwrap();
    let fields = Fields::bind(&mut s.mechanics.variables_for(UnitId(1)), true).unwrap();
    s.allies[0].actions = vec![action("write", vec![fields.count.set(num(5.))])];
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("local variable 0 field mismatch"), "{error}");
}

#[test]
fn missing_value_uses_default_but_missing_id_is_an_error() {
    let mut s = sample();
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .remove(&"remaining".into());
    let result = simulate(&s, 42).unwrap();
    assert_eq!(
        state(&result, UnitId(0)).dynamic_values[&"unit.count".into()],
        113.
    );
    let bad = VariableId::new(u16::MAX);
    for effect in [
        Effect::SetLocalVariable {
            id: bad,
            value: num(1.),
        },
        Effect::SetLocalVariable {
            id: VariableId::new(0),
            value: Expression::LocalVariableOrDefault {
                id: bad,
                default: 9.,
            },
        },
        Effect::SetLocalVariable {
            id: VariableId::new(0),
            value: Expression::LocalVariable {
                id: VariableId::new(1),
            },
        },
    ] {
        s.allies[0].actions[0].effects = vec![effect];
        assert!(simulate(&s, 42).is_err());
    }
}

#[test]
fn slot_256_can_be_written_without_overwriting_slot_zero() {
    static NAMES: std::sync::LazyLock<Vec<String>> =
        std::sync::LazyLock::new(|| (0..=256).map(|i| format!("field_{i}")).collect());
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    let mut last = None;
    for (i, name) in NAMES.iter().enumerate() {
        let field = VariableDefinition {
            name,
            initial: i as f64,
        }
        .bind(&mut s.mechanics.variables_for(UnitId(0)))
        .unwrap();
        assert_eq!(field.id().index(), i);
        last = Some(field);
    }
    let high = last.unwrap();
    s.allies[0].actions = vec![action(
        "write",
        vec![high.set(Expression::Add {
            left: high.read().into(),
            right: num(1.).into(),
        })],
    )];
    let result = simulate(&s, 42).unwrap();
    let values = &state(&result, UnitId(0)).dynamic_values;
    assert_eq!(values[&"field_0".into()], 0.);
    assert_eq!(values[&"field_256".into()], 257.);
}

#[test]
fn local_write_respects_active_timer_ownership() {
    let mut s = sample();
    s.allies[0].actions[0].effects = vec![
        Effect::SetTimer {
            key: "remaining".into(),
            speed: 100.,
            remaining_av: num(30.),
        },
        Effect::SetLocalVariable {
            id: VariableId::new(1),
            value: num(5.),
        },
    ];
    assert!(simulate(&s, 42).unwrap_err().contains("SetTimer"));
}

#[test]
fn local_write_respects_ultimate_resource_limit() {
    let mut s = sample();
    s.max_actions = 1;
    s.allies[0].actions.push(battle_core::model::Action {
        kind: battle_core::model::ActionKind::Ultimate,
        ..action("burst", vec![crate::common::damage(5., Target::AllEnemies)])
    });
    let mut resource = ResourceDefinition::paid(0., 8., 6.);
    resource.cost = None;
    resource.dynamic_key = Some("unit.count".into());
    s.mechanics.resources.insert(UnitId(0), resource);
    let result = simulate(&s, 42).unwrap();
    assert_eq!(
        state(&result, UnitId(0)).dynamic_values[&"unit.count".into()],
        8.
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn serialized_layout_preserves_ids_even_when_names_sort_in_reverse() {
    let s = sample();
    let raw = serde_json::to_vec(&s).unwrap();
    let restored: Scenario = serde_json::from_slice(&raw).unwrap();
    let run = |s| serde_json::to_value(simulate(s, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&restored));
}

#[test]
fn registration_skips_reserved_ids_and_never_reassigns_a_name() {
    use battle_core::model::{Mechanics, VariableKey};
    let mut rules = Mechanics::default();
    rules
        .register_variable_key(UnitId(0), VariableKey::new(1, "reserved"))
        .unwrap();
    let fields = Fields::bind(&mut rules.variables_for(UnitId(0)), true).unwrap();
    assert_eq!(fields.count.id().index(), 0);
    assert_eq!(fields.turns.id().index(), 2);
    assert!(rules
        .register_variable_key(UnitId(0), VariableKey::new(2, "other"))
        .is_err());
    assert!(rules
        .variables_for(UnitId(0))
        .variable("reserved", 9.)
        .is_err());
    assert!(rules
        .variables_for(UnitId(0))
        .variable("unit.count", 9.)
        .is_err());
    assert_eq!(rules.dynamic_values[&UnitId(0)][&"unit.count".into()], 3.);
    assert_eq!(
        rules
            .variables_for(UnitId(0))
            .variable("next", 0.)
            .unwrap()
            .index(),
        3
    );
    assert!(fields
        .count
        .read_or(1.)
        .evaluate(&|_| panic!("局部编号应由持有者布局解析"))
        .is_err());
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_layout_rejects_duplicate_names_and_preserves_holes() {
    let mut json = serde_json::to_value(sample()).unwrap();
    // 回放中的初值表使用声明名，槽表也按原始登记顺序保存这些名称。
    assert_eq!(
        json["mechanics"]["dynamic_values"]["0"],
        serde_json::json!({"unit.count": 3.0, "remaining": 1.0})
    );
    let names = &mut json["mechanics"]["variable_keys"]["0"];
    assert_eq!(*names, serde_json::json!(["unit.count", "remaining"]));
    *names = serde_json::json!(["unit.count", "unit.count"]);
    assert!(serde_json::from_value::<Scenario>(json.clone()).is_err());
    json["mechanics"]["variable_keys"]["0"] = serde_json::json!(["unit.count", null, "remaining"]);
    let mut s: Scenario = serde_json::from_value(json).unwrap();
    assert!(simulate(&s, 42).is_err());
    assert_eq!(
        s.mechanics
            .variables_for(UnitId(0))
            .variable("gap", 2.)
            .unwrap()
            .index(),
        1
    );
}

#[test]
fn registration_owns_the_generated_name() {
    let mut mechanics = battle_core::model::Mechanics::default();
    let mut vars = mechanics.variables_for(UnitId(4));
    let id = vars.variable(&format!("set.{}.stacks", 101), 2.).unwrap();
    assert_eq!(id.index(), 0);
    assert!(vars.variable("set.101.stacks", 0.).is_err());
    drop(vars);
    assert_eq!(
        mechanics.dynamic_values[&UnitId(4)][&"set.101.stacks".into()],
        2.
    );
}

#[test]
fn shared_keys_preserve_distinct_inputs_and_axis_identity() {
    use battle_core::variables::ValueKey;
    let values = std::collections::BTreeMap::from([
        (ValueKey::from(""), 1),
        (ValueKey::from(" "), 2),
        (ValueKey::from("\t"), 3),
    ]);
    assert_eq!(values.len(), 3);
    assert!(values.keys().all(ValueKey::is_empty));
    assert_eq!(ValueKey::default(), ValueKey::from(""));
    let axis = ValueKey::from("count").timer_axis_id(UnitId(0));
    assert_eq!(
        axis,
        ValueKey::from(String::from("count")).timer_axis_id(UnitId(0))
    );
    assert_ne!(axis, ValueKey::from("count").timer_axis_id(UnitId(1)));
    assert_ne!(axis, ValueKey::from("other").timer_axis_id(UnitId(0)));
    #[cfg(feature = "diagnostics")]
    {
        let json = serde_json::to_string(&values).unwrap();
        assert_eq!(
            serde_json::from_str::<std::collections::BTreeMap<ValueKey, i32>>(&json).unwrap(),
            values
        );
    }
}

#[test]
fn registered_groups_reserve_preexisting_numbers_and_share_only_matching_keys() {
    use battle_core::{
        model::Mechanics,
        modifiers::{ModifierDefinition, ModifierGroups, StackMode},
    };
    let mut m = Mechanics::default();
    m.modifier_definitions.insert(
        "existing".into(),
        ModifierDefinition {
            properties: vec![],
            stack_mode: StackMode::ReplaceGroup(0),
            max_stacks: 1,
            lifetime: None,
        },
    );
    let mut groups = ModifierGroups::new(&m);
    let a = groups.register((1, 42)).unwrap();
    assert_ne!(a, 0);
    assert_ne!(a, groups.register((2, 42)).unwrap());
    assert_eq!(a, groups.register((1, 42)).unwrap());
}
