//! 合成场景。主目标为生命比例最低的 a，三个敌人依次占据 0、1、2 格。
use crate::common::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    engine::simulate,
    expression::{Expression as E, TargetContextField as C, TargetHealthField as H},
    mechanics::attributes::{Attribute, Read},
    model::*,
    modifiers::{ModifierDefinition, StackMode},
};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("skill", effects)];
    let mut enemies = vec![
        unit(UnitId(1), 1.),
        unit(UnitId(2), 1.),
        unit(UnitId(3), 1.),
    ];
    enemies[0].initial_hp = 500.;
    enemies[2].initial_hp = 800.;
    let mut s = scenario(vec![hero], vec![enemies]);
    s.max_actions = 1;
    s
}

fn num(value: f64) -> E {
    E::Constant { value }
}
fn context(field: C) -> E {
    E::TargetContext { field }
}
fn health(field: H) -> E {
    E::TargetHealth {
        target: Target::ContextTarget,
        field,
    }
}
fn attack(target: Target) -> E {
    E::TargetAttribute {
        target,
        stat: Attribute::Attack,
        read: Read::Total,
    }
}
fn add(left: E, right: E) -> E {
    E::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn times(left: E, factor: f64) -> E {
    E::Multiply {
        left: left.into(),
        right: num(factor).into(),
    }
}

fn hit(ratio: E, flat: E, hits: u8) -> Effect {
    Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio,
        flat,
        hits,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

#[test]
fn each_hit_reads_current_hp_and_uses_primary_distance_and_target_order() {
    // 三个目标倍率分别为 2、4、7。每段另扣该目标当前生命的 10%。
    let ratio = add(
        context(C::TargetIndex),
        add(context(C::IsPrimary), times(context(C::Distance), 2.)),
    );
    let s = scene(vec![hit(ratio, times(health(H::Hp), 0.1), 2)]);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 367.);
    close(state(&r, UnitId(2)).hp, 734.);
    close(state(&r, UnitId(3)).hp, 515.);
}

#[test]
fn repeated_draws_keep_their_ordinal_and_restore_outer_selection() {
    let mut s = scene(vec![Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![
            Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::Random,
                    repeat: true,
                    count: Some(3),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                // 友方池只有 hero，三次抽取必定重复命中同一实例。
                effects: vec![Effect::DynamicDamage {
                    scale: Scale::Attack,
                    ratio: context(C::TargetIndex),
                    flat: context(C::HitIndex),
                    hits: 2,
                    can_crit: false,
                    target: Target::ContextTarget,
                }],
            },
            Effect::DynamicEnergy {
                amount: add(
                    attack(Target::SelfUnit),
                    add(
                        context(C::TargetIndex),
                        add(attack(Target::AbilityTarget), attack(Target::ContextTarget)),
                    ),
                ),
                target: Target::ContextTarget,
            },
        ],
    }]);
    s.waves[0][0].stats.attack = 4.;
    s.waves[0][1].stats.attack = 6.;
    s.waves[0][2].stats.attack = 8.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 1000. - 3. * (23. + 43. + 63.));
    close(state(&r, UnitId(1)).energy, 19.);
    close(state(&r, UnitId(2)).energy, 22.);
    close(state(&r, UnitId(3)).energy, 25.);
}

#[test]
fn scoped_healing_and_stacks_use_each_recipient() {
    let mut s = scene(vec![
        damage(20., Target::AllEnemies),
        Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            effects: vec![
                Effect::DynamicHeal {
                    amount: add(health(H::AccumulatedHpLoss), times(health(H::MaxHp), 0.01)),
                    target: Target::ContextTarget,
                },
                Effect::AddModifier {
                    id: "mark".into(),
                    stacks: context(C::TargetIndex),
                    target: Target::ContextTarget,
                },
            ],
        },
    ]);
    s.waves[0][2].stats.max_hp = 1200.;
    s.mechanics.modifier_definitions.insert(
        "mark".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 3,
            lifetime: None,
            properties: vec![],
        },
    );
    let r = simulate(&s, 42).unwrap();
    for (id, hp, stacks) in [
        (UnitId(1), 510., 1),
        (UnitId(2), 1000., 2),
        (UnitId(3), 812., 3),
    ] {
        let u = state(&r, id);
        close(u.hp, hp);
        assert_eq!(u.modifiers[0].stacks, stacks);
    }
}

#[test]
fn elemental_hits_use_one_based_hit_index_and_target_panels() {
    let mut s = scene(vec![Effect::DynamicElementalDamage {
        scale: Scale::Attack,
        ratio: context(C::HitIndex),
        flat: times(health(H::RecoverableHpCap), 0.01),
        hits: 2,
        element: DamageElement::Fixed {
            element: Element::Fire,
        },
        attack_type: AttackType::Direct,
        can_crit: false,
        target: Target::AllEnemies,
    }]);
    for (id, resistance) in [
        (UnitId(0), 0.),
        (UnitId(1), 0.),
        (UnitId(2), 0.2),
        (UnitId(3), 0.5),
    ] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.)].into(),
                resistance: [(Element::Fire, resistance)].into(),
            },
        );
    }
    let r = simulate(&s, 42).unwrap();
    // 火伤基础量 20 + 30，分别按 0%、20%、50% 抗性结算。
    close(state(&r, UnitId(1)).hp, 450.);
    close(state(&r, UnitId(2)).hp, 960.);
    close(state(&r, UnitId(3)).hp, 775.);
}

#[test]
fn raw_and_elemental_toughness_use_per_target_amounts_and_weaknesses() {
    let mut s = scene(vec![
        Effect::DynamicToughness {
            amount: context(C::TargetIndex),
            target: Target::AllEnemies,
        },
        Effect::DynamicElementalToughness {
            amount: add(context(C::HitIndex), context(C::TargetIndex)),
            hits: 2,
            element: Element::Fire,
            ignore_weakness: 0.,
            efficiency: 1.,
            super_break: None,
            break_damage: BreakDamage {
                level_multiplier: 100.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target: Target::AllEnemies,
        },
    ]);
    for u in &mut s.waves[0] {
        u.stats.toughness_broken = false;
        s.mechanics.toughness.insert(u.id, 40.);
        s.mechanics.max_toughness.insert(u.id, 40.);
        let weak = if u.id == UnitId(2) {
            Element::Ice
        } else {
            Element::Fire
        };
        s.mechanics.natural_weaknesses.insert(u.id, vec![weak]);
    }
    let r = simulate(&s, 42).unwrap();
    // a、c 两段火削韧各加倍，b 只受基础削韧。
    close(state(&r, UnitId(1)).toughness, 29.);
    close(state(&r, UnitId(2)).toughness, 38.);
    close(state(&r, UnitId(3)).toughness, 19.);
}

#[test]
fn target_scope_ends_before_the_next_effect_and_selectors_are_checked() {
    let scope = Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![Effect::DynamicEnergy {
            amount: context(C::HitIndex),
            target: Target::SelfUnit,
        }],
    };
    let error = simulate(&scene(vec![scope]), 42).unwrap_err();
    assert!(error.contains("missing hit index"), "{error}");

    for (value, reason) in [
        (health(H::Hp), "missing context target"),
        (context(C::TargetIndex), "missing context target"),
        (
            attack(Target::EnemyRandomUniform),
            "unsupported expression target",
        ),
    ] {
        let s = scene(vec![
            hit(num(1.), num(0.), 1),
            Effect::DynamicEnergy {
                amount: value,
                target: Target::SelfUnit,
            },
        ]);
        let error = simulate(&s, 42).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn constant_parameters_match_fixed_damage() {
    let fixed = Effect::Damage {
        scale: Scale::Attack,
        ratio: 2.,
        flat: 5.,
        hits: 3,
        can_crit: false,
        target: Target::AllEnemies,
    };
    for effect in [fixed, hit(num(2.), num(5.), 3)] {
        let r = simulate(&scene(vec![effect]), 42).unwrap();
        for id in [UnitId(1), UnitId(2), UnitId(3)] {
            close(state(&r, id).accumulated_hp_loss, 75.);
        }
    }
}

#[test]
fn nested_aoe_numbers_its_own_targets_then_restores_the_outer_slot() {
    let s = scene(vec![Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot: 1,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![
            hit(context(C::TargetIndex), num(0.), 1),
            Effect::DynamicEnergy {
                amount: context(C::TargetIndex),
                target: Target::ContextTarget,
            },
        ],
    }]);
    let r = simulate(&s, 42).unwrap();
    // b 在群攻中排第二，返回外层后是唯一选中的目标。
    close(state(&r, UnitId(2)).hp, 980.);
    close(state(&r, UnitId(2)).energy, 1.);
}

#[test]
fn filtered_targets_use_candidate_order_then_number_the_sorted_selection() {
    let s = scene(vec![Effect::WithFilteredTargets {
        selection: TargetSelection {
            order: TargetOrder::HighestHp,
            count: Some(2),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        condition: Condition::Compare {
            left: context(C::TargetIndex),
            comparison: Comparison::NotEqual,
            right: num(2.),
        },
        effects: vec![Effect::DynamicEnergy {
            amount: context(C::TargetIndex),
            target: Target::ContextTarget,
        }],
        empty_effects: vec![],
    }]);
    let r = simulate(&s, 42).unwrap();
    // 先排除第二人，再按生命降序取两人，依次选中第三人、第一人。
    close(state(&r, UnitId(1)).energy, 2.);
    close(state(&r, UnitId(2)).energy, 0.);
    close(state(&r, UnitId(3)).energy, 1.);
}

#[test]
fn filtered_targets_keep_the_center_and_restore_outer_target_on_both_paths() {
    let energy = |amount| Effect::DynamicEnergy {
        amount,
        target: Target::ContextTarget,
    };
    let s = scene(vec![Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![
            Effect::WithFilteredTargets {
                selection: TargetSelection {
                    area: TargetArea::ContextSplash,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                condition: Condition::Compare {
                    left: health(H::Hp),
                    comparison: Comparison::Greater,
                    right: num(900.),
                },
                effects: vec![energy(add(context(C::Distance), context(C::TargetIndex)))],
                empty_effects: vec![energy(times(context(C::TargetIndex), 10.))],
            },
            energy(context(C::TargetIndex)),
        ],
    }]);
    let r = simulate(&s, 42).unwrap();
    // 两端各选中间一次。中间的两个邻人均被排除，空集分支按外层序号只回能一次。
    close(state(&r, UnitId(1)).energy, 1.);
    close(state(&r, UnitId(2)).energy, 2. + 20. + 2. + 2.);
    close(state(&r, UnitId(3)).energy, 3.);
}

#[test]
fn filtered_targets_report_invalid_conditions_and_unsupported_scoring() {
    let check = |condition, order, reason: &str| {
        let s = scene(vec![Effect::WithFilteredTargets {
            selection: TargetSelection {
                order,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            condition,
            effects: vec![],
            empty_effects: vec![],
        }]);
        let error = simulate(&s, 42).unwrap_err();
        assert!(error.contains(reason), "{error}");
    };
    check(
        Condition::Compare {
            left: context(C::HitIndex),
            comparison: Comparison::Greater,
            right: num(0.),
        },
        TargetOrder::Formation,
        "missing hit index",
    );
    check(
        Condition::GroupHitOwnedModifier {
            id: "missing_mark".into(),
            follow_up: false,
        },
        TargetOrder::Formation,
        "missing_mark",
    );
    check(
        Condition::HasSelectableEnemy,
        TargetOrder::BreakBlast {
            element: Element::Fire,
            prefer_lowest_hp: false,
        },
        "does not support BreakBlast",
    );
}

#[test]
fn advance_marks_use_the_new_selection_then_return_to_the_outer_target() {
    use battle_core::modifiers::{Property, PropertyChange};
    let advance = Effect::AdvanceWithSummons {
        target: Target::AllEnemies,
        excluded: vec![],
        after: Some("advanced".into()),
    };
    for nested in [true, false] {
        let mut s = scene(vec![
            if nested {
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::Slot {
                            row: BattleRow::Front,
                            slot: 1,
                        },
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![
                        advance.clone(),
                        Effect::DynamicEnergy {
                            amount: context(C::TargetIndex),
                            target: Target::ContextTarget,
                        },
                    ],
                }
            } else {
                advance.clone()
            },
            damage(100., Target::AllEnemies),
        ]);
        s.mechanics.modifier_definitions.insert(
            "advanced".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::Vulnerability,
                    value: times(context(C::TargetIndex), 0.1),
                }],
            },
        );
        let result = simulate(&s, 42).unwrap();
        // 新名单依次附加 10%、20%、30% 易伤。外层仅选中第二个敌人，序号为 1。
        for (i, hp) in [(1, 390.), (2, 880.), (3, 670.)] {
            close(state(&result, UnitId(i)).hp, hp);
        }
        close(
            state(&result, UnitId(2)).energy,
            if nested { 1. } else { 0. },
        );
    }
}

#[test]
fn split_in_targets_freezes_each_segment_and_reselects_for_the_next() {
    let mut s = scene(vec![hit(
        num(6.).split_in_targets(),
        num(30.).split_in_targets(),
        2,
    )]);
    s.waves[0][0].initial_hp = 20.;
    let r = simulate(&s, 42).unwrap();
    // 总基础量为 10 × 6 + 30。首段三人各 30，次段两人各 45。
    close(state(&r, UnitId(1)).hp, 0.);
    for id in [UnitId(2), UnitId(3)] {
        close(state(&r, id).accumulated_hp_loss, 75.);
    }
}

#[test]
fn split_in_targets_distinguishes_recorded_hits_from_selectable_survivors() {
    let share = Effect::TrueDamage {
        amount: num(120.).split_in_targets(),
        target: Target::ContextTarget,
    };
    let recorded = Effect::ForEachAttackTarget {
        effects: vec![share.clone()],
    };
    let survivors = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::AttackTargets,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![share],
    };
    for (follow_up, extra) in [(recorded, 60.), (survivors, 120.)] {
        let mut s = scene(vec![Effect::WithTargets {
            selection: TargetSelection {
                count: Some(2),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(30., Target::ContextTarget)],
        }]);
        s.waves[0][0].initial_hp = 20.;
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::AfterAttack,
            vec![follow_up],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 0.);
        close(state(&r, UnitId(2)).hp, 970. - extra);
        close(state(&r, UnitId(3)).hp, 800.);
    }
}

#[test]
fn split_in_targets_keeps_filtered_slots_when_a_nested_effect_removes_one() {
    let s = scene(vec![Effect::WithFilteredTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        condition: Condition::Compare {
            left: health(H::Hp),
            comparison: Comparison::Less,
            right: num(1000.),
        },
        effects: vec![
            // 内层选中一人并使其退场。回到外层仍按最初入选的两人计算。
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Slot {
                        row: BattleRow::Front,
                        slot: 2,
                    },
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![Effect::TrueDamage {
                    amount: num(900.).split_in_targets(),
                    target: Target::ContextTarget,
                }],
            },
            Effect::DynamicDamage {
                scale: Scale::Attack,
                ratio: num(4.).split_in_targets(),
                flat: num(0.),
                hits: 1,
                can_crit: false,
                target: Target::ContextTarget,
            },
        ],
        empty_effects: vec![],
    }]);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 480.);
    close(state(&r, UnitId(2)).hp, 1000.);
    close(state(&r, UnitId(3)).hp, 0.);
}
