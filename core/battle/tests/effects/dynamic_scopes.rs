use crate::common;
use battle_core::{
    diagnostics::simulate,
    dynamic_scope::DynamicScope,
    expression::Expression,
    model::*,
    variables::{ValueKey, VariableId},
};
use common::*;

const COUNT: VariableId = VariableId::new(0);
const SNAPSHOT: VariableId = VariableId::new(1);

fn num(value: f64) -> Expression {
    Expression::Constant { value }
}
fn read(scope: DynamicScope) -> Expression {
    Expression::ScopedVariable { scope, id: COUNT }
}
fn set(scope: DynamicScope, value: Expression) -> Effect {
    Effect::SetScopedDynamicValue {
        scope,
        id: COUNT,
        value,
    }
}
fn copy(key: ValueKey, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key,
        value,
        target: Target::SelfUnit,
    }
}
fn frame(scope: DynamicScope, effects: Vec<Effect>) -> Effect {
    Effect::WithDynamicScope { scope, effects }
}
fn add(left: Expression, right: Expression) -> Expression {
    Expression::Add {
        left: Box::new(left),
        right: Box::new(right),
    }
}

#[test]
fn repeated_ability_and_nested_template_invocations_isolate_same_slot_counters() {
    use DynamicScope::{Ability, TaskTemplate};
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "skill",
        vec![Effect::Repeat {
            count: num(2.0),
            effects: vec![frame(
                Ability,
                vec![
                    Effect::SetScopedDynamicValue {
                        scope: Ability,
                        id: SNAPSHOT,
                        value: num(7.0),
                    },
                    set(Ability, num(0.0)),
                    Effect::Repeat {
                        count: num(4.0),
                        effects: vec![set(Ability, add(read(Ability), num(1.0)))],
                    },
                    frame(
                        Ability,
                        vec![
                            set(Ability, num(55.0)),
                            copy("inner_ability".into(), read(Ability)),
                        ],
                    ),
                    frame(
                        TaskTemplate,
                        vec![
                            set(TaskTemplate, num(99.0)),
                            copy("template".into(), read(TaskTemplate)),
                            set(Ability, add(read(Ability), num(1.0))),
                        ],
                    ),
                    copy("outer_ability".into(), read(Ability)),
                    copy(
                        "snapshot".into(),
                        Expression::ScopedVariable {
                            scope: Ability,
                            id: SNAPSHOT,
                        },
                    ),
                    Effect::DynamicEnergy {
                        amount: read(Ability),
                        target: Target::SelfUnit,
                    },
                ],
            )],
        }],
    )];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [("_count".into(), 90.0)].into());
    s.max_actions = 1;
    let input = s;
    for trace in [false, true] {
        let r = simulate(&input, 0, trace).unwrap();
        let a = state(&r, UnitId(0));
        close(a.energy, 10.0);
        assert_eq!(
            a.dynamic_values.get(&ValueKey::from("snapshot")),
            Some(&7.0)
        );
        if trace {
            assert!(r.events.iter().any(|event| {
                event.kind == "ability_dynamic_value" && event.action.as_deref() == Some("slot 1")
            }));
        }
        assert_eq!(a.dynamic_values.get(&ValueKey::from("_count")), Some(&90.0));
        assert_eq!(
            a.dynamic_values.get(&ValueKey::from("outer_ability")),
            Some(&5.0)
        );
        assert_eq!(
            a.dynamic_values.get(&ValueKey::from("inner_ability")),
            Some(&55.0)
        );
        assert_eq!(
            a.dynamic_values.get(&ValueKey::from("template")),
            Some(&99.0)
        );
    }
}

#[test]
fn inner_missing_value_never_falls_through_to_outer_frame_or_persistent_storage() {
    use DynamicScope::Ability;
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "skill",
        vec![frame(
            Ability,
            vec![
                set(Ability, num(4.0)),
                // 内层先写 1 号槽，跳过的 0 号槽仍应缺值。
                frame(
                    Ability,
                    vec![
                        Effect::SetScopedDynamicValue {
                            scope: Ability,
                            id: SNAPSHOT,
                            value: num(0.0),
                        },
                        copy("leaked".into(), read(Ability)),
                    ],
                ),
            ],
        )],
    )];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [("_count".into(), 99.0)].into());
    assert_eq!(
        simulate(&s, 0, false).unwrap_err(),
        "unresolved Ability dynamic slot 0"
    );
}

#[test]
fn frame_is_unavailable_after_invocation_and_cannot_be_created_by_a_write() {
    use DynamicScope::Ability;
    for (effects, expected) in [
        (
            vec![
                frame(Ability, vec![set(Ability, num(4.0))]),
                copy("leaked".into(), read(Ability)),
            ],
            "unresolved Ability dynamic slot 0",
        ),
        (
            vec![set(Ability, num(4.0))],
            "no active Ability dynamic scope for owner",
        ),
    ] {
        let mut a = unit(UnitId(0), 100.0);
        a.actions = vec![action("skill", effects)];
        let s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
        assert_eq!(simulate(&s, 0, false).unwrap_err(), expected);
    }
}

#[test]
fn another_owner_cannot_read_the_callers_active_ability_frame() {
    use DynamicScope::Ability;
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "skill",
        vec![frame(
            Ability,
            vec![set(Ability, num(4.0)), damage(1.0, Target::AbilityTarget)],
        )],
    )];
    let mut s = scenario(
        vec![a, unit(UnitId(1), 1.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(1)),
        event: BattleEvent::Hit,
        subject: Some(EventId::Unit(UnitId(0))),
        action: None,
        uses: 1,
        effects: vec![copy("stolen".into(), read(Ability))],
        expires_on: None,
        duration: 0,
    });
    assert_eq!(
        simulate(&s, 0, false).unwrap_err(),
        "unresolved Ability dynamic slot 0"
    );
}
