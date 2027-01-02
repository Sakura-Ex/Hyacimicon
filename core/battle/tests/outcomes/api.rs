//! 统一回执的建场检查、选区推断与嵌套作用域。
use crate::common::*;
use battle_core::{
    engine::{simulate, PreparedBattle},
    expression::Expression,
    model::*,
};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 50.)]],
    );
    s.allies[0].actions = vec![action("capture", effects)];
    s.max_actions = 1;
    s
}

fn wrap(effect: Effect, on_each: Vec<Effect>, on_complete: Vec<Effect>) -> Effect {
    Effect::WithResult {
        effect: Box::new(effect),
        on_each,
        on_complete,
    }
}

fn gain(amount: Expression) -> Effect {
    Effect::ChangeResource {
        resource: Resource::Target {
            target: Target::SelfUnit,
            kind: UnitResource::Energy,
        },
        operation: ResourceOperation::Add,
        amount,
        on_result: vec![],
    }
}

fn save(key: &str, field: OutcomeField) -> Effect {
    Effect::SetDynamicValue {
        target: Target::SelfUnit,
        key: key.into(),
        value: field.read(),
    }
}

fn applied(effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::OutcomeIs {
            status: EffectStatus::Applied,
        },
        then_effects: effects,
        else_effects: vec![],
    }
}

#[test]
fn nested_callbacks_read_their_own_batch_and_restore_the_outer_record() -> Result<(), String> {
    use OutcomeField::*;
    let inner = wrap(
        gain(Actual.read()),
        vec![save("inner", Actual), save("count", Count)],
        vec![save("excess", TotalOverflow)],
    );
    let outer = wrap(
        gain(Expression::Constant { value: 8. }),
        vec![inner, applied(vec![save("outer", Actual)])],
        vec![
            save("total", TotalActual),
            save(
                "success",
                StatusCount {
                    status: EffectStatus::Applied,
                },
            ),
        ],
    );
    let mut s = scene(vec![outer]);
    s.allies[0].initial_energy = 90.;
    let result = simulate(&s, 7)?;
    let hero = state(&result, UnitId(0));
    for (key, expected) in [
        ("inner", 2.),
        ("count", 1.),
        ("excess", 6.),
        ("outer", 8.),
        ("total", 8.),
        ("success", 1.),
    ] {
        close(hero.dynamic_values[&key.into()], expected);
    }
    Ok(())
}

#[test]
fn wrapper_preserves_direct_target_and_binds_each_recipient() {
    let hit = damage(1., Target::AllEnemies);
    let follow = damage(2., Target::ContextTarget);
    let cast = action("area", vec![wrap(hit, vec![follow], vec![])]);
    assert_eq!(cast.target_pattern(), Some(TargetPattern::All));
}

#[cfg(feature = "diagnostics")]
#[test]
fn diagnostics_round_trip_nested_outcome_types() -> Result<(), serde_json::Error> {
    let effect = wrap(
        damage(5., Target::AbilityTarget),
        vec![applied(vec![save("missing", OutcomeField::Underflow)])],
        vec![
            save("missing_total", OutcomeField::TotalUnderflow),
            save(
                "blocked",
                OutcomeField::StatusCount {
                    status: EffectStatus::Blocked,
                },
            ),
        ],
    );
    let json = serde_json::to_value(effect)?;
    assert_eq!(json["type"], "with_result");
    assert_eq!(json["on_each"][0]["condition"]["status"], "applied");
    assert_eq!(json["on_complete"][0]["value"]["field"], "total_underflow");
    assert_eq!(
        json["on_complete"][1]["value"]["field"]["status_count"]["status"],
        "blocked"
    );
    let restored: Effect = serde_json::from_value(json.clone())?;
    assert_eq!(serde_json::to_value(restored)?, json);
    Ok(())
}

fn rejected(effect: Effect, expected: &str) {
    let s = scene(vec![effect]);
    let error = PreparedBattle::new(&s).err().expect("invalid declaration");
    assert!(error.contains(expected), "{error}");
}

#[test]
fn prepare_rejects_unsupported_direct_operations() {
    for effect in [
        gain(Expression::Constant { value: 1. }),
        wrap(damage(10., Target::AllEnemies), vec![], vec![]),
    ] {
        rejected(
            Effect::WithCommittedHit {
                effect: Box::new(effect),
                on_each: vec![],
                on_complete: vec![],
            },
            "WithCommittedHit",
        );
    }
    let legacy = Effect::Energy {
        amount: 1.,
        target: Target::SelfUnit,
    };
    rejected(wrap(legacy, vec![], vec![]), "WithResult");
    let nested = wrap(damage(1., Target::AbilityTarget), vec![], vec![]);
    rejected(wrap(nested, vec![], vec![]), "WithResult");
}

#[test]
fn prepare_checks_outcome_scope_even_in_unexecuted_branches() {
    use OutcomeField::*;
    let hit = || damage(1., Target::AllEnemies);
    rejected(save("total", TotalRequested), "outcome");
    rejected(applied(vec![]), "on_each");
    rejected(wrap(gain(Count.read()), vec![], vec![]), "outcome");
    for field in [Requested, Actual, Overflow, Underflow, Absorbed] {
        rejected(wrap(hit(), vec![], vec![save("single", field)]), "on_each");
    }
    let shadow = wrap(hit(), vec![], vec![applied(vec![])]);
    rejected(wrap(hit(), vec![shadow], vec![]), "on_each");
    let delayed = |effects| Effect::AtHitEnd {
        root: true,
        effects,
    };
    rejected(
        wrap(hit(), vec![delayed(vec![save("late", Count)])], vec![]),
        "outcome",
    );
    let fresh = delayed(vec![wrap(hit(), vec![], vec![save("new", Count)])]);
    PreparedBattle::new(&scene(vec![fresh])).unwrap();
}

#[test]
fn nested_completion_callbacks_share_the_effect_budget() {
    let mut effects = vec![];
    for _ in 0..64 {
        effects = vec![wrap(damage(1., Target::AllEnemies), vec![], effects)];
    }
    let mut s = scene(effects);
    PreparedBattle::new(&s).unwrap();
    let nested = std::mem::take(&mut s.allies[0].actions[0].effects);
    rejected(
        wrap(damage(1., Target::AllEnemies), nested, vec![]),
        "budget",
    );
}

#[test]
fn completion_reselection_delays_the_next_primary_preview() -> Result<(), String> {
    for reselect in [false, true] {
        let mut complete = vec![Effect::SetDynamicValue {
            target: Target::SelfUnit,
            key: "before_choice".into(),
            value: Expression::TargetEnergy {
                target: Target::SelfUnit,
            },
        }];
        if reselect {
            complete.push(Effect::SelectNextEnemy {
                target: Target::EnemyLowestHp,
            });
        }
        let mut s = scene(vec![Effect::AttackInstance {
            effects: vec![
                wrap(damage(1., Target::SelfUnit), vec![], complete),
                damage(1., Target::AbilityTarget),
            ],
        }]);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BeforeAttackHit,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 1.,
            }],
        ));
        let result = simulate(&s, 7)?;
        let hero = state(&result, UnitId(0));
        close(
            hero.dynamic_values[&"before_choice".into()],
            if reselect { 0. } else { 1. },
        );
        close(hero.energy, 1.);
    }
    Ok(())
}

#[test]
fn outcome_wrapper_has_no_separate_subscription() {
    let mut s = scene(vec![wrap(damage(10., Target::AllEnemies), vec![], vec![])]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        EffectKind::WithResult.on_start(),
        vec![gain(Expression::Constant { value: 1. })],
    ));
    let error = PreparedBattle::new(&s).err().expect("wrapper subscription");
    assert!(error.contains("inner effect"), "{error}");
}

#[test]
fn committed_hits_and_live_executors_are_independent() -> Result<(), String> {
    let guarded = |effect| Effect::Conditional {
        condition: Condition::OutcomeSourceCurrent,
        then_effects: vec![effect],
        else_effects: vec![],
    };
    let energy = |amount| Effect::Energy {
        amount,
        target: Target::ContextTarget,
    };
    rejected(guarded(energy(3.)), "OutcomeSourceCurrent");
    for revive in [false, true] {
        let inner = wrap(
            gain(Expression::Constant { value: 1. }),
            vec![],
            vec![guarded(gain(Expression::Constant { value: 4. }))],
        );
        let mut s = scene(vec![wrap(
            damage(10., Target::AbilityTarget),
            vec![applied(vec![energy(1.)]), inner, guarded(energy(5.))],
            vec![
                guarded(gain(Expression::Constant { value: 2. })),
                save("total", OutcomeField::Count),
            ],
        )]);
        if revive {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
            s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
            s.mechanics.register_trigger(Trigger {
                uses: 1,
                ..Trigger::new(
                    UnitId(1),
                    BattleEvent::Hit,
                    vec![damage(1500., Target::AllEnemies)],
                )
            });
        }
        let r = simulate(&s, 7)?;
        let hero = state(&r, UnitId(0));
        close(hero.hp, if revive { 500. } else { 1000. });
        close(hero.energy, if revive { 5. } else { 7. });
        close(hero.dynamic_values[&"total".into()], 1.);
        close(state(&r, UnitId(1)).energy, if revive { 1. } else { 6. });
    }
    Ok(())
}
