//! 从角色、阵营和全场读取同一份余额，覆盖表达式和条件入口。
use crate::common::*;
use battle_core::{
    engine::{simulate, PreparedBattle},
    expression::Expression as E,
    model::*,
    variables::{VariableId, VariableRegistrar},
};

#[cfg(feature = "diagnostics")]
mod json;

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

use ResourceChangeField::{Actual, After, Before, Overflow, Requested, Underflow};
use ResourceField::{Amount, Maximum};
use ResourceOperation::{Add, Set, Subtract};

fn write(
    resource: Resource,
    operation: ResourceOperation,
    amount: E,
    on_result: Vec<Effect>,
) -> Effect {
    Effect::ChangeResource {
        resource,
        operation,
        amount,
        on_result,
    }
}
fn record(key: &str, field: ResourceChangeField) -> Effect {
    save(key, field.read())
}
fn inspect(prefix: &str) -> Vec<Effect> {
    [Before, After, Requested, Actual, Overflow, Underflow]
        .map(|field| record(&format!("{prefix}{field:?}"), field))
        .into()
}
fn receipt(result: &BattleResult, prefix: &str) -> [f64; 6] {
    [Before, After, Requested, Actual, Overflow, Underflow]
        .map(|field| value(result, HERO, &format!("{prefix}{field:?}")))
}
fn points() -> Resource {
    Resource::SkillPoints {
        side: TargetSide::Friendly,
    }
}
fn energy() -> Resource {
    on(Target::SelfUnit, UnitResource::Energy)
}
fn listen(s: &mut Scenario, event: BattleEvent, effects: Vec<Effect>) {
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(HERO, event, effects)
    });
}

#[test]
fn exhausted_substitute_reports_removal_after_debit_before_action_and_spending() {
    let mut s = scene(vec![save("acted", fixed(1.))]);
    s.allies[0].actions[0].sp_cost = 2;
    s.ally_skill_points.initial = 1;
    let token = timed_status(
        &mut s,
        "token",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .skill_point_substitutes
        .insert(HERO, "cw/status/token".into());
    let flag = |key: &str| E::VariableOrDefault {
        key: key.into(),
        default: 0.,
    };
    listen(&mut s, BattleEvent::BattleStart, vec![token]);
    listen(
        &mut s,
        BattleEvent::ModifierRemoved,
        vec![
            save("balance", points().read(Amount)),
            save("seen", flag("paid")),
            save("removed", fixed(1.)),
        ],
    );
    listen(
        &mut s,
        BattleEvent::ActionStart,
        vec![save("started", flag("removed"))],
    );
    listen(
        &mut s,
        BattleEvent::SkillPointsSpent,
        vec![save("paid", flag("started"))],
    );
    let r = simulate(&s, 7).unwrap();
    assert_eq!(value(&r, HERO, "balance"), 0.);
    assert_eq!((value(&r, HERO, "paid"), value(&r, HERO, "seen")), (1., 0.));
}

#[test]
fn nested_results_borrow_the_outer_amount_and_restore_its_receipt() {
    let mut s = scene(vec![write(
        of(ALLY, UnitResource::Energy),
        Add,
        fixed(2.),
        vec![
            Effect::Repeat {
                count: Actual.read(),
                effects: vec![write(
                    points(),
                    Add,
                    Actual.read(),
                    vec![record("inner", After)],
                )],
            },
            record("outer", After),
        ],
    )]);
    s.allies[1].initial_energy = 7.;
    let result = PreparedBattle::new(&s).unwrap().simulate(7).unwrap();
    assert_eq!(value(&result, HERO, "inner"), 4.);
    assert_eq!(value(&result, HERO, "outer"), 9.);

    s.allies[0].actions[0]
        .effects
        .push(write(points(), Set, After.read(), vec![]));
    assert_eq!(
        PreparedBattle::new(&s).err().as_deref(),
        Some("no active resource result")
    );
}

#[test]
fn preparation_checks_follow_ups_in_skipped_resource_results() {
    let request = Effect::Request {
        action: Some("missing".into()),
        target: Target::SelfUnit,
        kind: RequestKind::FollowUp,
    };
    let s = scene(vec![Effect::Repeat {
        count: fixed(0.),
        effects: vec![write(Resource::Punchlines, Add, fixed(1.), vec![request])],
    }]);
    assert_eq!(
        PreparedBattle::new(&s).err().as_deref(),
        Some("unknown requested action missing")
    );
}

#[test]
fn preparation_checks_the_result_depth_even_for_empty_innermost_lists() {
    let mut nested = vec![];
    for _ in 0..64 {
        nested = vec![write(points(), Add, fixed(1.), nested)];
    }
    let mut s = scene(nested);
    PreparedBattle::new(&s).unwrap();
    let effects = &mut s.allies[0].actions[0].effects;
    *effects = vec![write(energy(), Add, fixed(1.), std::mem::take(effects))];
    assert_eq!(
        PreparedBattle::new(&s).err().as_deref(),
        Some("resource result nesting exceeds effect budget")
    );
}

#[test]
fn assignment_keeps_its_snapshot_across_listener_and_result_writes() {
    let mut after = inspect("outer");
    after.extend([
        save("live", energy().read(Amount)),
        write(points(), Add, Overflow.read(), inspect("points")),
        record("again", Overflow),
    ]);
    let mut s = scene(vec![write(energy(), Set, fixed(108.), after)]);
    s.allies[0].initial_energy = 97.;
    listen(
        &mut s,
        BattleEvent::EnergyChanged,
        vec![
            save(
                "intent",
                E::Event {
                    field: EventValue::RequestedEnergy,
                },
            ),
            write(energy(), Subtract, fixed(20.), inspect("listener")),
        ],
    );
    listen(
        &mut s,
        BattleEvent::EnergyOverflow,
        vec![save(
            "overflowEvent",
            E::Event {
                field: EventValue::EnergyOverflowAmount,
            },
        )],
    );
    let result = simulate(&s, 7).unwrap();
    assert_eq!(receipt(&result, "outer"), [97., 100., 108., 3., 8., 0.]);
    assert_eq!(
        receipt(&result, "listener"),
        [100., 80., -20., -20., 0., 0.]
    );
    assert_eq!(receipt(&result, "points"), [0., 5., 8., 5., 3., 0.]);
    assert_eq!(state(&result, HERO).energy, 80.);
    assert_eq!(result.ally_skill_points, 5);
    for (key, amount) in [
        ("live", 80.),
        ("intent", 11.),
        ("again", 8.),
        ("overflowEvent", 8.),
    ] {
        assert_eq!(value(&result, HERO, key), amount);
    }
}

#[test]
fn full_balance_still_reports_overflow_and_set_zero_spends_points() {
    let mut s = scene(vec![
        write(energy(), Add, fixed(6.), inspect("full")),
        write(points(), Set, fixed(9.), inspect("high")),
        write(points(), Set, fixed(0.), inspect("spent")),
        write(points(), Subtract, fixed(8.), inspect("empty")),
        write(energy(), Set, fixed(-5.), inspect("low")),
    ]);
    s.allies[0].initial_energy = 100.;
    s.ally_skill_points.initial = 5;
    listen(
        &mut s,
        BattleEvent::SkillPointsRestored,
        vec![save(
            "restored",
            E::Event {
                field: EventValue::ResourceAmount,
            },
        )],
    );
    listen(
        &mut s,
        BattleEvent::SkillPointsSpent,
        vec![save(
            "paid",
            E::Event {
                field: EventValue::ResourceAmount,
            },
        )],
    );
    listen(
        &mut s,
        BattleEvent::EnergyGained,
        vec![save("unexpected", fixed(1.))],
    );
    let result = simulate(&s, 7).unwrap();
    assert_eq!(receipt(&result, "full"), [100., 100., 6., 0., 6., 0.]);
    assert_eq!(receipt(&result, "high"), [5., 5., 9., 0., 4., 0.]);
    assert_eq!(receipt(&result, "spent"), [5., 0., 0., -5., 0., 0.]);
    assert_eq!(receipt(&result, "empty"), [0., 0., -8., 0., 0., 8.]);
    assert_eq!(receipt(&result, "low"), [100., 0., -5., -100., 0., 5.]);
    assert_eq!(value(&result, HERO, "restored"), 4.);
    assert_eq!(value(&result, HERO, "paid"), 5.);
    assert!(!state(&result, HERO)
        .dynamic_values
        .contains_key(&"unexpected".into()));
    assert_eq!(result.ally_skill_points, 0);
}

#[test]
fn one_result_per_balance_and_amount_per_recipient_including_enemies() {
    let current = Target::ContextTarget;
    let mut s = scene(vec![
        write(
            on(Target::AllAllies, UnitResource::Energy),
            Add,
            on(current, field("gain")).read(Amount),
            vec![Effect::SetDynamicValue {
                key: "extra".into(),
                target: current,
                value: Overflow.read(),
            }],
        ),
        write(
            on(Target::AllAllies, UnitResource::SkillPoints),
            Add,
            fixed(2.),
            vec![record("team", After)],
        ),
        write(
            on(Target::AllEnemies, UnitResource::SkillPoints),
            Subtract,
            fixed(1.),
            inspect("foe"),
        ),
        write(
            on(Target::AllEnemies, UnitResource::Energy),
            Set,
            of(ALLY, UnitResource::Energy).read(Amount),
            vec![],
        ),
    ]);
    s.waves[0].push(unit(UnitId(3), 1.));
    s.enemy_skill_points.initial = 3;
    s.allies[0].initial_energy = 99.;
    s.mechanics
        .variables_for(HERO)
        .variable("gain", 11.)
        .unwrap();
    s.mechanics
        .variables_for(ALLY)
        .variable("gain", 15.)
        .unwrap();
    let result = simulate(&s, 7).unwrap();
    assert_eq!(value(&result, HERO, "extra"), 10.);
    assert_eq!(value(&result, ALLY, "extra"), 0.);
    assert_eq!(state(&result, HERO).energy, 100.);
    for owner in [ALLY, FOE, UnitId(3)] {
        assert_eq!(state(&result, owner).energy, 15.);
    }
    assert_eq!(value(&result, HERO, "team"), 2.);
    assert_eq!(receipt(&result, "foe"), [3., 2., -1., -1., 0., 0.]);
    assert_eq!(
        (result.ally_skill_points, result.enemy_skill_points),
        (2, 2)
    );
}

#[test]
fn conversion_only_energy_notifies_without_storing_or_fabricating_overflow() {
    let mut s = scene(vec![write(energy(), Add, fixed(13.), inspect("ordinary"))]);
    s.allies[0].max_energy = 0.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        ..action("burst", vec![damage(1., Target::AbilityTarget)])
    });
    s.mechanics
        .resources
        .insert(HERO, ResourceDefinition::paid(2., 8., 8.));
    listen(
        &mut s,
        BattleEvent::EnergyChanged,
        vec![
            save(
                "request",
                E::Event {
                    field: EventValue::RequestedEnergy,
                },
            ),
            write(
                on(Target::EventTarget, UnitResource::Ultimate),
                Add,
                fixed(3.),
                inspect("dedicated"),
            ),
        ],
    );
    let result = simulate(&s, 7).unwrap();
    assert_eq!(receipt(&result, "ordinary"), [0., 0., 13., 0., 0., 0.]);
    assert_eq!(receipt(&result, "dedicated"), [2., 5., 3., 3., 0., 0.]);
    assert_eq!(value(&result, HERO, "request"), 13.);
    assert_eq!(state(&result, HERO).ultimate_resource, Some(5.));
}

#[test]
fn variable_alias_and_dynamic_cap_use_one_balance_and_result_scope() {
    let stock = of(ALLY, field("stock"));
    let mut s = scene(vec![
        write(stock.clone(), Add, fixed(6.), inspect("add")),
        write(
            of(ALLY, field("cap")),
            Set,
            fixed(3.),
            vec![save("live", stock.clone().read(Amount))],
        ),
        write(
            of(
                ALLY,
                UnitResource::Local {
                    id: VariableId::new(0),
                },
            ),
            Subtract,
            fixed(6.),
            inspect("debit"),
        ),
        save("cap", stock.clone().read(Maximum)),
        write(stock, Set, fixed(8.), inspect("set")),
    ]);
    s.mechanics
        .variables_for(ALLY)
        .variable("stock", 2.)
        .unwrap();
    s.mechanics.variables_for(ALLY).variable("cap", 5.).unwrap();
    s.mechanics.resource_limits.entry(ALLY).or_default().insert(
        "stock".into(),
        ResourceLimit {
            minimum: 1.,
            maximum: ResourceMaximum::Variable("cap".into()),
            domain: ResourceDomain::Integer,
        },
    );
    let result = simulate(&s, 7).unwrap();
    assert_eq!(receipt(&result, "add"), [2., 5., 6., 3., 3., 0.]);
    assert_eq!(value(&result, HERO, "live"), 3.);
    assert_eq!(value(&result, HERO, "cap"), 3.);
    assert_eq!(receipt(&result, "debit"), [3., 1., -6., -2., 0., 4.]);
    assert_eq!(receipt(&result, "set"), [1., 3., 8., 2., 5., 0.]);
    assert_eq!(value(&result, ALLY, "stock"), 3.);
}

#[test]
fn old_and_new_points_effects_agree_with_a_nested_spend() {
    for effect in [
        Effect::TeamSkillPoints {
            side: TargetSide::Friendly,
            amount: fixed(3.),
        },
        write(points(), Add, fixed(3.), vec![record("extra", Overflow)]),
    ] {
        let generic = matches!(effect, Effect::ChangeResource { .. });
        let mut s = scene(vec![effect]);
        s.ally_skill_points.initial = 4;
        listen(
            &mut s,
            BattleEvent::SkillPointsGained,
            vec![
                save(
                    "gain",
                    E::Event {
                        field: EventValue::ResourceAmount,
                    },
                ),
                write(points(), Subtract, fixed(2.), inspect("spend")),
            ],
        );
        listen(
            &mut s,
            BattleEvent::SkillPointsRestored,
            vec![save(
                "restore",
                E::Event {
                    field: EventValue::ResourceAmount,
                },
            )],
        );
        let result = simulate(&s, 7).unwrap();
        assert_eq!(result.ally_skill_points, 3);
        assert_eq!(receipt(&result, "spend"), [5., 3., -2., -2., 0., 0.]);
        assert_eq!(value(&result, HERO, "gain"), 1.);
        assert_eq!(value(&result, HERO, "restore"), 3.);
        if generic {
            assert_eq!(value(&result, HERO, "extra"), 2.);
        }
    }
}

#[test]
fn results_require_an_explicit_binding_and_amounts_obey_numeric_rules() {
    for (effect, error) in [
        (record("lost", Overflow), "no active resource result"),
        (
            write(points(), Set, After.read(), vec![]),
            "no active resource result",
        ),
        (write(points(), Add, fixed(1.2), vec![]), "integer"),
        (write(energy(), Subtract, fixed(-1.), vec![]), "nonnegative"),
        (write(energy(), Add, fixed(f64::NAN), vec![]), "nonfinite"),
        (
            write(energy(), Set, fixed(f64::NEG_INFINITY), vec![]),
            "nonfinite",
        ),
        (
            write(
                on(Target::ParticipantRoster, UnitResource::Energy),
                Add,
                fixed(1.),
                vec![],
            ),
            "modifier",
        ),
    ] {
        let mut s = scene(vec![save("idle", fixed(0.))]);
        s.allies[1].actions = vec![action("unused", vec![effect])];
        let message = simulate(&s, 7).unwrap_err();
        assert!(message.contains(error), "{message}");
    }

    let resource = of(ALLY, field("tokens"));
    let mut s = scene(vec![write(resource, Set, energy().read(Amount), vec![])]);
    s.mechanics
        .variables_for(ALLY)
        .variable("tokens", 2.)
        .unwrap();
    s.mechanics.resource_limits.entry(ALLY).or_default().insert(
        "tokens".into(),
        ResourceLimit {
            minimum: 0.,
            maximum: ResourceMaximum::Fixed(5.),
            domain: ResourceDomain::Integer,
        },
    );
    s.allies[0].initial_energy = 2.5;
    assert!(simulate(&s, 7).unwrap_err().contains("integer"));
}

#[test]
fn crossing_zero_with_a_wide_integer_range_preserves_the_last_point() {
    let large = 9_007_199_254_740_992.;
    for (operation, sign) in [(Add, 1.), (Subtract, -1.)] {
        let before = -sign * (large - 1.);
        let key = field("wide");
        let mut s = scene(vec![
            write(
                of(HERO, key.clone()),
                operation,
                fixed(large),
                inspect("one"),
            ),
            write(of(HERO, key.clone()), Set, fixed(before), vec![]),
            write(
                of(HERO, key),
                operation,
                fixed(large + 2.),
                inspect("extra"),
            ),
        ]);
        s.mechanics
            .variables_for(HERO)
            .variable("wide", before)
            .unwrap();
        s.mechanics.resource_limits.entry(HERO).or_default().insert(
            "wide".into(),
            ResourceLimit {
                minimum: before.min(-2.),
                maximum: ResourceMaximum::Fixed(before.max(2.)),
                domain: ResourceDomain::Integer,
            },
        );
        let result = simulate(&s, 7).unwrap();
        assert_eq!(
            receipt(&result, "one"),
            [before, sign, sign * large, sign * large, 0., 0.]
        );
        let extra = receipt(&result, "extra");
        assert_eq!(extra[1], 2. * sign);
        assert_eq!(
            (extra[4], extra[5]),
            if sign > 0. { (1., 0.) } else { (0., 1.) }
        );
    }
}

#[test]
fn assignment_rejects_an_unrepresentable_signed_energy_notification() {
    let mut s = scene(vec![write(energy(), Set, fixed(-f64::MAX), vec![])]);
    s.allies[0].max_energy = f64::MAX;
    s.allies[0].initial_energy = f64::MAX;
    assert!(simulate(&s, 7)
        .unwrap_err()
        .contains("nonfinite energy change"));
}

#[test]
fn integer_receipts_do_not_narrow_requests_to_the_balance_type() {
    let mut s = scene(vec![
        write(points(), Add, fixed(1000.), inspect("gain")),
        write(points(), Subtract, fixed(1000.), inspect("loss")),
        write(points(), Set, fixed(f64::MAX), inspect("max")),
    ]);
    s.ally_skill_points.maximum = u8::MAX;
    let result = simulate(&s, 7).unwrap();
    assert_eq!(receipt(&result, "gain"), [0., 255., 1000., 255., 745., 0.]);
    assert_eq!(
        receipt(&result, "loss"),
        [255., 0., -1000., -255., 0., 745.]
    );
    assert_eq!(
        receipt(&result, "max"),
        [0., 255., f64::MAX, 255., f64::MAX, 0.]
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn scenario_json_preserves_resource_limits_and_scoped_receipts() {
    use battle_core::diagnostics::ScenarioFile;

    let mut s = scene(vec![]);
    let id = s
        .mechanics
        .variables_for(ALLY)
        .variable("stock", 2.)
        .unwrap();
    s.mechanics.variables_for(ALLY).variable("cap", 5.).unwrap();
    s.allies[0].actions[0].effects = vec![
        write(
            of(ALLY, UnitResource::Local { id }),
            Add,
            of(ALLY, field("cap")).read(Amount),
            inspect("grant"),
        ),
        save("seen", of(ALLY, field("stock")).read(Amount)),
    ];
    let run = |s: &Scenario| {
        let json = serde_json::to_vec(s).unwrap();
        let restored = ScenarioFile::from_slice(&json).unwrap().battle;
        simulate(&restored, 7).unwrap()
    };
    let legacy = run(&s);
    assert_eq!(receipt(&legacy, "grant"), [2., 7., 5., 5., 0., 0.]);
    assert_eq!(value(&legacy, HERO, "seen"), 7.);

    s.mechanics.resource_limits.entry(ALLY).or_default().insert(
        "stock".into(),
        ResourceLimit {
            domain: ResourceDomain::Integer,
            minimum: 1.,
            maximum: ResourceMaximum::Variable("cap".into()),
        },
    );
    let limited = run(&s);
    assert_eq!(receipt(&limited, "grant"), [2., 5., 5., 3., 2., 0.]);
    assert_eq!(value(&limited, ALLY, "stock"), 5.);
    assert_eq!(value(&limited, HERO, "seen"), 5.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn resource_effect_json_preserves_binding_and_rejects_unknown_operations() {
    let effect = write(points(), Add, fixed(6.), vec![record("excess", Overflow)]);
    let mut json = serde_json::to_value(&effect).unwrap();
    let decoded = serde_json::from_value::<Effect>(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(&decoded).unwrap(), json);
    assert_eq!(
        value(&simulate(&scene(vec![decoded]), 1).unwrap(), HERO, "excess"),
        1.
    );
    json["operation"] = "pay".into();
    assert!(serde_json::from_value::<Effect>(json).is_err());
}

#[test]
fn hit_end_keeps_the_result_while_live_balances_move_on() {
    for root in [false, true] {
        let mut s = scene(vec![damage(10., Target::AllEnemies)]);
        s.allies[0].initial_energy = 99.;
        s.mechanics.register_trigger(Trigger {
            subject: Some(HERO.into()),
            ..Trigger::new(
                HERO,
                BattleEvent::Hit,
                vec![
                    write(
                        energy(),
                        Add,
                        fixed(4.),
                        vec![Effect::AtHitEnd {
                            root,
                            effects: vec![
                                record("pending", Overflow),
                                save("later", energy().read(Amount)),
                            ],
                        }],
                    ),
                    write(energy(), Set, fixed(40.), vec![record("local", Overflow)]),
                ],
            )
        });
        let result = simulate(&s, 7).unwrap();
        assert_eq!(value(&result, HERO, "pending"), 3.);
        assert_eq!(value(&result, HERO, "local"), 0.);
        assert_eq!(value(&result, HERO, "later"), 40.);
    }
}

#[test]
fn result_children_share_effect_depth_limits() {
    let mut effects = vec![record("leaf", After)];
    for _ in 0..65 {
        effects = vec![write(energy(), Add, fixed(0.), effects)];
    }
    let message = simulate(&scene(effects), 7).unwrap_err();
    assert!(message.contains("budget"), "{message}");
}

#[test]
fn typed_ultimate_and_variable_alias_apply_the_tightest_bound() {
    let mut s = scene(vec![
        write(of(HERO, field("special")), Add, fixed(8.), inspect("alias")),
        write(
            of(HERO, UnitResource::Ultimate),
            Set,
            fixed(-5.),
            inspect("special"),
        ),
        save("low", of(HERO, field("special")).read(Amount)),
    ]);
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        ..action("burst", vec![damage(1., Target::AbilityTarget)])
    });
    s.mechanics
        .dynamic_values
        .entry(HERO)
        .or_default()
        .insert("special".into(), 2.);
    s.mechanics.resources.insert(
        HERO,
        ResourceDefinition {
            dynamic_key: Some("special".into()),
            cost: None,
            ..ResourceDefinition::paid(0., 6., 6.)
        },
    );
    s.mechanics.resource_limits.entry(HERO).or_default().insert(
        "special".into(),
        ResourceLimit {
            minimum: 1.,
            maximum: ResourceMaximum::Fixed(10.),
            domain: ResourceDomain::Integer,
        },
    );
    let result = simulate(&s, 7).unwrap();
    assert_eq!(receipt(&result, "alias"), [2., 6., 8., 4., 4., 0.]);
    assert_eq!(receipt(&result, "special"), [6., 1., -5., -5., 0., 6.]);
    assert_eq!(value(&result, HERO, "low"), 1.);
    assert_eq!(state(&result, HERO).ultimate_resource, Some(1.));
}

#[test]
fn resource_results_skip_defeated_recipients_without_renumbering() {
    let index = E::TargetContext {
        field: battle_core::expression::TargetContextField::TargetIndex,
    };
    let mut s = scene(vec![write(
        on(Target::AllEnemies, UnitResource::Energy),
        Set,
        index.clone(),
        vec![
            Effect::SetDynamicValue {
                key: "count".into(),
                target: Target::ContextTarget,
                value: E::TargetContext {
                    field: battle_core::expression::TargetContextField::SelectionCount,
                },
            },
            Effect::Conditional {
                condition: Condition::Compare {
                    left: index,
                    comparison: Comparison::Equal,
                    right: fixed(1.),
                },
                then_effects: vec![Effect::FixedDamage {
                    target: Target::EnemyLowestHp,
                }],
                else_effects: vec![],
            },
        ],
    )]);
    let mut middle = unit(UnitId(3), 1.);
    middle.initial_hp = 1.;
    s.waves[0].extend([middle, unit(UnitId(4), 1.)]);
    let r = simulate(&s, 7).unwrap();
    assert_eq!(value(&r, FOE, "count"), 3.);
    assert_eq!(value(&r, UnitId(4), "count"), 3.);
    let skipped = state(&r, UnitId(3));
    assert_eq!((skipped.hp, skipped.energy), (0., 0.));
    assert_eq!(
        (state(&r, FOE).energy, state(&r, UnitId(4)).energy),
        (1., 3.)
    );
}
