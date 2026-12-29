//! 在嵌套命中、冲掉旧生命和整次受击的边界检查收尾任务。
use super::*;

fn later(root: bool, effects: Vec<Effect>) -> Effect {
    Effect::AtHitEnd { root, effects }
}

fn tagged(tag: u32, amount: f64) -> Effect {
    Effect::WithDamageTag {
        tag,
        effects: vec![damage(amount, Target::AllEnemies)],
    }
}

fn on_tag(tag: u32, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::DamageTag { tag },
        then_effects,
        else_effects: vec![],
    }
}

#[test]
fn inner_hit_drains_locally_then_the_root_runs_in_registration_order() {
    let mut s = scene(vec![tagged(1, 30.)]);
    s.mechanics.triggers = vec![
        listen(
            BattleEvent::Hit,
            vec![
                on_tag(
                    1,
                    vec![
                        later(
                            true,
                            vec![
                                read("outer", "progress"),
                                record("first", EventValue::Damage),
                            ],
                        ),
                        tagged(2, 7.),
                        read("immediate", "progress"),
                    ],
                ),
                on_tag(
                    2,
                    vec![
                        later(
                            true,
                            vec![read("second", "first"), record("inner", EventValue::Damage)],
                        ),
                        later(false, vec![record("progress", EventValue::Damage)]),
                    ],
                ),
            ],
        ),
        listen(
            BattleEvent::DamageResolved,
            vec![on_tag(1, vec![record("progress", EventValue::Damage)])],
        ),
    ];
    let result = simulate(&s, 5).unwrap();
    let values = &state(&result, UnitId(0)).dynamic_values;
    for (key, amount) in [
        ("immediate", 7.),
        ("outer", 30.),
        ("second", 30.),
        ("inner", 7.),
    ] {
        close(values[&key.into()], amount);
    }
}

#[test]
fn delayed_damage_targets_the_original_unit_and_keeps_its_damage_reading() {
    let mut s = scene(vec![tagged(1, 16.)]);
    s.waves[0].push(unit(UnitId(2), 1.));
    s.mechanics.triggers = vec![listen(
        BattleEvent::DamageResolved,
        vec![on_tag(
            1,
            vec![later(
                true,
                vec![Effect::TrueDamage {
                    target: Target::EventTarget,
                    amount: Expression::Event {
                        field: EventValue::Damage,
                    },
                }],
            )],
        )],
    )];
    let result = simulate(&s, 2).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        close(state(&result, id).hp, 968.);
    }
}

/// 两次抽中同一目标，监听者用每次命中的独立读数回能，第二次按最新余额限幅。
#[test]
fn repeated_hits_keep_their_ordinal_and_pay_a_third_party_against_its_live_cap() {
    use battle_core::expression::TargetContextField;
    let mut s = scene(vec![Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Random,
            repeat: true,
            count: Some(2),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![Effect::DynamicDamage {
            scale: Scale::Attack,
            ratio: Expression::TargetContext {
                field: TargetContextField::TargetIndex,
            },
            flat: Expression::Constant { value: 0. },
            hits: 1,
            can_crit: false,
            target: Target::ContextTarget,
        }],
    }]);
    let mut listener = unit(UnitId(1), 1.);
    listener.initial_energy = 85.;
    s.allies.push(listener);
    number_enemies(&mut s);
    s.mechanics.register_trigger(Trigger {
        owner: UnitId(1).into(),
        ..listen(
            BattleEvent::Hit,
            vec![later(
                true,
                vec![Effect::DynamicEnergy {
                    target: Target::SelfUnit,
                    amount: Expression::Event {
                        field: EventValue::Damage,
                    },
                }],
            )],
        )
    });
    for (event, key) in [
        (BattleEvent::EnergyGained, "gain"),
        (BattleEvent::EnergyOverflow, "overflow"),
    ] {
        s.mechanics.register_trigger(Trigger {
            owner: UnitId(1).into(),
            subject: Some(UnitId(1).into()),
            ..listen(event, vec![record(key, EventValue::ResourceAmount)])
        });
    }
    let result = simulate(&s, 6).unwrap();
    close(state(&result, UnitId(2)).hp, 970.);
    close(state(&result, UnitId(0)).energy, 0.);
    let recipient = state(&result, UnitId(1));
    close(recipient.energy, 100.);
    close(recipient.dynamic_values[&"gain".into()], 5.);
    close(recipient.dynamic_values[&"overflow".into()], 15.);
}

#[test]
fn revived_pool_discards_the_old_parts_deferred_job() {
    let mut s = strike_part(vec![damage(1100., Target::ContextTarget)]);
    s.mechanics.register_trigger(listen(
        BattleEvent::Hit,
        vec![later(true, vec![reward(1.)])],
    ));
    let result = simulate(&s, 1).unwrap();
    close(state(&result, UnitId(1)).hp, 500.);
    close(state(&result, UnitId(0)).energy, 0.);
}

#[test]
fn end_of_attack_reactions_can_run_but_unrelated_actions_report_missing_hit() {
    let mut s = scene(vec![damage(8., Target::AllEnemies)]);
    for event in [BattleEvent::AfterBeingAttacked, BattleEvent::UnitAttacked] {
        s.mechanics.register_trigger(Trigger {
            owner: UnitId(1).into(),
            subject: Some(UnitId(1).into()),
            ..listen(event, vec![later(true, vec![reward(2.)])])
        });
    }
    let result = simulate(&s, 0).unwrap();
    close(state(&result, UnitId(1)).energy, 4.);
    let invalid = scene(vec![later(true, vec![reward(4.)])]);
    assert!(simulate(&invalid, 0)
        .unwrap_err()
        .contains("hit end requires a damage callback"));
}
