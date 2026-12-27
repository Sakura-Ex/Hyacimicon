//! 连携的原出手者被召回或失去行动权限后，跳过后续目标、段和效果。
use super::*;
#[cfg(feature = "diagnostics")]
use serde_json::json;

// 严格回放只提供中断前的随机结果。多抽一次即为失败。
#[cfg(feature = "diagnostics")]
fn replay_joint(
    s: &Scenario,
    actor: UnitId,
    target: Option<UnitId>,
    rolls: &[serde_json::Value],
) -> BattleResult {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap()).unwrap();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version":1,
        "steps":[
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"normal_turn","choice":{"kind":"action","actor":actor,"action":"joint","target":target}}
        ],
        "random_outcomes":rolls
    })).unwrap();
    replay(&file, 42, &script).unwrap().battle_result().clone()
}

#[test]
fn recall_before_damage_cancels_the_pending_linked_hit_and_break() {
    let break_damage = BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    };
    let reduction = Effect::DynamicElementalToughness {
        amount: Expression::Constant { value: 10. },
        hits: 1,
        element: Element::Wind,
        ignore_weakness: 1.,
        efficiency: 0.,
        super_break: None,
        break_damage,
        target: Target::AbilityTarget,
    };
    let additional = Effect::AdditionalBreakDamage {
        element: Element::Wind,
        ratio: Expression::Constant { value: 1. },
        break_damage,
        target: Target::AbilityTarget,
    };
    use BattleEvent::{BeforeBreak, BeforeDamage};
    let formula = |final_formula| Effect::FormulaDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 10. },
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Direct,
        final_formula,
        can_crit: false,
        target: Target::AbilityTarget,
    };
    for (event, owner, effect) in [
        (
            BeforeDamage,
            UnitId(2),
            formula(FinalFormulaType::ByBaseDamage),
        ),
        (
            BeforeDamage,
            UnitId(2),
            formula(FinalFormulaType::ByPureDamage),
        ),
        (BeforeDamage, UnitId(2), damage(10., Target::AbilityTarget)),
        (BeforeBreak, UnitId(1), reduction.clone()),
        (BeforeDamage, UnitId(2), reduction),
        (BeforeDamage, UnitId(2), additional),
    ] {
        let mut s = joint(vec![linked(vec![effect])]);
        s.waves[0][0].stats.toughness_broken = false;
        s.mechanics.toughness.insert(UnitId(1), 10.);
        s.mechanics.max_toughness.insert(UnitId(1), 20.);
        s.mechanics.triggers.push(hook(
            UnitId(0),
            event,
            Some(owner),
            vec![
                Effect::DismissMemosprite { id: UnitId(2) },
                Effect::SummonMemosprite { id: UnitId(2) },
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, UnitId(2)).alive);
        assert!(state(&r, UnitId(3)).alive);
        let enemy = state(&r, UnitId(1));
        close(enemy.hp, 1000.);
        close(enemy.toughness, 10.);
        assert!(!enemy.toughness_broken);
    }
}

#[test]
fn recall_in_the_first_hit_does_not_pass_remaining_segments_to_a_replacement() {
    let mut fixed = damage(10., Target::AbilityTarget);
    let Effect::Damage { hits, .. } = &mut fixed else {
        unreachable!()
    };
    *hits = 2;
    let dynamic = Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        hits: 2,
        can_crit: false,
        target: Target::AbilityTarget,
    };
    let bounce = Effect::DynamicBounce {
        selection: battle_core::model::BounceSelection::BoundFirst,
        hits: battle_core::expression::Expression::Constant { value: 2. },
        repeat_factor: 1.,
        effects: vec![damage(10., Target::ContextTarget)],
    };
    let nested = Effect::AttackInstance {
        effects: vec![
            damage(10., Target::AllEnemies),
            damage(1., Target::AbilityTarget),
        ],
    };
    for hit in [fixed, dynamic, bounce, nested] {
        let mut s = joint_with_sprite(
            UnitId(3),
            vec![linked_to(
                UnitId(3),
                vec![hit, energy(10., Target::ActionCaster)],
            )],
        );
        s.max_actions = 1;
        s.waves[0].push(unit(UnitId(2), 1.));
        s.mechanics.triggers.push(Trigger {
            uses: 1,
            ..hook(
                UnitId(0),
                BattleEvent::Hit,
                Some(UnitId(3)),
                vec![
                    Effect::DismissMemosprite { id: UnitId(3) },
                    Effect::SummonMemosprite { id: UnitId(3) },
                ],
            )
        });
        #[cfg(not(feature = "diagnostics"))]
        let r = simulate(&s, 42).unwrap();
        #[cfg(feature = "diagnostics")]
        let r = replay_joint(&s, UnitId(0), Some(UnitId(1)), &[]);
        let sprites: Vec<_> = r
            .units
            .iter()
            .filter(|u| [UnitId(3), UnitId(4)].contains(&u.id))
            .map(|u| (u.id, u.alive))
            .collect();
        assert_eq!(sprites, [(UnitId(3), false), (UnitId(4), true)]);
        close(state(&r, UnitId(2)).hp, 1000.);
        close(state(&r, UnitId(1)).hp, 990.);
        close(state(&r, UnitId(0)).energy, 0.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn recall_on_break_stops_before_a_second_random_toughness_draw() {
    let mut s = joint_with_sprite(
        UnitId(3),
        vec![linked_to(
            UnitId(3),
            vec![Effect::DynamicElementalToughness {
                amount: Expression::Constant { value: 10. },
                hits: 2,
                element: Element::Wind,
                ignore_weakness: 1.,
                efficiency: 0.,
                super_break: None,
                break_damage: BreakDamage {
                    level_multiplier: 100.,
                    stance_unit: 10.,
                    break_effect: 0.,
                },
                target: Target::EnemyRandomUniform,
            }],
        )],
    );
    s.max_actions = 1;
    s.waves[0][0].stats.toughness_broken = false;
    s.waves[0].push(unit(UnitId(2), 1.));
    s.mechanics.toughness.insert(UnitId(1), 10.);
    s.mechanics.max_toughness.insert(UnitId(1), 20.);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::Break,
        Some(UnitId(1)),
        vec![
            Effect::DismissMemosprite { id: UnitId(3) },
            Effect::SummonMemosprite { id: UnitId(3) },
        ],
    ));
    let r = replay_joint(
        &s,
        UnitId(0),
        None,
        &[
            json!({"step":1,"actor":3,"action":"joint","result":{"kind":"uniform_enemy","target":1}}),
        ],
    );
    close(state(&r, UnitId(1)).hp, 850.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn interrupted_chance_does_not_roll_for_later_targets_or_repeated_scopes() {
    let mut s = joint_with_sprite(
        UnitId(3),
        vec![linked_to(
            UnitId(3),
            vec![Effect::Repeat {
                count: Expression::Constant { value: 3. },
                effects: vec![Effect::WithTargets {
                    selection: TargetSelection::new(TargetSide::Opposing),
                    effects: vec![Effect::Chance {
                        chance: Chance::Fixed(0.5),
                        target: Target::AllEnemies,
                        effects: vec![
                            damage(10., Target::ContextTarget),
                            damage(20., Target::EnemyRandomUniform),
                        ],
                    }],
                }],
            }],
        )],
    );
    s.max_actions = 1;
    s.waves[0].push(unit(UnitId(2), 1.));
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::Hit,
        Some(UnitId(3)),
        vec![Effect::DismissMemosprite { id: UnitId(3) }],
    ));
    let r = replay_joint(
        &s,
        UnitId(0),
        None,
        &[
            json!({"step":1,"actor":3,"action":"joint","result":{"kind":"effect_chance","target":1,"success":true}}),
        ],
    );
    close(state(&r, UnitId(1)).hp, 990.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

#[test]
fn retiring_the_source_in_a_recipient_callback_cancels_later_recipients() {
    let target = Target::AllAllies;
    for (event, effect) in [
        (BattleEvent::EnergyGained, energy(10., target)),
        (
            BattleEvent::Heal,
            Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 10.,
                target,
            },
        ),
        (
            BattleEvent::HpLost,
            Effect::ConsumeHp {
                cost: HpCost::Current { ratio: 0.1 },
                minimum_hp: 1.,
                target,
            },
        ),
        (
            BattleEvent::ShieldGained,
            Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 10.,
                max_total: 100.,
                duration_turns: 2,
                target,
            },
        ),
    ] {
        let mut s = joint_with_sprite(UnitId(3), vec![linked_to(UnitId(3), vec![effect])]);
        s.allies[0].initial_hp = 500.;
        let mut later = unit(UnitId(1), 1.);
        later.initial_hp = 500.;
        s.allies.push(later);
        crate::common::number_enemies(&mut s);
        s.mechanics.triggers.push(Trigger {
            uses: 1,
            ..hook(
                UnitId(0),
                event,
                None,
                vec![Effect::DismissMemosprite { id: UnitId(3) }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, UnitId(3)).alive, "{event:?}");
        let later = state(&r, UnitId(1));
        assert_eq!(
            (later.hp, later.energy, later.shield),
            (500., 0., 0.),
            "{event:?}"
        );
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_linked_source_that_loses_permission_stops_rolling_group_status_chances() {
    let mut s = joint(vec![]);
    s.max_actions = 1;
    s.allies[0].stats.speed = 1.;
    let lock = crate::common::restrict_turn(
        &mut s,
        "lock",
        Permission::Action,
        Target::AllAllies,
        Some(Chance::Fixed(0.5)),
    );
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.stats.speed = 200.;
    sprite.actions = vec![action("joint", vec![linked(vec![lock])])];
    let r = replay_joint(
        &s,
        UnitId(2),
        None,
        &[
            json!({"step":1,"actor":0,"action":"joint","result":{"kind":"effect_chance","target":0,"success":true}}),
        ],
    );
    assert_eq!(state(&r, UnitId(0)).modifiers.len(), 1);
    assert!(state(&r, UnitId(2)).modifiers.is_empty());
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_nested_attack_start_can_recall_the_source_before_element_and_target_rolls() {
    let mut fixed = quantum(0.1);
    if let Effect::ElementalDamage { element, .. } = &mut fixed {
        *element = DamageElement::RandomAll;
    }
    let dynamic = Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        hits: 2,
        can_crit: false,
        target: Target::EnemyRandomUniform,
    };
    for effect in [fixed, dynamic] {
        let mut s = joint_with_sprite(
            UnitId(3),
            vec![linked_to(
                UnitId(3),
                vec![Effect::AttackInstance {
                    effects: vec![effect],
                }],
            )],
        );
        s.max_actions = 1;
        s.waves[0].push(unit(UnitId(2), 1.));
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::AttackStart,
            Some(UnitId(3)),
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: Expression::Event {
                        field: EventValue::AttackId,
                    },
                    comparison: Comparison::Equal,
                    right: Expression::Constant { value: 2. },
                },
                then_effects: vec![Effect::DismissMemosprite { id: UnitId(3) }],
                else_effects: vec![],
            }],
        ));
        let r = replay_joint(&s, UnitId(0), None, &[]);
        assert!(!state(&r, UnitId(3)).alive);
        close(state(&r, UnitId(1)).hp, 1000.);
        close(state(&r, UnitId(2)).hp, 1000.);
    }
}

fn early_super_break(amount: f64, hits: u8) -> Scenario {
    let mut s = joint(vec![]);
    let grant = war_buff(&mut s, "early", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("early")
        .unwrap()
        .properties = [Property::SuperBreakBeforeBreak, Property::SkillSuperBreak]
        .into_iter()
        .map(|property| PropertyChange {
            property,
            value: Expression::Constant { value: 1. },
        })
        .collect();
    s.allies[0].actions[0].effects = vec![linked(vec![
        grant,
        Effect::DynamicElementalToughness {
            amount: Expression::Constant { value: amount },
            hits,
            element: Element::Wind,
            ignore_weakness: 1.,
            efficiency: 0.,
            super_break: None,
            break_damage: BreakDamage {
                level_multiplier: 100.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target: Target::AbilityTarget,
        },
    ])];
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 20.);
    s.mechanics.max_toughness.insert(UnitId(1), 20.);
    s
}

#[test]
fn recall_on_second_reduction_keeps_only_the_first_group_super_break() {
    let mut s = early_super_break(10., 2);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BeforeBreak,
        Some(UnitId(1)),
        vec![Effect::DismissMemosprite { id: UnitId(2) }],
    ));
    let r = simulate(&s, 42).unwrap();
    let enemy = state(&r, UnitId(1));
    close(enemy.toughness, 10.);
    close(enemy.hp, 910.);
}

#[test]
fn recall_before_extra_break_keeps_conversion_for_the_committed_segment() {
    let mut s = early_super_break(20., 1);
    s.mechanics.toughness.insert(UnitId(1), 10.);
    let mut gauge = war_buff(&mut s, "gauge", &[]);
    if let Effect::AddModifier { target, .. } = &mut gauge {
        *target = Target::AllEnemies;
    }
    s.mechanics
        .modifier_definitions
        .get_mut("gauge")
        .unwrap()
        .properties = [
        (Property::MultiToughnessRatio, 0.25),
        (Property::MultiToughnessCount, 3.),
        (Property::MultiToughnessIncrement, 2.),
        (Property::MultiToughnessMaxRatio, 0.5),
    ]
    .into_iter()
    .map(|(property, value)| PropertyChange {
        property,
        value: Expression::Constant { value },
    })
    .collect();
    s.allies[0].actions[0].effects.insert(0, gauge);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BeforeBreak,
        Some(UnitId(1)),
        vec![Effect::Conditional {
            condition: Condition::ToughnessBroken {
                target: Target::EventTarget,
            },
            then_effects: vec![Effect::DismissMemosprite { id: UnitId(2) }],
            else_effects: vec![],
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    let enemy = state(&r, UnitId(1));
    assert!(!state(&r, UnitId(2)).alive);
    close(enemy.exo_toughness, 5.);
    // 同一段已击破主条，完整的 20 点削韧应转化一次。
    s.mechanics
        .modifier_definitions
        .get_mut("early")
        .unwrap()
        .properties
        .pop();
    let baseline = simulate(&s, 42).unwrap();
    close(state(&baseline, UnitId(1)).hp - enemy.hp, 200.);
}
