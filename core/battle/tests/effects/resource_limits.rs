//! 变量、专属余额和计数器都由现有数值槽持有。
use crate::common::*;
use battle_core::{
    engine::simulate, expression::Expression as E, model::*, variables::VariableRegistrar,
};

const OWNER: UnitId = UnitId(0);
fn fixed(value: f64) -> E {
    E::Constant { value }
}
fn set(key: &str, n: f64) -> Effect {
    Effect::SetDynamicValue {
        target: Target::SelfUnit,
        key: key.into(),
        value: fixed(n),
    }
}
fn stock() -> ResourceLimit {
    ResourceLimit {
        minimum: 1.,
        maximum: ResourceMaximum::Variable("cap".into()),
        domain: ResourceDomain::Integer,
    }
}
fn scene(effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(vec![unit(OWNER, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.allies[0].actions = vec![action("basic", effects)];
    let m = &mut s.mechanics;
    m.variables_for(OWNER).variable("stock", 3.).unwrap();
    m.dynamic_values
        .entry(OWNER)
        .or_default()
        .insert("cap".into(), 8.);
    m.resource_limits
        .entry(OWNER)
        .or_default()
        .insert("stock".into(), stock());
    s
}

#[test]
fn lowering_a_limit_updates_the_chain_before_the_first_notification() {
    let mut s = scene(vec![set("cap", 2.)]);
    let rules = &mut s.mechanics;
    rules
        .dynamic_values
        .entry(OWNER)
        .or_default()
        .insert("detail".into(), 3.);
    rules.resource_limits.entry(OWNER).or_default().insert(
        "detail".into(),
        ResourceLimit {
            maximum: ResourceMaximum::Variable("stock".into()),
            ..stock()
        },
    );
    let trigger = Trigger::on_dynamic_value_change(
        OWNER,
        "cap",
        vec![Effect::SetDynamicValue {
            key: "seen".into(),
            target: Target::SelfUnit,
            value: E::Variable {
                key: "detail".into(),
            },
        }],
    );
    rules.register_trigger(trigger);
    let result = simulate(&s, 1).unwrap();
    let values = &state(&result, OWNER).dynamic_values;
    for key in ["cap", "stock", "detail", "seen"] {
        assert_eq!(values[&key.into()], 2.);
    }
}

#[test]
fn local_key_and_ultimate_aliases_observe_the_tightest_limit() {
    let mut s = scene(vec![
        set("stock", 50.),
        Effect::SetDynamicValue {
            key: "first".into(),
            target: Target::SelfUnit,
            value: E::TargetUltimateResource {
                target: Target::SelfUnit,
            },
        },
        Effect::SetLocalVariable {
            id: battle_core::variables::VariableId::new(0),
            value: fixed(-5.),
        },
        Effect::SetDynamicValue {
            key: "low".into(),
            target: Target::SelfUnit,
            value: E::TargetUltimateResource {
                target: Target::SelfUnit,
            },
        },
        set("cap", 4.),
        Effect::UltimateResource {
            target: Target::SelfUnit,
            amount: fixed(12.),
        },
        Effect::SetDynamicValue {
            key: "max".into(),
            target: Target::SelfUnit,
            value: E::TargetMaxUltimateResource {
                target: Target::SelfUnit,
            },
        },
    ]);
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        ..action("burst", vec![damage(1., Target::AbilityTarget)])
    });
    s.mechanics.resources.insert(
        OWNER,
        ResourceDefinition {
            dynamic_key: Some("stock".into()),
            cost: None,
            ..ResourceDefinition::paid(0., 6., 6.)
        },
    );
    let result = simulate(&s, 1).unwrap();
    let owner = state(&result, OWNER);
    assert_eq!(owner.ultimate_resource, Some(4.));
    for (key, n) in [("first", 6.), ("low", 1.), ("max", 4.), ("stock", 4.)] {
        assert_eq!(owner.dynamic_values[&key.into()], n);
    }
}

#[test]
fn rejects_invalid_limits_initial_balances_and_non_integral_updates() {
    for value in [0., 8.5, f64::NAN, f64::INFINITY, 9_007_199_254_740_992.] {
        let mut s = scene(vec![set("stock", 3.)]);
        s.mechanics
            .dynamic_values
            .get_mut(&OWNER)
            .unwrap()
            .insert("cap".into(), value);
        assert!(simulate(&s, 1).is_err());
    }
    for (key, n) in [("stock", 1.1), ("cap", 1.5), ("cap", 0.)] {
        assert!(simulate(&scene(vec![set(key, n)]), 1).is_err());
    }
    let mut s = scene(vec![set("stock", 0.)]);
    s.mechanics
        .resource_limits
        .entry(OWNER)
        .or_default()
        .insert(
            "cap".into(),
            ResourceLimit {
                maximum: ResourceMaximum::Variable("stock".into()),
                ..stock()
            },
        );
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("cyclic resource maximum"));
}
