//! 监听器可读取施放者的目标，自行选敌只影响当前响应。
use super::*;

fn select() -> Effect {
    Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    }
}

fn enemy_response(point: TriggerPoint) -> Trigger {
    Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(
            UnitId(1),
            point,
            vec![
                select(),
                Effect::Energy {
                    target: Target::AbilityTarget,
                    amount: 1.,
                },
            ],
        )
    }
}

#[test]
fn segment_end_listener_keeps_its_own_target_until_the_response_ends() {
    let mut s = input(vec![select(), damage(25., Target::AbilityTarget)]);
    s.mechanics
        .register_trigger(enemy_response(select().on_end()));
    for (chosen, expected) in [(None, UnitId(1)), (Some(UnitId(2)), UnitId(2))] {
        // 旧脚本在起手时已经点名，分段仍按自己的输入或默认规则重选。
        let mut script = normal_script(Some(UnitId(2)), vec![]);
        let mut choice = json!({"kind":"action","actor":0,"action":"strike"});
        if let Some(target) = chosen {
            choice["target"] = json!(target);
        }
        script["steps"].as_array_mut().unwrap().push(json!({
            "point":"segment_target", "choice": choice
        }));
        let report = run(&s, script, 42).unwrap();
        assert_eq!(report["units"][0]["energy"], 1.);
        assert_eq!(damage_events(&report), [(expected, 25., false)]);
    }
}

#[test]
fn opposing_listener_leaves_the_first_controlled_read_to_the_caster() {
    let prep = Effect::Energy {
        target: Target::SelfUnit,
        amount: 2.,
    };
    let mut s = controlled_strike(vec![prep.clone(), damage(25., Target::AbilityTarget)]);
    s.mechanics.register_trigger(enemy_response(prep.on_end()));
    for taunted in [false, true] {
        let script = if taunted {
            force_taunt(&mut s, UnitId(2));
            controlled_script(&[])
        } else {
            controlled_script(&[UnitId(2)])
        };
        let report = run(&s, script, 42).unwrap();
        assert_eq!(report["units"][0]["energy"], 3.);
        assert_eq!(damage_events(&report), [(UnitId(2), 25., false)]);
    }
}

#[test]
fn empty_selections_borrow_the_parent_context_and_return_its_primary() {
    let local = vec![
        Effect::Energy {
            target: Target::ContextTarget,
            amount: 1.,
        },
        select(),
        Effect::Energy {
            target: Target::AbilityTarget,
            amount: 2.,
        },
    ];
    let filtered = |condition| Effect::WithFilteredTargets {
        selection: TargetPattern::Single.selection(TargetSide::Opposing),
        condition,
        effects: local.clone(),
        empty_effects: local.clone(),
    };
    for nested in [
        filtered(Condition::HasLivingEnemy),
        filtered(Condition::SameUnit {
            left: Target::SelfUnit,
            right: Target::ContextTarget,
        }),
        Effect::WithNamedTarget {
            key: "missing".into(),
            effects: vec![],
            empty_effects: local.clone(),
        },
        Effect::RetargetAttackRandom {
            effects: vec![],
            empty_effects: local.clone(),
        },
    ] {
        let group = TargetPattern::Single.with_effects(
            TargetSide::Opposing,
            vec![nested, damage(25., Target::AbilityTarget)],
        );
        let s = input(vec![Effect::AttackInstance {
            effects: vec![group],
        }]);
        let report = run(&s, normal_script(Some(UnitId(2)), vec![]), 42).unwrap();
        assert_eq!(report["units"][2]["energy"], 1.);
        assert_eq!(report["units"][1]["energy"], 2.);
        assert_eq!(damage_events(&report), [(UnitId(2), 25., false)]);
    }
}

#[test]
fn a_submitted_primary_survives_optional_and_filtered_effects() {
    let hit = damage(10., Target::AbilityTarget);
    for effect in [
        Effect::DynamicChance {
            probability: Expression::Constant { value: 1. },
            effects: vec![hit.clone()],
        },
        Effect::WithFilteredTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            condition: Condition::AfterFirstWave,
            effects: vec![],
            empty_effects: vec![hit],
        },
    ] {
        let report = run(
            &input(vec![effect]),
            normal_script(Some(UnitId(2)), vec![]),
            42,
        )
        .unwrap();
        assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
    }
}

fn observe_targets(s: &mut Scenario) {
    for (event, amount) in [
        (BattleEvent::BeforeAttackHit, 1.),
        (BattleEvent::ActionTargetResolved, 5.),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            event,
            vec![Effect::Energy {
                amount,
                target: Target::EventTarget,
            }],
        ));
    }
}

#[test]
fn an_attack_announces_only_the_center_and_neighbors_chosen_after_nested_branches() {
    let choose = Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![Effect::Repeat {
            count: Expression::Constant { value: 1. },
            effects: vec![select()],
        }],
        else_effects: vec![select()],
    };
    for pattern in [TargetPattern::Single, TargetPattern::Blast] {
        let mut s = input(vec![Effect::AttackInstance {
            effects: vec![
                choose.clone(),
                pattern.with_effects(
                    TargetSide::Opposing,
                    vec![damage(10., Target::ContextTarget)],
                ),
            ],
        }]);
        s.waves[0].push(unit(UnitId(3), 1.));
        observe_targets(&mut s);
        let report = run(&s, normal_script(Some(UnitId(3)), vec![]), 42).unwrap();
        let mut hits = vec![(UnitId(1), 10., false)];
        if pattern == TargetPattern::Blast {
            hits.push((UnitId(2), 10., false));
        }
        assert_eq!(damage_events(&report), hits);
        assert_eq!(report["units"][1]["energy"], 6.);
        assert_eq!(
            report["units"][2]["energy"],
            if pattern == TargetPattern::Blast {
                6.
            } else {
                0.
            }
        );
        assert_eq!(report["units"][3]["energy"], 0.);
    }
}

#[test]
fn a_random_branch_preserves_draw_order_and_announces_only_the_executed_hit() {
    let effects = vec![Effect::AttackInstance {
        effects: vec![
            Effect::DynamicChance {
                probability: Expression::Constant { value: 0.5 },
                effects: vec![Effect::SelectNextEnemy {
                    target: Target::EnemyRandomUniform,
                }],
            },
            damage(10., Target::AbilityTarget),
            damage(2., Target::EnemyRandomUniform),
        ],
    }];
    for success in [true, false] {
        let chosen = if success { UnitId(1) } else { UnitId(2) };
        for controlled in [false, true] {
            let (mut s, mut script, step) = if controlled {
                (
                    controlled_strike(effects.clone()),
                    controlled_script(&[chosen, chosen]),
                    0,
                )
            } else {
                let draws = vec![target("uniform_enemy", chosen); if success { 2 } else { 1 }];
                (
                    input(effects.clone()),
                    normal_script(Some(UnitId(2)), draws),
                    1,
                )
            };
            observe_targets(&mut s);
            script["random_outcomes"].as_array_mut().unwrap().insert(
                0,
                draw(
                    Some(step),
                    "strike",
                    json!({"kind":"effect_chance", "target":0, "success":success}),
                ),
            );
            let report = run(&s, script, 42).unwrap();
            assert_eq!(
                damage_events(&report),
                [(chosen, 10., false), (chosen, 2., false)]
            );
            assert_eq!(report["units"][1]["energy"], if success { 6. } else { 0. });
            assert_eq!(report["units"][2]["energy"], if success { 0. } else { 6. });
        }
    }
}

#[test]
fn local_reselection_in_a_selected_or_empty_list_keeps_the_outer_preview() {
    for condition in [Condition::HasLivingEnemy, Condition::AfterFirstWave] {
        let mut s = input(vec![Effect::AttackInstance {
            effects: vec![
                Effect::WithFilteredTargets {
                    selection: TargetSelection::new(TargetSide::Friendly),
                    condition,
                    effects: vec![select()],
                    empty_effects: vec![select()],
                },
                damage(2., Target::SelfUnit),
                damage(10., Target::AbilityTarget),
            ],
        }]);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BeforeAttackHit,
            vec![damage(1., Target::EventTarget)],
        ));
        let report = run(&s, normal_script(Some(UnitId(2)), vec![]), 42).unwrap();
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(2), 1., false),
                (UnitId(0), 2., false),
                (UnitId(2), 10., false),
            ]
        );
    }
}

#[test]
fn a_nested_selection_restores_the_controlled_center_after_its_first_read() {
    let group = Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![
            damage(1., Target::AbilityTarget),
            select(),
            damage(2., Target::AbilityTarget),
        ],
    };
    let s = controlled_strike(vec![group, damage(4., Target::AbilityTarget)]);
    let report = run(&s, controlled_script(&[UnitId(2)]), 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(2), 1., false),
            (UnitId(1), 2., false),
            (UnitId(2), 1., false),
            (UnitId(1), 2., false),
            (UnitId(2), 4., false),
        ]
    );
}

#[test]
fn a_party_choice_preserves_the_first_controlled_draw_until_the_primary_is_read() {
    let party = Effect::ChoosePartyMember {
        effects: vec![Effect::Energy {
            target: Target::ContextTarget,
            amount: 5.,
        }],
    };
    for choice in [
        party.clone(),
        Effect::Conditional {
            condition: Condition::HasLivingEnemy,
            then_effects: vec![party],
            else_effects: vec![],
        },
    ] {
        let s = controlled_strike(vec![
            choice,
            damage(1., Target::EnemyRandomUniform),
            damage(10., Target::AbilityTarget),
            damage(2., Target::AbilityTarget),
        ]);
        let report = run(&s, controlled_script(&[UnitId(1), UnitId(2)]), 42).unwrap();
        assert_eq!(report["units"][0]["energy"], 5.);
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(1), 1., false),
                (UnitId(2), 10., false),
                (UnitId(2), 2., false)
            ]
        );
    }
}

#[test]
fn a_party_choice_shares_the_first_read_but_keeps_its_reselection_local() {
    for read_inside in [false, true] {
        let mut effects = vec![];
        if read_inside {
            effects.push(damage(1., Target::AbilityTarget));
        }
        effects.extend([select(), damage(2., Target::AbilityTarget)]);
        let s = controlled_strike(vec![
            Effect::ChoosePartyMember { effects },
            damage(4., Target::AbilityTarget),
        ]);
        let report = run(&s, controlled_script(&[UnitId(2)]), 42).unwrap();
        let mut expected = vec![(UnitId(1), 2., false), (UnitId(2), 4., false)];
        if read_inside {
            expected.insert(0, (UnitId(2), 1., false));
        }
        assert_eq!(damage_events(&report), expected);
    }
}
