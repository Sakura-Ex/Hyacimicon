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

/// 开始响应可以撤销尚未求值的效果。失效后选敌和暴击都不能消耗记录。
#[test]
fn cancelled_openings_leave_the_random_stream_untouched() {
    let hit = strike(10., Target::EnemyRandomUniform, true);
    for before_attack in [false, true] {
        let mut s = input(vec![hit.clone()]);
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        let cancel = if before_attack {
            trigger(BattleEvent::AttackStart, vec![Effect::ForceDefeatSelf])
        } else {
            Trigger::new(UnitId(0), hit.on_start(), vec![Effect::ForceDefeatSelf])
        };
        s.mechanics.register_trigger(cancel);
        let report = run(&s, normal_script(None, vec![]), 42).unwrap();
        assert_eq!(report["units"][0]["hp"], 500.);
        assert!(damage_events(&report).is_empty());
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

fn observe_critical_previews(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BeforeAttackHit,
        vec![strike(1., Target::EventTarget, true)],
    ));
}

#[test]
fn a_completed_branch_selects_the_enemy_before_the_opening_self_hit() {
    let opening = strike(2., Target::SelfUnit, true);
    for inside in [false, true] {
        let mut chosen = vec![select()];
        if inside {
            chosen.push(opening.clone());
        }
        let mut effects = vec![Effect::Conditional {
            condition: Condition::HasLivingEnemy,
            then_effects: chosen,
            else_effects: vec![select()],
        }];
        if !inside {
            effects.push(opening.clone());
        }
        effects.push(damage(10., Target::AbilityTarget));
        let mut s = input(effects);
        observe_critical_previews(&mut s);
        let rolls = [UnitId(1), UnitId(0)].map(|id| crit(Some(1), "strike", id, false));
        let report = run(&s, normal_script(Some(UnitId(2)), rolls.into()), 42).unwrap();
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(1), 1., false),
                (UnitId(0), 2., false),
                (UnitId(1), 10., false),
            ]
        );
    }
}

#[test]
fn a_self_hit_in_a_local_selection_only_announces_the_returned_center() {
    let local = vec![select(), damage(2., Target::SelfUnit)];
    for group in [
        TargetPattern::All.with_effects(TargetSide::Friendly, local.clone()),
        Effect::WithFilteredTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            condition: Condition::AfterFirstWave,
            effects: vec![],
            empty_effects: local,
        },
    ] {
        for explicit in [false, true] {
            let effects = vec![group.clone(), damage(10., Target::AbilityTarget)];
            let mut s = input(if explicit {
                vec![Effect::AttackInstance { effects }]
            } else {
                effects
            });
            observe_targets(&mut s);
            observe_critical_previews(&mut s);
            let script = normal_script(
                Some(UnitId(2)),
                vec![crit(Some(1), "strike", UnitId(2), false)],
            );
            let report = run(&s, script, 42).unwrap();
            assert_eq!(report["units"][1]["energy"], 0.);
            assert_eq!(report["units"][2]["energy"], 6.);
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
}

#[test]
fn resource_result_previews_follow_the_same_binding_as_the_returning_script() {
    let points = |target| Resource::Target {
        target,
        kind: UnitResource::SkillPoints,
    };
    for (resource, scoped) in [
        (
            Resource::Unit {
                unit: UnitId(1),
                kind: UnitResource::SkillPoints,
            },
            true,
        ),
        (points(Target::EnemyLowestHp), true),
        (points(Target::AllEnemies), true),
        (points(Target::ContextTarget), false),
        (
            Resource::SkillPoints {
                side: TargetSide::Opposing,
            },
            false,
        ),
        (Resource::Punchlines, false),
    ] {
        // 起手点名 2，回执中重选 1。按单位结算时，回执返回后恢复起手目标。
        let change = Effect::ChangeResource {
            resource: resource.clone(),
            operation: ResourceOperation::Add,
            amount: Expression::Constant { value: 1. },
            on_result: vec![
                Effect::DynamicEnergy {
                    target: Target::ContextTarget,
                    amount: ResourceChangeField::Actual.read(),
                },
                select(),
                damage(2., Target::SelfUnit),
            ],
        };
        let primary = if scoped { UnitId(2) } else { UnitId(1) };
        for explicit in [false, true] {
            let effects = vec![
                change.clone(),
                Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 5.,
                },
                damage(10., Target::AbilityTarget),
            ];
            let effects = if explicit {
                vec![Effect::AttackInstance { effects }]
            } else {
                effects
            };
            let mut s = input(vec![
                TargetPattern::Single.with_effects(TargetSide::Opposing, effects)
            ]);
            observe_critical_previews(&mut s);
            let script = normal_script(
                Some(UnitId(2)),
                vec![crit(Some(1), "strike", primary, false)],
            );
            let report = run(&s, script, 42).unwrap();
            assert_eq!(report["units"][1]["energy"], if scoped { 1. } else { 0. });
            assert_eq!(report["units"][2]["energy"], if scoped { 5. } else { 6. });
            let preview = (primary, 1., false);
            let opening = (UnitId(0), 2., false);
            let hit = (primary, 10., false);
            // 显式攻击在回执前开帧。尚未执行的重选会影响外层时，等实际命中再通知。
            let expected = if explicit && !scoped {
                [opening, preview, hit]
            } else {
                [preview, opening, hit]
            };
            assert_eq!(
                damage_events(&report),
                expected,
                "{resource:?}, explicit={explicit}"
            );
        }
    }
}

#[test]
fn a_resumed_turn_previews_only_the_decided_segment() {
    let mut s = input(vec![
        select(),
        strike(2., Target::SelfUnit, true),
        damage(10., Target::AbilityTarget),
        select(),
        damage(3., Target::AbilityTarget),
    ]);
    observe_critical_previews(&mut s);
    let mut script = normal_script(
        Some(UnitId(1)),
        vec![
            crit(Some(2), "strike", UnitId(2), false),
            crit(Some(2), "strike", UnitId(0), false),
            crit(Some(3), "strike", UnitId(1), false),
        ],
    );
    for id in [UnitId(2), UnitId(1)] {
        script["steps"].as_array_mut().unwrap().push(json!({
            "point":"segment_target",
            "choice":{"kind":"action", "actor":0, "action":"strike", "target":id}
        }));
    }
    let report = run(&s, script, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(2), 1., false),
            (UnitId(0), 2., false),
            (UnitId(2), 10., false),
            (UnitId(1), 1., false),
            (UnitId(1), 3., false),
        ]
    );
}

#[test]
fn an_opening_inside_a_blast_keeps_the_selected_list_after_local_reselection() {
    let mut s = input(vec![
        TargetPattern::Blast.with_effects(
            TargetSide::Opposing,
            vec![
                select(),
                strike(2., Target::SelfUnit, true),
                damage(10., Target::ContextTarget),
            ],
        ),
        damage(3., Target::AbilityTarget),
    ]);
    s.waves[0].push(unit(UnitId(3), 1.));
    observe_targets(&mut s);
    observe_critical_previews(&mut s);
    let rolls = [3, 2, 0, 0].map(|id| crit(Some(1), "strike", UnitId(id), false));
    let report = run(&s, normal_script(Some(UnitId(3)), rolls.into()), 42).unwrap();
    assert_eq!(report["units"][1]["energy"], 0.);
    assert_eq!(report["units"][2]["energy"], 6.);
    assert_eq!(report["units"][3]["energy"], 6.);
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(3), 1., false),
            (UnitId(2), 1., false),
            (UnitId(0), 2., false),
            (UnitId(3), 10., false),
            (UnitId(0), 2., false),
            (UnitId(2), 10., false),
            (UnitId(3), 3., false),
        ]
    );
}

#[test]
fn a_future_reselection_inside_the_active_branch_delays_the_outer_preview() {
    let branch = Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![
            strike(2., Target::SelfUnit, true),
            Effect::SelectNextEnemy {
                target: Target::EnemyRandomUniform,
            },
        ],
        else_effects: vec![],
    };
    for explicit in [false, true] {
        let effects = vec![branch.clone(), damage(10., Target::AbilityTarget)];
        let mut s = input(if explicit {
            vec![Effect::AttackInstance { effects }]
        } else {
            effects
        });
        observe_critical_previews(&mut s);
        let rolls = vec![
            crit(Some(1), "strike", UnitId(0), false),
            target("uniform_enemy", UnitId(1)),
            crit(Some(1), "strike", UnitId(1), false),
        ];
        let report = run(&s, normal_script(Some(UnitId(2)), rolls), 42).unwrap();
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(0), 2., false),
                (UnitId(1), 1., false),
                (UnitId(1), 10., false),
            ]
        );
    }
}

#[test]
fn a_later_iteration_can_replace_the_center_before_the_outer_hit() {
    let mut s = input(vec![
        Effect::Repeat {
            count: Expression::Constant { value: 2. },
            effects: vec![
                Effect::SelectNextEnemy {
                    target: Target::EnemyRandomUniform,
                },
                strike(2., Target::SelfUnit, true),
            ],
        },
        damage(10., Target::AbilityTarget),
    ]);
    observe_targets(&mut s);
    observe_critical_previews(&mut s);
    let draws = vec![
        target("uniform_enemy", UnitId(1)),
        crit(Some(1), "strike", UnitId(0), false),
        target("uniform_enemy", UnitId(2)),
        crit(Some(1), "strike", UnitId(0), false),
        crit(Some(1), "strike", UnitId(2), false),
    ];
    let report = run(&s, normal_script(Some(UnitId(1)), draws), 42).unwrap();
    assert_eq!(report["units"][1]["energy"], 0.);
    assert_eq!(report["units"][2]["energy"], 6.);
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(0), 2., false),
            (UnitId(0), 2., false),
            (UnitId(2), 1., false),
            (UnitId(2), 10., false),
        ]
    );
}

#[test]
fn a_controlled_preview_shares_a_completed_first_read_and_leaves_a_pending_draw_alone() {
    for read in [false, true] {
        let mut local = vec![];
        if read {
            local.push(Effect::Energy {
                target: Target::AbilityTarget,
                amount: 3.,
            });
        }
        local.extend([select(), strike(2., Target::SelfUnit, true)]);
        let mut s = controlled_strike(vec![
            TargetPattern::All.with_effects(TargetSide::Friendly, local),
            damage(10., Target::AbilityTarget),
        ]);
        observe_critical_previews(&mut s);
        let mut script = controlled_script(&[UnitId(2)]);
        let rolls = script["random_outcomes"].as_array_mut().unwrap();
        rolls.push(crit(Some(0), "strike", UnitId(2), false));
        rolls.insert(
            if read { 2 } else { 0 },
            crit(Some(0), "strike", UnitId(0), false),
        );
        let report = run(&s, script, 42).unwrap();
        let notice = (UnitId(2), 1., false);
        let opening = (UnitId(0), 2., false);
        let hit = (UnitId(2), 10., false);
        assert_eq!(
            damage_events(&report),
            if read {
                [notice, opening, hit]
            } else {
                [opening, notice, hit]
            }
        );
        assert_eq!(report["units"][2]["energy"], if read { 3. } else { 0. });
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

#[test]
fn ability_lifecycle_returns_to_the_callers_center_before_previewing_its_suffix() {
    let add = Effect::AddAbility {
        id: "probe".into(),
        target: Target::SelfUnit,
        variables: vec![],
    };
    let remove = Effect::RemoveAbility {
        id: "probe".into(),
        target: Target::SelfUnit,
    };
    let local = vec![select(), strike(2., Target::SelfUnit, true)];
    // 初始化和嵌套的解除任务独立选人。显式调用同一能力的子列表沿用调用者的绑定。
    for (on_add, on_remove, invoke, center) in [
        (local.clone(), vec![], vec![], UnitId(2)),
        (vec![remove], local.clone(), vec![], UnitId(2)),
        (
            vec![],
            vec![],
            vec![Effect::WithAttachedAbility {
                id: "probe".into(),
                effects: local,
            }],
            UnitId(1),
        ),
    ] {
        let mut effects = vec![add.clone()];
        effects.extend(invoke);
        effects.push(damage(10., Target::AbilityTarget));
        let mut s = input(effects);
        s.mechanics
            .ability_lifecycles
            .insert("probe".into(), AbilityLifecycle { on_add, on_remove });
        observe_targets(&mut s);
        observe_critical_previews(&mut s);
        let rolls = [center, UnitId(0)].map(|id| crit(Some(1), "strike", id, false));
        let report = run(&s, normal_script(Some(UnitId(2)), rolls.into()), 42).unwrap();
        assert_eq!(
            damage_events(&report),
            [
                (center, 1., false),
                (UnitId(0), 2., false),
                (center, 10., false),
            ]
        );
        for id in [1, 2] {
            assert_eq!(
                report["units"][id]["energy"],
                if center == UnitId(id) { 6. } else { 0. }
            );
        }
    }
}

#[test]
fn party_children_keep_the_decided_suffix_and_stop_at_the_next_window() {
    let party = Effect::ChoosePartyMember {
        effects: vec![
            select(),
            Effect::Energy {
                target: Target::ContextTarget,
                amount: 2.,
            },
            strike(2., Target::SelfUnit, true),
        ],
    };
    let nested = Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![party.clone()],
        else_effects: vec![],
    };
    // 顶层指定、顶层交给脚本和同步分支都选择同一名队员。
    for (first, decision) in [
        (party.clone(), Some(Some(UnitId(0)))),
        (party.clone(), Some(None)),
        (nested, None),
    ] {
        let mut s = input(vec![
            first,
            damage(10., Target::AbilityTarget),
            select(),
            damage(3., Target::AbilityTarget),
        ]);
        observe_critical_previews(&mut s);
        for (point, amount) in [(party.on_start(), 3.), (party.on_end(), 5.)] {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(0),
                point,
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount,
                }],
            ));
        }

        let step = if decision.is_some() { 2 } else { 1 };
        let rolls = vec![
            crit(Some(step), "strike", UnitId(2), false),
            crit(Some(step), "strike", UnitId(0), false),
            crit(Some(step + 1), "strike", UnitId(1), false),
        ];
        let mut script = normal_script(Some(UnitId(2)), rolls);
        for selected in decision.into_iter().chain([Some(UnitId(1))]) {
            let mut choice = json!({"kind":"action", "actor":0, "action":"strike"});
            if let Some(id) = selected {
                choice["target"] = json!(id);
            }
            script["steps"].as_array_mut().unwrap().push(json!({
                "point": "segment_target", "choice": choice,
            }));
        }
        let report = run(&s, script, 42).unwrap();
        assert_eq!(report["units"][0]["energy"], 10.);
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(2), 1., false),
                (UnitId(0), 2., false),
                (UnitId(2), 10., false),
                (UnitId(1), 1., false),
                (UnitId(1), 3., false),
            ]
        );
    }
}

#[test]
fn a_branch_taken_by_one_recipient_cannot_announce_the_whole_selection() {
    for center in [UnitId(1), UnitId(2)] {
        let branch = Effect::Conditional {
            condition: Condition::SameUnit {
                left: Target::ContextTarget,
                right: Target::AbilityTarget,
            },
            then_effects: vec![
                strike(2., Target::SelfUnit, true),
                damage(10., Target::ContextTarget),
            ],
            else_effects: vec![],
        };
        let mut s = input(vec![
            TargetPattern::All.with_effects(TargetSide::Opposing, vec![branch]),
            damage(3., Target::AbilityTarget),
        ]);
        observe_targets(&mut s);
        observe_critical_previews(&mut s);
        let rolls = [center, UnitId(0)].map(|id| crit(Some(1), "strike", id, false));
        let report = run(&s, normal_script(Some(center), rolls.into()), 42).unwrap();
        assert_eq!(
            damage_events(&report),
            [
                (center, 1., false),
                (UnitId(0), 2., false),
                (center, 10., false),
                (center, 3., false),
            ]
        );
        for id in [1, 2] {
            assert_eq!(
                report["units"][id]["energy"],
                if center == UnitId(id) { 6. } else { 0. }
            );
        }
    }
}

#[test]
fn grouped_preview_rechecks_enemy_landings_after_the_first_start_response() {
    let mut s = input(vec![TargetPattern::All.with_effects(
        TargetSide::Opposing,
        vec![
            strike(2., Target::SelfUnit, true),
            damage(10., Target::ContextTarget),
        ],
    )]);
    let hide = common::restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(UnitId(1), EffectKind::Damage.on_start(), vec![hide])
    });
    observe_targets(&mut s);
    observe_critical_previews(&mut s);
    let rolls = [2, 0, 0].map(|id| crit(Some(1), "strike", UnitId(id), false));
    let report = run(&s, normal_script(None, rolls.into()), 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(2), 1., false),
            (UnitId(0), 2., false),
            (UnitId(0), 2., false),
            (UnitId(2), 10., false),
        ]
    );
    assert_eq!(report["units"][1]["energy"], 0.);
    assert_eq!(report["units"][2]["energy"], 6.);
}

#[test]
fn preview_uses_the_segment_decision_after_start_even_if_the_target_returns_at_end() {
    let pick = Effect::SelectNextEnemy {
        target: Target::EnemyRandomUniform,
    };
    let mut s = input(vec![
        pick.clone(),
        strike(2., Target::SelfUnit, true),
        damage(10., Target::AbilityTarget),
    ]);
    let hide = common::restrict_turn(
        &mut s,
        "hidden",
        Permission::PrimaryTarget,
        Target::SelfUnit,
        None,
    );
    s.mechanics
        .register_trigger(Trigger::new(UnitId(2), pick.on_start(), vec![hide]));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        pick.on_end(),
        vec![Effect::RemoveModifier {
            id: "cw/status/hidden".into(),
            target: Target::EnemyAuraRecipients,
            from_any_source: true,
        }],
    ));
    observe_targets(&mut s);
    observe_critical_previews(&mut s);
    for manual in [true, false] {
        // 指定的 2 已失效。省略点名时只剩 1 可选，两条路径都无需抽取选敌结果。
        let mut choice = json!({"kind":"action", "actor":0, "action":"strike"});
        let mut rolls = vec![crit(Some(2), "strike", UnitId(0), false)];
        let mut expected = vec![(UnitId(0), 2., false)];
        if manual {
            choice["target"] = json!(2);
        } else {
            rolls.insert(0, crit(Some(2), "strike", UnitId(1), false));
            expected.insert(0, (UnitId(1), 1., false));
            expected.push((UnitId(1), 10., false));
        }
        let mut script = normal_script(Some(UnitId(2)), rolls);
        script["steps"].as_array_mut().unwrap().push(json!({
            "point":"segment_target", "choice":choice
        }));
        let report = run(&s, script, 42).unwrap();
        assert_eq!(damage_events(&report), expected);
        assert_eq!(report["units"][1]["energy"], if manual { 0. } else { 6. });
        assert_eq!(report["units"][2]["energy"], 0.);
    }
}

#[test]
fn interrupted_attack_skips_later_targets_and_critical_rolls() {
    for event in [
        BattleEvent::BeforeAttackHit,
        BattleEvent::BeforeFirstHit,
        BattleEvent::BeforeDamage,
    ] {
        let mut s = input(vec![
            strike(10., Target::AllEnemies, true),
            strike(20., Target::EnemyRandomUniform, true),
        ]);
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        observe_targets(&mut s);
        s.mechanics
            .register_trigger(trigger(event, vec![Effect::ForceDefeatSelf]));
        let report = run(&s, normal_script(None, vec![]), 42).unwrap();
        assert_eq!(report["units"][0]["hp"], 500.);
        assert!(damage_events(&report).is_empty());
        assert_eq!(report["units"][1]["energy"], 6.);
        assert_eq!(
            report["units"][2]["energy"],
            if event == BattleEvent::BeforeAttackHit {
                0.
            } else {
                6.
            }
        );
    }
}
