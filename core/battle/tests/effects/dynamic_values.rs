use crate::common;
use battle_core::{diagnostics::simulate, expression::Expression, model::*, variables::ValueKey};
use common::*;

fn number(value: f64) -> Expression {
    Expression::Constant { value }
}

#[test]
fn dynamic_updates_are_ordered_runtime_state_and_visible_to_later_effects() {
    let counter = ValueKey::from("-169675107");
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "count",
        vec![
            Effect::SetDynamicValue {
                key: counter.clone(),
                value: Expression::Add {
                    left: Box::new(Expression::Variable {
                        key: counter.clone(),
                    }),
                    right: Box::new(number(1.0)),
                },
                target: Target::SelfUnit,
            },
            Effect::DynamicEnergy {
                amount: Expression::Variable {
                    key: counter.clone(),
                },
                target: Target::SelfUnit,
            },
        ],
    )];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [(counter.clone(), 0.0)].into());
    s.max_actions = 3;
    let validated = s;
    for trace in [false, true] {
        let r = simulate(&validated, 7, trace).unwrap();
        close(state(&r, UnitId(0)).energy, 6.0);
        close(state(&r, UnitId(0)).dynamic_values[&counter], 3.0);
    }
}

#[test]
fn missing_runtime_values_are_errors_not_zero() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "read",
        vec![Effect::DynamicEnergy {
            amount: Expression::Variable {
                key: "missing".into(),
            },
            target: Target::SelfUnit,
        }],
    )];
    let checked = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    assert_eq!(
        simulate(&checked, 7, false).unwrap_err(),
        "unresolved dynamic key missing"
    );
}

#[test]
fn invalid_dynamic_arithmetic_is_not_committed() {
    let expression = Expression::Divide {
        left: Box::new(number(1.0)),
        right: Box::new(number(0.0)),
    };
    assert_eq!(
        expression.evaluate(&|_| None).unwrap_err(),
        "dynamic division by zero"
    );
    let overflow = Expression::Multiply {
        left: Box::new(number(f64::MAX)),
        right: Box::new(number(2.0)),
    };
    assert_eq!(
        overflow.evaluate(&|_| None).unwrap_err(),
        "nonfinite dynamic expression result"
    );
}

#[test]
fn pursuit_floor_and_weakness_weight_clamp_keep_boundary_behavior() {
    for (layer, expected) in [(0.0, 0.0), (4.0, 0.0), (5.0, 1.0), (9.0, 1.0), (10.0, 2.0)] {
        let expr = Expression::Floor {
            value: Box::new(Expression::Divide {
                left: Box::new(number(layer)),
                right: Box::new(number(5.0)),
            }),
        };
        close(expr.evaluate(&|_| None).unwrap(), expected);
    }
    for (weight, expected) in [(1000.0, 999.0), (0.0009999999, 0.0), (0.0, 0.0)] {
        let expr = Expression::Maximum {
            left: Box::new(Expression::Subtract {
                left: Box::new(number(weight)),
                right: Box::new(number(1.0)),
            }),
            right: Box::new(number(0.0)),
        };
        close(expr.evaluate(&|_| None).unwrap(), expected);
    }
}

#[test]
fn bounded_add_rereads_dynamic_limits_and_notifies_only_on_final_changes() {
    let owner = UnitId(0);
    let read = |key: &str| Expression::Variable { key: key.into() };
    let write = |key: &str, value| Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    };
    let sum = Expression::Add {
        left: read("balance").into(),
        right: read("step").into(),
    };
    let bounded = write(
        "balance",
        Expression::Minimum {
            left: Expression::Maximum {
                left: sum.into(),
                right: read("floor").into(),
            }
            .into(),
            right: read("ceiling").into(),
        },
    );
    let mut s = scenario(vec![unit(owner, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            owner,
            "balance",
            vec![
                Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 1.,
                },
                write(
                    "delta",
                    Expression::Event {
                        field: EventValue::DynamicValueDelta,
                    },
                ),
            ],
        ));
    s.allies[0].actions[0].effects = vec![
        write("balance", number(0.)),
        write("step", number(8.)),
        write("floor", number(-4.)),
        write("ceiling", number(5.)),
        bounded.clone(),
        bounded.clone(),
        write("first", read("balance")),
        write("floor", number(0.)),
        write("step", number(-9.)),
        bounded.clone(),
        write("second", read("balance")),
        write("ceiling", number(2.)),
        write("step", number(3.)),
        bounded,
    ];
    let result = simulate(&s, 7, false).unwrap();
    let unit = state(&result, owner);
    close(unit.energy, 3.);
    for (key, expected) in [
        ("first", 5.),
        ("second", 0.),
        ("balance", 2.),
        ("delta", 2.),
    ] {
        close(unit.dynamic_values[&key.into()], expected);
    }
}

#[test]
fn one_sided_bounds_use_the_current_frame_and_require_the_declared_limit() {
    use battle_core::{dynamic_scope::DynamicScope::Ability, variables::VariableId};
    let id = VariableId::new(0);
    let sum = Expression::Add {
        left: Expression::ScopedVariable { scope: Ability, id }.into(),
        right: number(-4.).into(),
    };
    let upper = Expression::Minimum {
        left: sum.clone().into(),
        right: number(0.).into(),
    };
    let lower = Expression::Maximum {
        left: sum.into(),
        right: Expression::Variable {
            key: "floor".into(),
        }
        .into(),
    };
    let frame = |value| move |scope, slot| (scope == Ability && slot == id).then_some(value);
    close(
        upper.evaluate_with_scopes(&|_| None, &frame(1.)).unwrap(),
        -3.,
    );
    close(
        lower
            .evaluate_with_scopes(&|_| Some(0.), &frame(6.))
            .unwrap(),
        2.,
    );
    assert_eq!(
        lower
            .evaluate_with_scopes(&|_| None, &frame(1.))
            .unwrap_err(),
        "unresolved dynamic key floor"
    );
}
