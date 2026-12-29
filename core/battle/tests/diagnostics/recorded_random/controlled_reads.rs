//! 受控普攻首次读取主目标的时点与随机记录。
use super::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    expression::{TargetContextField, TargetHealthField},
};

fn gate(condition: Condition) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![damage(10., Target::AbilityTarget)],
        else_effects: vec![damage(1., Target::AbilityTarget)],
    }
}

fn energy_from_hp(target: Target) -> Effect {
    Effect::DynamicEnergy {
        target: Target::SelfUnit,
        amount: Expression::Multiply {
            left: Box::new(Expression::TargetHealth {
                target,
                field: TargetHealthField::Hp,
            }),
            right: Box::new(Expression::Constant { value: 0.05 }),
        },
    }
}

#[test]
fn filtered_effects_keep_the_explicit_or_lazily_bound_center() {
    let filtered = |area, field| Effect::WithFilteredTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        condition: Condition::SameUnit {
            left: Target::ContextTarget,
            right: Target::AbilityTarget,
        },
        effects: vec![Effect::DynamicEnergy {
            target: Target::SelfUnit,
            amount: Expression::TargetContext { field },
        }],
        empty_effects: vec![],
    };
    for effect in [
        filtered(TargetArea::All, TargetContextField::IsPrimary),
        // 从第一人扩散到第二人时才选中第二人为动作主目标，距离仍从第一人计算。
        Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            effects: vec![filtered(
                TargetArea::ContextSplash,
                TargetContextField::Distance,
            )],
        },
    ] {
        let s = controlled_strike(vec![effect]);
        let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
        assert_eq!(report["units"][0]["energy"], 1.);
    }
}

#[test]
fn filter_and_children_measure_distance_from_the_first_draw() {
    let distance = Expression::TargetContext {
        field: TargetContextField::Distance,
    };
    let s = controlled_strike(vec![Effect::WithFilteredTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        condition: Condition::Any {
            conditions: vec![
                Condition::SameUnit {
                    left: Target::ContextTarget,
                    right: Target::AbilityTarget,
                },
                Condition::Compare {
                    left: distance.clone(),
                    comparison: Comparison::Equal,
                    right: Expression::Constant { value: 1. },
                },
            ],
        },
        effects: vec![Effect::DynamicEnergy {
            target: Target::ContextTarget,
            amount: distance,
        }],
        empty_effects: vec![],
    }]);
    // 主目标在前时由下一位候选读距离，在后时由首位候选在同一条件内读距离。
    for (primary, neighbor) in [(1, 2), (2, 1)] {
        let report = run(&s, controlled_script(&[UnitId(primary)]), 1).unwrap();
        assert_eq!(report["units"][primary]["energy"], 0.);
        assert_eq!(report["units"][neighbor]["energy"], 1.);
    }
}

#[test]
fn a_childs_first_read_binds_every_occurrence_and_its_enclosing_scope() {
    let selection = TargetSelection::new(TargetSide::Opposing);
    let read = Effect::Conditional {
        condition: Condition::SameUnit {
            left: Target::ContextTarget,
            right: Target::AbilityTarget,
        },
        then_effects: vec![Effect::Energy {
            target: Target::ContextTarget,
            amount: 10.,
        }],
        else_effects: vec![],
    };
    let primary = Effect::DynamicEnergy {
        target: Target::ContextTarget,
        amount: Expression::TargetContext {
            field: TargetContextField::IsPrimary,
        },
    };
    let distance = Effect::DynamicEnergy {
        target: Target::ContextTarget,
        amount: Expression::TargetContext {
            field: TargetContextField::Distance,
        },
    };
    // 内层仅遍历施放者，在外层读取距离时仍须沿用内层触发的首次选敌。
    let nested = Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects: vec![read.clone()],
    };
    for effect in [
        Effect::WithFilteredTargets {
            selection,
            condition: Condition::HasLivingEnemy,
            effects: vec![read.clone(), primary.clone(), distance.clone()],
            empty_effects: vec![],
        },
        Effect::WithTargets {
            selection,
            effects: vec![nested, distance, read, primary],
        },
    ] {
        let s = controlled_strike(vec![effect]);
        for (center, neighbor) in [(1, 2), (2, 1)] {
            let report = run(&s, controlled_script(&[UnitId(center)]), 1).unwrap();
            assert_eq!(report["units"][center]["energy"], 11.);
            assert_eq!(report["units"][neighbor]["energy"], 1.);
        }
    }
}

#[test]
fn health_expression_reads_the_taunt_before_damage() {
    let mut s = controlled_strike(vec![
        energy_from_hp(Target::AbilityTarget),
        damage(10., Target::AbilityTarget),
    ]);
    force_taunt(&mut s, UnitId(2));
    let report = run(&s, controlled_script(&[]), 1).unwrap();
    assert_eq!(report["units"][0]["energy"], 50.);
    assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
}

#[test]
fn weakness_condition_reads_the_primary_before_choosing_a_branch() {
    let mut s = controlled_strike(vec![gate(Condition::AbilityTargetHasWeakness {
        element: Element::Fire,
    })]);
    s.mechanics.natural_weaknesses = [
        (UnitId(1), vec![Element::Wind]),
        (UnitId(2), vec![Element::Fire]),
    ]
    .into();
    force_taunt(&mut s, UnitId(2));
    let report = run(&s, controlled_script(&[]), 1).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
}

#[test]
fn explicit_attack_reads_toughness_after_attack_start() {
    let mut s = controlled_strike(vec![
        Effect::AttackInstance {
            effects: vec![gate(Condition::ToughnessBroken {
                target: Target::AbilityTarget,
            })],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(2., Target::AbilityTarget),
    ]);
    force_taunt(&mut s, UnitId(2));
    let report = run(&s, controlled_script(&[]), 1).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 10., false), (UnitId(2), 2., false)]
    );
}

#[test]
fn nested_comparison_and_later_hits_share_one_draw() {
    let s = controlled_strike(vec![
        gate(Condition::All {
            conditions: vec![
                Condition::HasSelectableEnemy,
                Condition::Not {
                    condition: Box::new(Condition::Compare {
                        left: Expression::TargetHealth {
                            target: Target::AbilityTarget,
                            field: TargetHealthField::Hp,
                        },
                        comparison: Comparison::Less,
                        right: Expression::Constant { value: 750. },
                    }),
                },
            ],
        }),
        energy_from_hp(Target::AbilityTarget),
        damage(100., Target::EnemyRandomUniform),
    ]);
    let report = run(&s, controlled_script(&[UnitId(2), UnitId(1)]), 1).unwrap();
    assert_eq!(report["units"][0]["energy"], 49.5);
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 10., false), (UnitId(1), 100., false)]
    );
}

#[test]
fn skipped_reads_and_self_values_leave_the_first_draw_for_reselection() {
    let s = controlled_strike(vec![
        Effect::Conditional {
            condition: Condition::Any {
                conditions: vec![
                    Condition::HasSelectableEnemy,
                    Condition::ToughnessBroken {
                        target: Target::AbilityTarget,
                    },
                ],
            },
            then_effects: vec![energy_from_hp(Target::SelfUnit)],
            else_effects: vec![energy_from_hp(Target::AbilityTarget)],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyRandomUniform,
        },
        damage(10., Target::AbilityTarget),
    ]);
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(report["units"][0]["energy"], 50.);
    assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
}

#[test]
fn skipped_damage_preserves_the_first_target_draw() {
    let s = controlled_strike(vec![
        Effect::AttackInstance {
            effects: vec![Effect::DerivedDamage {
                source: Target::SelfUnit,
                amount: Expression::Constant { value: 0. },
                final_formula: FinalFormulaType::ByBaseDamage,
                target: Target::AbilityTarget,
            }],
        },
        Effect::TrueDamage {
            amount: Expression::Constant { value: 0. },
            target: Target::AbilityTarget,
        },
        Effect::Detonate {
            ratio: 0.,
            element: None,
            target: Target::AbilityTarget,
        },
        damage(100., Target::EnemyRandomUniform),
    ]);
    let report = run(&s, controlled_script(&[UnitId(2)]), 3).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(2), 100., false)]);
}

#[test]
fn healer_reference_uses_the_same_draw_as_the_hit() {
    let mut s = controlled_strike(vec![
        Effect::HealBy {
            healer: Target::AbilityTarget,
            amount: Expression::Constant { value: 20. },
            target: Target::SelfUnit,
        },
        damage(10., Target::AbilityTarget),
    ]);
    s.allies[0].initial_hp = 800.;
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(report["units"][0]["hp"], 820.);
    assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
}

#[test]
fn listener_and_short_circuited_operand_leave_selection_to_the_branch() {
    let mut s = controlled_strike(vec![
        Effect::AttackInstance {
            effects: vec![Effect::Conditional {
                condition: Condition::SameUnit {
                    left: Target::OwnedMemosprite,
                    right: Target::AbilityTarget,
                },
                then_effects: vec![],
                else_effects: vec![
                    Effect::SelectNextEnemy {
                        target: Target::EnemyLowestHp,
                    },
                    energy_from_hp(Target::AbilityTarget),
                    damage(10., Target::AbilityTarget),
                ],
            }],
        },
        damage(100., Target::EnemyRandomUniform),
    ]);
    s.mechanics.register_trigger(trigger(
        BattleEvent::AttackStart,
        vec![Effect::Conditional {
            condition: Condition::IsNormalEnemy {
                target: Target::AbilityTarget,
            },
            then_effects: vec![energy_from_hp(Target::AbilityTarget)],
            else_effects: vec![],
        }],
    ));
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(report["units"][0]["energy"], 25.);
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 10., false), (UnitId(2), 100., false)]
    );
}

#[test]
fn recipient_expression_draws_for_the_casters_action_slot() {
    let mut s = controlled_strike(vec![
        Effect::SetDynamicValue {
            key: "primary".into(),
            target: Target::AllEnemies,
            value: Expression::Instance {
                target: Target::AbilityTarget,
            },
        },
        Effect::DynamicEnergy {
            target: Target::SelfUnit,
            amount: Expression::TargetVariable {
                target: Target::AbilityTarget,
                key: "primary".into(),
                default: 0.,
            },
        },
        damage(10., Target::AbilityTarget),
    ]);
    s.allies[0].actions.insert(
        0,
        Action {
            sp_cost: 1,
            ..action("unavailable", vec![damage(100., Target::AbilityTarget)])
        },
    );
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    // 实例编号从 1 开始，命中 2 号应读到 3。
    assert_eq!(report["units"][0]["energy"], 3.);
    assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
}

#[test]
fn borrowed_panel_element_uses_the_casters_primary() {
    let mut s = controlled_strike(vec![
        Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::All,
            effects: vec![Effect::AdditionalDamage {
                from_context: true,
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 1. },
                element: DamageElement::Unit {
                    target: Target::AbilityTarget,
                },
                attack_type: AttackType::Pursued,
                can_crit: false,
                target: Target::ActionCaster,
                counts_as_hit: false,
            }],
        },
        damage(10., Target::AbilityTarget),
    ]);
    s.mechanics
        .battle_profiles
        .insert(UnitId(2), BattleProfile::new(2, None, Element::Fire));
    neutral_elements(&mut s);
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(report["units"][0]["hp"], 998.);
    assert_eq!(report["units"][1]["hp"], 500.);
    assert_eq!(report["units"][2]["hp"], 990.);
}

fn neutral_elements(s: &mut Scenario) {
    for id in [UnitId(0), UnitId(1), UnitId(2)] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: Element::ALL.map(|element| (element, 0.)).into(),
                resistance: Element::ALL.map(|element| (element, 0.)).into(),
            },
        );
    }
}

#[test]
fn additional_damage_binds_before_random_element() {
    let mut s = controlled_strike(vec![Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 1. },
        element: DamageElement::RandomAll,
        attack_type: AttackType::Pursued,
        can_crit: false,
        target: Target::AbilityTarget,
        counts_as_hit: false,
    }]);
    neutral_elements(&mut s);
    let mut script = controlled_script(&[UnitId(2)]);
    script["random_outcomes"].as_array_mut().unwrap().push(draw(
        Some(0),
        "strike",
        json!({"kind":"damage_element","element":"fire"}),
    ));
    let report = run(&s, script, 1).unwrap();
    assert_eq!(report["units"][2]["hp"], 999.);
}
