use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

const HERO: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);

fn scene(effect: Effect) -> Scenario {
    let mut s = scenario(
        vec![unit(HERO, 100.), unit(ALLY, 10.)],
        vec![vec![unit(UnitId(2), 20.)]],
    );
    s.allies[0].actions = vec![action("settle", vec![effect])];
    s.max_actions = 1;
    s
}

fn save(target: Target, key: &str, field: OutcomeField) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: key.into(),
        value: field.read(),
    }
}

fn read(result: &BattleResult, id: UnitId, key: &str) -> f64 {
    state(result, id).dynamic_values[&key.into()]
}

#[test]
fn energy_totals_use_committed_receipts_even_after_nested_spending() {
    use OutcomeField::*;
    let energy = |target| Resource::Target {
        target,
        kind: UnitResource::Energy,
    };
    let mut s = scene(Effect::WithResult {
        effect: Box::new(Effect::ChangeResource {
            resource: energy(Target::AllAllies),
            operation: ResourceOperation::Add,
            amount: Expression::Constant { value: 10. },
            on_result: vec![Effect::ChangeResource {
                resource: energy(Target::ContextTarget),
                operation: ResourceOperation::Subtract,
                amount: Expression::Constant { value: 5. },
                on_result: vec![],
            }],
        }),
        on_each: vec![
            save(Target::ContextTarget, "actual", Actual),
            save(Target::ContextTarget, "overflow", Overflow),
        ],
        on_complete: vec![
            save(Target::SelfUnit, "accepted", SuccessCount),
            save(Target::SelfUnit, "requested", TotalRequested),
            save(Target::SelfUnit, "received", TotalActual),
            save(Target::SelfUnit, "lost", TotalOverflow),
        ],
    });
    s.allies[0].initial_energy = 97.;
    s.allies[1].initial_energy = 100.;
    let r = simulate(&s, 42).unwrap();
    assert_eq!([HERO, ALLY].map(|id| state(&r, id).energy), [95., 95.]);
    assert_eq!([HERO, ALLY].map(|id| read(&r, id, "actual")), [3., 0.]);
    assert_eq!([HERO, ALLY].map(|id| read(&r, id, "overflow")), [7., 10.]);
    assert_eq!(read(&r, HERO, "accepted"), 2.);
    assert_eq!(read(&r, HERO, "requested"), 20.);
    assert_eq!(read(&r, HERO, "received"), 3.);
    assert_eq!(read(&r, HERO, "lost"), 17.);
}

#[test]
fn direct_and_targeted_team_spending_capture_one_signed_receipt() {
    use OutcomeField::*;
    for resource in [
        Resource::Target {
            target: Target::AllAllies,
            kind: UnitResource::SkillPoints,
        },
        Resource::SkillPoints {
            side: TargetSide::Friendly,
        },
    ] {
        let mut s = scene(Effect::WithResult {
            effect: Box::new(Effect::ChangeResource {
                resource,
                operation: ResourceOperation::Subtract,
                amount: Expression::Constant { value: 4. },
                on_result: vec![],
            }),
            on_each: vec![
                save(Target::SelfUnit, "request", Requested),
                save(Target::SelfUnit, "short", Underflow),
            ],
            on_complete: vec![
                save(Target::SelfUnit, "accounts", Count),
                save(Target::SelfUnit, "paid", TotalActual),
                save(Target::SelfUnit, "missing", TotalUnderflow),
            ],
        });
        s.ally_skill_points.initial = 1;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(read(&r, HERO, "accounts"), 1.);
        assert_eq!(read(&r, HERO, "request"), -4.);
        assert_eq!(read(&r, HERO, "paid"), -1.);
        assert_eq!(read(&r, HERO, "short"), 3.);
        assert_eq!(read(&r, HERO, "missing"), 3.);
    }
}

#[test]
fn listener_writes_and_native_results_are_isolated_from_assignment() {
    use OutcomeField::*;
    let resource = Resource::Target {
        target: Target::SelfUnit,
        kind: UnitResource::Energy,
    };
    let mut s = scene(Effect::WithResult {
        effect: Box::new(Effect::ChangeResource {
            resource: resource.clone(),
            operation: ResourceOperation::Set,
            amount: Expression::Constant { value: 108. },
            on_result: vec![Effect::SetDynamicValue {
                target: Target::SelfUnit,
                key: "credited".into(),
                value: ResourceChangeField::After.read(),
            }],
        }),
        on_each: vec![
            save(Target::SelfUnit, "set", Requested),
            save(Target::SelfUnit, "delta", Actual),
            save(Target::SelfUnit, "lost", Overflow),
        ],
        on_complete: vec![save(Target::SelfUnit, "entries", Count)],
    });
    s.allies[0].initial_energy = 97.;
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            HERO,
            BattleEvent::EnergyChanged,
            vec![Effect::ChangeResource {
                resource,
                operation: ResourceOperation::Subtract,
                amount: Expression::Constant { value: 20. },
                on_result: vec![],
            }],
        )
    });
    let r = simulate(&s, 7).unwrap();
    assert_eq!(read(&r, HERO, "credited"), 100.);
    assert_eq!(read(&r, HERO, "set"), 108.);
    assert_eq!(read(&r, HERO, "delta"), 3.);
    assert_eq!(read(&r, HERO, "lost"), 8.);
    assert_eq!(read(&r, HERO, "entries"), 1.);
    assert_eq!(state(&r, HERO).energy, 80.);
}

#[test]
fn missing_recipient_finishes_once_without_a_synthetic_record() {
    let s = scene(Effect::WithResult {
        effect: Box::new(Effect::ChangeResource {
            resource: Resource::Target {
                target: Target::OwnedMemosprite,
                kind: UnitResource::Energy,
            },
            operation: ResourceOperation::Add,
            amount: Expression::Constant { value: 4. },
            on_result: vec![],
        }),
        on_each: vec![save(Target::SelfUnit, "entry", OutcomeField::Actual)],
        on_complete: vec![
            save(Target::SelfUnit, "total", OutcomeField::Count),
            Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            },
        ],
    });
    let r = simulate(&s, 7).unwrap();
    assert_eq!(read(&r, HERO, "total"), 0.);
    assert_eq!(state(&r, HERO).energy, 1.);
    assert!(!state(&r, HERO).dynamic_values.contains_key(&"entry".into()));
}
