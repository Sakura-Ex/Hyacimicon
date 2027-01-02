//! 队伍资料、技能范围和共享战技点的构建与回放约束。
use crate::common::{action, close, scenario, state, unit};
use battle_core::{
    elements::Element,
    engine::simulate,
    expression::{Expression as X, FieldValue},
    model::*,
};

fn num(value: f64) -> X {
    X::Constant { value }
}
fn restore(amount: f64) -> Effect {
    Effect::SkillPoints {
        amount: num(amount),
    }
}
fn capacity(group: u32, n: f64) -> Effect {
    Effect::SkillPointCapacity {
        group,
        amount: num(n),
    }
}
fn energy(amount: X) -> Effect {
    Effect::DynamicEnergy {
        amount,
        target: Target::SelfUnit,
    }
}
fn check(condition: Condition, amount: f64) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![energy(num(amount))],
        else_effects: vec![],
    }
}

#[test]
fn capacity_replaces_per_source_takes_group_maximum_and_clamps_on_withdrawal() {
    let (a, b) = (UnitId(0), UnitId(1));
    let mut s = scenario(
        vec![unit(a, 100.), unit(b, 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::BattleStart,
        vec![capacity(1, 2.), capacity(1, 3.), capacity(2, 1.)],
    ));
    s.mechanics.triggers.push(Trigger::new(
        b,
        BattleEvent::BattleStart,
        vec![capacity(1, 2.)],
    ));
    s.allies[0].actions = vec![action(
        "pay",
        vec![
            restore(12.),
            energy(X::Field {
                field: FieldValue::SkillPointCap,
            }),
            capacity(1, 0.),
        ],
    )];
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::SkillPointsRestored,
        vec![energy(X::Event {
            field: EventValue::ResourceAmount,
        })],
    ));
    s.mechanics.triggers.push(Trigger::new(
        b,
        BattleEvent::SkillPointsGained,
        vec![energy(X::Event {
            field: EventValue::ResourceAmount,
        })],
    ));
    let r = simulate(&s, 1).unwrap();
    assert_eq!(r.ally_skill_points, 8);
    close(state(&r, a).energy, 21.);
    close(state(&r, b).energy, 9.);
    s.allies[0].actions = vec![action("invalid", vec![capacity(3, 255.)])];
    assert!(simulate(&s, 1).unwrap_err().contains("capacity overflow"));
}

#[test]
fn shared_shield_targets_the_team_and_counts_each_shielded_character_once() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 50.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "team",
        vec![Effect::TeamShield {
            key: 1,
            amount: num(100.),
        }],
    )];
    let actor = UnitId(0);
    let listener = UnitId(1);
    for (event, effects) in [
        (
            BattleEvent::BeforeSkillUse,
            vec![
                check(
                    Condition::Audience {
                        audience: SkillAudience::Team,
                    },
                    10.,
                ),
                check(Condition::SkillTargetsSelf, 20.),
            ],
        ),
        (
            BattleEvent::ActionEnd,
            vec![
                energy(X::Field {
                    field: FieldValue::ShieldedCharacters,
                }),
                energy(X::ShieldedAllyCount {
                    exclude_self: false,
                    front_only: false,
                }),
            ],
        ),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(actor.into()),
            ..Trigger::new(listener, event, effects)
        });
    }
    for personal in [false, true] {
        if personal {
            s.mechanics.register_trigger(Trigger::new(
                actor,
                BattleEvent::BattleStart,
                vec![Effect::Shield {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 10.,
                    max_total: 10.,
                    duration_turns: 0,
                    target: Target::SelfUnit,
                }],
            ));
        }
        let result = simulate(&s, 42).unwrap();
        close(state(&result, listener).energy, 10. + 20. + 2. + 2.);
    }
}

#[test]
fn skill_preview_uses_the_areas_eligibility_and_self_exclusion() {
    let caster = UnitId(0);
    let other = UnitId(1);
    let mut s = scenario(
        vec![unit(caster, 100.), unit(other, 1.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    let hide =
        crate::common::restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
    s.mechanics
        .register_trigger(Trigger::new(other, BattleEvent::BattleStart, vec![hide]));
    for id in [caster, other] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(caster.into()),
            ..Trigger::new(
                id,
                BattleEvent::BeforeSkillUse,
                vec![check(Condition::SkillTargetsSelf, 20.)],
            )
        });
    }
    for (area, expected) in [
        (TargetArea::Ally(caster), 0.),
        (TargetArea::Ally(other), 0.),
        (TargetArea::AllyIncludingUnselectable(other), 24.),
    ] {
        s.allies[0].actions = vec![action(
            "aid",
            vec![Effect::WithTargets {
                selection: TargetSelection {
                    area,
                    exclude_self: true,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 4.,
                }],
            }],
        )];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, caster).energy, 0., "{area:?}");
        assert_eq!(state(&r, other).energy, expected, "{area:?}");
    }
}

#[test]
fn skill_preview_includes_possible_recipients_and_leaves_draws_for_the_effects() {
    use TargetOrder::*;
    let caster = UnitId(0);
    let ids = [caster, UnitId(1), UnitId(2)];
    for (order, buffs, scores, possible) in [
        (HighestBuffCountRandom, 1, None, [false, true, false]),
        (HighestBuffCountRandom, 2, None, [false, true, true]),
        (StrongestRandom, 0, None, [false, true, true]),
        (LowestShield, 0, None, [true, false, false]),
        (HighestScore, 0, None, [true, false, false]),
        (HighestScore, 0, Some([1., 2., 2.]), [false, true, true]),
        (WeightedScore, 0, Some([0., 1., 2.]), [false, true, true]),
        (WeightedScore, 0, Some([0.; 3]), [true; 3]),
        (Random, 0, None, [true; 3]),
    ] {
        let mut heroes = ids.map(|id| unit(id, 1.));
        heroes[0].stats.speed = 100.;
        heroes[0].initial_hp = 500.;
        heroes[0].actions = vec![Action {
            kind: ActionKind::Skill,
            ..action(
                "aid",
                vec![
                    Effect::WithTargets {
                        selection: TargetSelection {
                            order,
                            count: Some(1),
                            ..TargetSelection::new(TargetSide::Friendly)
                        },
                        effects: vec![Effect::Energy {
                            target: Target::ContextTarget,
                            amount: 4.,
                        }],
                    },
                    crate::common::damage(3., Target::EnemyRandomUniform),
                ],
            )
        }];
        let mut s = scenario(
            Vec::from(heroes),
            vec![vec![unit(UnitId(3), 1.), unit(UnitId(4), 1.)]],
        );
        s.max_actions = 1;
        if let Some(scores) = scores {
            s.mechanics
                .target_scores
                .insert(caster, ids.into_iter().zip(scores).collect());
        }
        for &id in ids.iter().skip(1).take(buffs) {
            let bonus = crate::common::timed_status(
                &mut s,
                &format!("buff_{id}"),
                StatusKind::Buff,
                2,
                &[],
                None,
                Target::SelfUnit,
            )
            .unwrap();
            s.mechanics
                .register_trigger(Trigger::new(id, BattleEvent::BattleStart, vec![bonus]));
        }
        let baseline = s.clone();
        for id in ids {
            s.mechanics.register_trigger(Trigger {
                subject: Some(caster.into()),
                ..Trigger::new(
                    id,
                    BattleEvent::BeforeSkillUse,
                    vec![check(Condition::SkillTargetsSelf, 20.)],
                )
            });
        }
        for seed in [0, 1, 42, 49] {
            let without = simulate(&baseline, seed).unwrap();
            let with = simulate(&s, seed).unwrap();
            for (id, eligible) in ids.into_iter().zip(possible) {
                let received = state(&without, id).energy;
                assert!(eligible || received == 0., "{order:?} {id:?}");
                assert_eq!(
                    state(&with, id).energy,
                    received + if eligible { 20. } else { 0. },
                    "{order:?} {id:?} seed={seed}"
                );
            }
            for enemy in [UnitId(3), UnitId(4)] {
                assert_eq!(state(&with, enemy).hp, state(&without, enemy).hp);
            }
        }
    }
}

#[test]
fn identity_and_audience_queries_distinguish_friend_from_enemy_and_self() {
    let (a, b) = (UnitId(0), UnitId(1));
    let mut s = scenario(
        vec![unit(a, 100.), unit(b, 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    let path = BattlePath::Hunt;
    for id in [a, b] {
        s.mechanics
            .battle_profiles
            .insert(id, BattleProfile::new(42, Some(path), Element::Ice));
    }
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::BeforeSkillUse,
        vec![
            check(
                Condition::SharesPath {
                    target: Target::SelfUnit,
                },
                1.,
            ),
            check(
                Condition::CombatElement {
                    target: Target::SelfUnit,
                    element: Element::Ice,
                },
                2.,
            ),
            check(
                Condition::Audience {
                    audience: SkillAudience::Team,
                },
                4.,
            ),
            check(
                Condition::Audience {
                    audience: SkillAudience::Caster,
                },
                8.,
            ),
            check(Condition::EnhancedBasic, 16.),
            energy(X::Field {
                field: FieldValue::PathCount(path),
            }),
        ],
    ));
    s.allies[0].actions = vec![action(
        "assist",
        vec![Effect::Energy {
            amount: 1.,
            target: Target::AllAllies,
        }],
    )];
    close(state(&simulate(&s, 42).unwrap(), a).energy, 10.);
    let profile = s.mechanics.battle_profiles.get_mut(&a).unwrap();
    profile.enhanced_basics.push("assist".into());
    profile
        .audiences
        .insert("assist".into(), SkillAudience::Caster);
    close(state(&simulate(&s, 42).unwrap(), a).energy, 30.);
    s.mechanics.battle_profiles.get_mut(&b).unwrap().path = None;
    close(state(&simulate(&s, 42).unwrap(), a).energy, 28.);
}

#[test]
fn filtered_path_counts_use_the_selected_units_and_reset_on_empty() {
    use battle_core::{
        dynamic_scope::DynamicScope, expression::TargetContextField, variables::VariableId,
    };
    let (a, b, c, d) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    let mut s = scenario(
        vec![unit(a, 120.), unit(b, 90.), unit(c, 80.), unit(d, 70.)],
        vec![vec![unit(UnitId(4), 1.)]],
    );
    s.max_actions = 1;
    for (id, character, path) in [
        (a, 11, Some(BattlePath::Harmony)),
        (b, 22, Some(BattlePath::Hunt)),
        (c, 33, Some(BattlePath::Hunt)),
        (d, 44, None),
    ] {
        s.mechanics
            .battle_profiles
            .insert(id, BattleProfile::new(character, path, Element::Ice));
    }
    let hide =
        crate::common::restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
    s.mechanics
        .register_trigger(Trigger::new(b, BattleEvent::BattleStart, vec![hide]));

    let scope = DynamicScope::Ability;
    let id = VariableId::new(0);
    let write = |value| Effect::SetScopedDynamicValue { scope, id, value };
    let count = |area, path| Effect::WithFilteredTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        condition: Condition::All {
            conditions: vec![
                Condition::ContextTargetIsCharacter,
                Condition::PathIs {
                    target: Target::ContextTarget,
                    path,
                },
            ],
        },
        effects: vec![write(X::TargetContext {
            field: TargetContextField::TargetIndex,
        })],
        empty_effects: vec![write(num(0.))],
    };
    let save = |key: &str| Effect::SetDynamicValue {
        key: key.into(),
        value: X::ScopedVariable { scope, id },
        target: Target::SelfUnit,
    };
    s.allies[0].actions[0].effects = vec![Effect::WithDynamicScope {
        scope,
        effects: vec![
            count(TargetArea::All, BattlePath::Hunt),
            save("visible"),
            count(TargetArea::AllIncludingUnselectable, BattlePath::Hunt),
            save("including_hidden"),
            count(TargetArea::AllIncludingUnselectable, BattlePath::Nihility),
            save("empty"),
        ],
    }];
    // 普通选区只有 c，放宽选区后有 b 和 c，最后一次空集覆盖前一次计数。
    let result = simulate(&s, 42).unwrap();
    let values = &state(&result, a).dynamic_values;
    for (key, expected) in [("visible", 1.), ("including_hidden", 2.), ("empty", 0.)] {
        close(
            values[&battle_core::variables::ValueKey::from(key)],
            expected,
        );
    }
}

#[test]
fn next_action_ranks_by_remaining_distance_over_speed_after_a_shift() {
    let (a, b, c, d) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    let mut s = scenario(
        vec![unit(a, 120.), unit(b, 90.), unit(c, 70.)],
        vec![vec![unit(d, 1.)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "choose",
        vec![
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Ally(c),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Advance {
                    fraction: 0.4,
                    target: Target::ContextTarget,
                }],
            },
            Effect::WithTargets {
                selection: TargetSelection {
                    exclude_self: true,
                    count: Some(1),
                    order: TargetOrder::NextAction,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Energy {
                    amount: 7.,
                    target: Target::ContextTarget,
                }],
            },
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, b).energy, 0.);
    close(state(&r, c).energy, 7.);
}

#[test]
fn summon_uses_its_own_audience_and_never_inherits_the_owners_basic_slot() {
    let owner = UnitId(0);
    let mut s = scenario(vec![unit(owner, 50.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    let mut profile = BattleProfile::new(1, None, Element::Ice);
    profile.enhanced_basics.push("shared".into());
    profile
        .audiences
        .insert("shared".into(), SkillAudience::Team);
    s.mechanics.battle_profiles.insert(owner, profile);
    s.allies[0].actions[0].id = "shared".into();
    let mut strike = action(
        "shared",
        vec![
            check(
                Condition::Audience {
                    audience: SkillAudience::Team,
                },
                2.,
            ),
            check(Condition::EnhancedBasic, 4.),
        ],
    );
    strike.kind = ActionKind::FollowUp;
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner,
        speed: 150.,
        action: strike,
    });
    close(state(&simulate(&s, 42).unwrap(), owner).energy, 2.);
}

#[test]
fn phase_replacement_rebinds_the_same_slot_to_the_new_basic() {
    let (hero, boss) = (UnitId(0), UnitId(1));
    let mut s = scenario(vec![unit(hero, 120.)], vec![vec![unit(boss, 100.)]]);
    s.max_actions = 2;
    s.allies[0].actions = vec![action(
        "finish",
        vec![crate::common::damage(5000., Target::AllEnemies)],
    )];
    let mut profile = BattleProfile::new(2, None, Element::Ice);
    profile.enhanced_basics.push("second".into());
    profile
        .audiences
        .insert("second".into(), SkillAudience::Team);
    s.mechanics.battle_profiles.insert(boss, profile);
    s.mechanics.enemy_phases.insert(
        boss,
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: Some(vec![action(
                "second",
                vec![
                    check(
                        Condition::Audience {
                            audience: SkillAudience::Team,
                        },
                        2.,
                    ),
                    check(Condition::EnhancedBasic, 4.),
                ],
            )]),
            clear_modifiers: false,
        }],
    );
    close(state(&simulate(&s, 42).unwrap(), boss).energy, 6.);
}

#[test]
fn different_tables_do_not_reuse_the_same_slot_as_action_identity() {
    let (hero, boss) = (UnitId(0), UnitId(1));
    let mut s = scenario(vec![unit(hero, 100.)], vec![vec![unit(boss, 120.)]]);
    s.max_actions = 3;
    s.allies[0].actions = vec![action(
        "strike",
        vec![crate::common::damage(5000., Target::AllEnemies)],
    )];
    let identity = X::Field {
        field: FieldValue::ActionIdentity,
    };
    s.mechanics
        .dynamic_values
        .insert(boss, [("prior".into(), 0.)].into());
    s.waves[0][0].actions = vec![action(
        "first",
        vec![Effect::SetDynamicValue {
            key: "prior".into(),
            target: Target::SelfUnit,
            value: identity.clone(),
        }],
    )];
    let previous = X::Variable {
        key: "prior".into(),
    };
    s.mechanics.enemy_phases.insert(
        boss,
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            clear_modifiers: false,
            actions: Some(vec![action(
                "second",
                vec![
                    check(
                        Condition::Compare {
                            left: previous.clone(),
                            comparison: Comparison::Greater,
                            right: num(0.),
                        },
                        1.,
                    ),
                    check(
                        Condition::Compare {
                            left: previous,
                            comparison: Comparison::NotEqual,
                            right: identity,
                        },
                        2.,
                    ),
                ],
            )]),
        }],
    );
    close(state(&simulate(&s, 42).unwrap(), boss).energy, 3.);
}

#[test]
fn skipped_summon_does_not_shift_other_action_profiles() {
    let owner = UnitId(1);
    let mut s = scenario(
        vec![unit(UnitId(0), 50.), unit(owner, 50.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
    ];
    s.mechanics.roster_only.insert(0);
    let mut profile = BattleProfile::new(2, None, Element::Ice);
    profile
        .audiences
        .insert("second".into(), SkillAudience::Team);
    s.mechanics.battle_profiles.insert(owner, profile);
    for (i, name) in ["first", "second"].into_iter().enumerate() {
        let mut strike = action(
            name,
            vec![check(
                Condition::Audience {
                    audience: SkillAudience::Team,
                },
                2.,
            )],
        );
        strike.kind = ActionKind::FollowUp;
        s.mechanics.traditional_summons.push(TraditionalSummon {
            id: name.into(),
            owner: UnitId(i),
            speed: 150.,
            action: strike,
        });
    }
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.summon_axes.len(), 1);
    close(state(&r, owner).energy, 2.);
}

#[test]
fn next_action_skips_dormant_units_even_with_default_area() {
    let (a, b) = (UnitId(0), UnitId(1));
    let mut s = scenario(
        vec![unit(a, 100.), unit(b, 200.)],
        vec![vec![unit(UnitId(2), 90.)]],
    );
    s.max_actions = 1;
    s.mechanics.inactive_turns.insert(b);
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::BattleStart,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                count: Some(1),
                order: TargetOrder::NextAction,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::Energy {
                amount: 7.,
                target: Target::ContextTarget,
            }],
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, a).energy, 7.);
    close(state(&r, b).energy, 0.);
    s.mechanics.inactive_turns.insert(a);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, a).energy, 0.);
    close(state(&r, b).energy, 0.);
}
