//! 从角色、阵营和全场读取同一份余额，覆盖表达式和条件入口。
use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression as E,
    model::*,
    variables::{VariableId, VariableRegistrar},
};

const HERO: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(HERO, 100.), unit(ALLY, 10.)],
        vec![vec![unit(FOE, 20.)]],
    );
    s.allies[0].actions = vec![action("basic", effects)];
    s.max_actions = 1;
    s
}
fn fixed(value: f64) -> E {
    E::Constant { value }
}
fn on(target: Target, kind: UnitResource) -> Resource {
    Resource::Target { target, kind }
}
fn of(unit: UnitId, kind: UnitResource) -> Resource {
    Resource::Unit { unit, kind }
}
fn field(key: &str) -> UnitResource {
    UnitResource::Variable { key: key.into() }
}
fn save(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target: Target::SelfUnit,
        value,
    }
}
fn value(result: &BattleResult, unit: UnitId, key: &str) -> f64 {
    state(result, unit).dynamic_values[&key.into()]
}

#[test]
fn enemy_uses_ally_resources_in_a_condition_and_a_formula() {
    use ResourceField::*;
    let mut s = scene(vec![save("idle", fixed(0.))]);
    s.ally_skill_points.initial = 3;
    s.enemy_skill_points.initial = 1;
    s.allies[0].initial_energy = 17.;
    let id = s
        .mechanics
        .variables_for(HERO)
        .variable("stack", 6.)
        .unwrap();
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 200.;
    enemy.actions = vec![action(
        "scan",
        vec![
            Effect::Conditional {
                condition: Condition::Compare {
                    left: Resource::SkillPoints {
                        side: TargetSide::Opposing,
                    }
                    .read(Amount),
                    comparison: Comparison::Greater,
                    right: on(Target::SelfUnit, UnitResource::SkillPoints).read(Amount),
                },
                then_effects: vec![Effect::DynamicEnergy {
                    target: Target::SelfUnit,
                    amount: E::Add {
                        left: of(HERO, UnitResource::Energy).read(Amount).into(),
                        right: of(HERO, UnitResource::Local { id }).read(Amount).into(),
                    },
                }],
                else_effects: vec![],
            },
            save("points", of(ALLY, UnitResource::SkillPoints).read(Amount)),
            save("stacks", of(HERO, field("stack")).read(Amount)),
        ],
    )];
    let result = simulate(&s, 1).unwrap();
    assert_eq!(state(&result, FOE).energy, 23.);
    assert_eq!(value(&result, FOE, "points"), 3.);
    assert_eq!(value(&result, FOE, "stacks"), 6.);
}

#[test]
fn selection_and_fixed_references_observe_current_values_and_bounds() {
    use ResourceField::*;
    let mut s = scene(vec![
        Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            effects: vec![save(
                "seen",
                on(Target::ContextTarget, UnitResource::Energy).read(Amount),
            )],
        },
        save("max", of(FOE, UnitResource::Energy).read(Maximum)),
        save("friend", of(ALLY, field("credit")).read(Amount)),
        save("min", of(ALLY, field("credit")).read(Minimum)),
        save("cap", of(ALLY, field("credit")).read(Maximum)),
        save("shared", Resource::Punchlines.read(Amount)),
    ]);
    s.waves[0][0].initial_energy = 31.;
    s.mechanics
        .variables_for(ALLY)
        .variable("credit", 2.)
        .unwrap();
    s.mechanics.resource_limits.entry(ALLY).or_default().insert(
        "credit".into(),
        ResourceLimit {
            minimum: -4.,
            maximum: ResourceMaximum::Fixed(10.),
            domain: ResourceDomain::Real,
        },
    );
    let result = simulate(&s, 4).unwrap();
    for (key, n) in [
        ("seen", 31.),
        ("max", 100.),
        ("friend", 2.),
        ("min", -4.),
        ("cap", 10.),
        ("shared", 0.),
    ] {
        assert_eq!(value(&result, HERO, key), n);
    }
}

#[test]
fn malformed_resource_queries_are_rejected_even_in_an_unused_action() {
    for (resource, message) in [
        (
            on(Target::AllEnemies, UnitResource::Energy),
            "single binding",
        ),
        (
            of(UnitId(3), UnitResource::Energy),
            "undeclared resource owner",
        ),
        (
            of(ALLY, UnitResource::Ultimate),
            "missing ultimate resource",
        ),
        (of(ALLY, field(" ")), "empty resource key"),
    ] {
        let mut s = scene(vec![]);
        s.allies[1].actions = vec![action(
            "unused",
            vec![save("x", resource.read(ResourceField::Amount))],
        )];
        let error = simulate(&s, 1).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
    let unbound = of(
        ALLY,
        UnitResource::Local {
            id: VariableId::new(0),
        },
    );
    assert!(simulate(
        &scene(vec![save("bad", unbound.read(ResourceField::Amount))]),
        1
    )
    .is_err());
}

#[test]
fn absent_balances_and_unbounded_endpoints_are_not_zero() {
    use ResourceField::*;
    for read in [
        of(ALLY, field("absent")).read(Amount),
        Resource::Punchlines.read(Maximum),
        on(Target::ContextTarget, UnitResource::Energy).read(Amount),
    ] {
        assert!(simulate(&scene(vec![save("bad", read)]), 1).is_err());
    }
    let mut s = scene(vec![save(
        "next",
        of(UnitId(3), UnitResource::Energy).read(Amount),
    )]);
    s.waves.push(vec![unit(UnitId(3), 1.)]);
    assert!(simulate(&s, 1).unwrap_err().contains("has not entered"));
}

#[cfg(feature = "diagnostics")]
#[test]
fn resource_expression_round_trips_and_rejects_unknown_keys() {
    let read = of(FOE, field("charge")).read(ResourceField::Amount);
    let mut json = serde_json::to_value(&read).unwrap();
    assert_eq!(serde_json::from_value::<E>(json.clone()).unwrap(), read);
    json.as_object_mut().unwrap().remove("field");
    assert_eq!(serde_json::from_value::<E>(json.clone()).unwrap(), read);
    json["resource"]["kind"]["hp"] = true.into();
    assert!(serde_json::from_value::<E>(json).is_err());
}
