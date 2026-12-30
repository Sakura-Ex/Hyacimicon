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
        nonlethal: false,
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

fn fire_dot(target: Target) -> Effect {
    Effect::DotAttack {
        element: Element::Fire,
        ratio: 1.,
        target,
    }
}

fn observe_dot_attack(s: &mut Scenario) {
    use BattleEvent::{AttackCompleted, BattleStart, BeforeDotHit, DamageResolved};

    let owner = UnitId(0);
    let sprite = s.mechanics.memosprites[0].unit.id;
    for id in (0..=sprite.index()).map(UnitId) {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.)].into(),
                resistance: [(Element::Fire, 0.)].into(),
            },
        );
    }
    for enemy in &s.waves[0] {
        s.mechanics
            .natural_weaknesses
            .insert(enemy.id, vec![Element::Ice]);
    }
    let hidden = Effect::SetHiddenWeakness {
        element: Some(Element::Fire),
        target: Target::AllEnemies,
    };
    let record = |key: &str, field| Effect::SetDynamicValue {
        key: key.into(),
        target: Target::SelfUnit,
        value: Expression::Event { field },
    };
    let totals = vec![
        record("hits", EventValue::HitIndex),
        record("targets", EventValue::TargetCount),
    ];
    // 每次命中前回调给目标 1 点能量，每份实际伤害给主人 1 点能量。
    s.mechanics.triggers.extend([
        hook(owner, BattleStart, None, vec![hidden]),
        hook(
            owner,
            BeforeDotHit,
            None,
            vec![energy(1., Target::EventTarget)],
        ),
        hook(
            owner,
            DamageResolved,
            None,
            vec![energy(1., Target::SelfUnit)],
        ),
        hook(owner, AttackCompleted, Some(sprite), totals),
    ]);
}

fn assert_dot_totals(r: &BattleResult, hits: f64, resolved: f64) {
    let owner = state(r, UnitId(0));
    close(owner.energy, resolved);
    close(owner.dynamic_values[&"hits".into()], hits);
    close(owner.dynamic_values[&"targets".into()], hits);
}

#[test]
fn recall_cancels_linked_dot_before_the_next_callback_or_damage() {
    use BattleEvent::{
        AfterBeingAttacked, BeforeBeingAttacked, BeforeDamage, BeforeDotHit, BeforeFirstHit,
        BeforeGroupHit,
    };
    // BeforeDamage 记 10 点，BeforeDotHit 记 1 点。召回后不再进入下一项回调。
    for (event, callbacks) in [
        (BeforeGroupHit, 0.),
        (BeforeFirstHit, 0.),
        (BeforeBeingAttacked, 2.),
        (BeforeDamage, 10.),
        (BeforeDotHit, 11.),
    ] {
        for replace in [false, true] {
            let mut s = joint(vec![linked(vec![fire_dot(Target::AbilityTarget)])]);
            observe_dot_attack(&mut s);
            let mut effects = vec![Effect::DismissMemosprite { id: UnitId(2) }];
            if replace {
                effects.push(summon());
            }
            let owner = UnitId(0);
            let enemy = UnitId(1);
            // 受击响应由敌人本人触发。主人在敌人回能事件里召回自己的忆灵。
            let recall = if event == BeforeBeingAttacked {
                s.mechanics.triggers.push(hook(
                    enemy,
                    event,
                    None,
                    vec![energy(2., Target::SelfUnit)],
                ));
                hook(owner, BattleEvent::EnergyGained, Some(enemy), effects)
            } else {
                hook(owner, event, None, effects)
            };
            s.mechanics.triggers.extend([
                hook(
                    owner,
                    BeforeDamage,
                    None,
                    vec![energy(10., Target::EventTarget)],
                ),
                recall,
                hook(
                    enemy,
                    AfterBeingAttacked,
                    None,
                    vec![energy(20., Target::SelfUnit)],
                ),
            ]);
            let r = simulate(&s, 42).unwrap();
            assert!(!state(&r, UnitId(2)).alive, "{event:?} replace={replace}");
            assert_eq!(r.units.len(), if replace { 4 } else { 3 });
            if replace {
                assert!(state(&r, UnitId(3)).alive);
            }
            let enemy = state(&r, UnitId(1));
            close(enemy.hp, 1000.);
            close(enemy.energy, callbacks);
            assert_eq!(
                enemy.weaknesses.as_ref().unwrap().all,
                [Element::Ice].into()
            );
            assert_dot_totals(&r, 0., 0.);
        }
    }
}

#[test]
fn linked_dot_recall_keeps_only_prior_hits_and_their_shares() {
    let sprite = UnitId(3);
    let guard = UnitId(2);
    let strike = linked_to(sprite, vec![fire_dot(Target::AllEnemies)]);
    let mut s = joint_with_sprite(sprite, vec![strike]);
    s.waves[0].push(unit(guard, 1.));
    observe_dot_attack(&mut s);
    war_buff(&mut s, "share", &[]);
    s.mechanics.damage_shares.insert("share".into(), 0.5);
    let share = Effect::AddModifier {
        id: "share".into(),
        target: Target::AllAllies,
        stacks: Expression::Constant { value: 1. },
    };
    s.mechanics
        .triggers
        .push(hook(guard, BattleEvent::BattleStart, None, vec![share]));

    // 首个目标的 10 点由两人均摊，第二个目标受击前召回时保留这两份伤害。
    for (interrupted, hp, hits) in [(UnitId(1), 1000., 0.), (guard, 995., 1.)] {
        let mut s = s.clone();
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::BeforeDotHit,
            Some(interrupted),
            vec![
                Effect::DismissMemosprite { id: sprite },
                Effect::SummonMemosprite { id: sprite },
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, sprite).alive);
        assert!(state(&r, UnitId(4)).alive);
        for id in [UnitId(1), guard] {
            let enemy = state(&r, id);
            close(enemy.hp, hp);
            let visible = &enemy.weaknesses.as_ref().unwrap().all;
            assert_eq!(
                visible.contains(&Element::Fire),
                id == UnitId(1) && interrupted == guard
            );
        }
        close(state(&r, guard).energy, hits);
        assert_dot_totals(&r, hits, 2. * hits);
    }
}

#[test]
fn a_new_linked_dot_uses_the_replacement_after_recall() {
    let strike = linked(vec![fire_dot(Target::AbilityTarget)]);
    let mut s = joint(vec![strike.clone(), strike]);
    observe_dot_attack(&mut s);
    let replace = vec![Effect::DismissMemosprite { id: UnitId(2) }, summon()];
    s.mechanics.triggers.push(Trigger {
        uses: 1,
        ..hook(UnitId(0), BattleEvent::BeforeDamage, None, replace)
    });
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::DamageResolved,
        None,
        vec![energy(1., Target::EventSource)],
    ));
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(3)).energy, 1.);
    close(state(&r, UnitId(1)).hp, 990.);
    close(state(&r, UnitId(1)).energy, 1.);
    close(state(&r, UnitId(0)).energy, 1.);
}

#[test]
fn the_sprites_own_dot_action_keeps_its_hit_after_recall() {
    for event in [BattleEvent::BeforeDamage, BattleEvent::BeforeDotHit] {
        let mut s = joint(vec![]);
        s.max_actions = 1;
        s.allies[0].stats.speed = 1.;
        let sprite = &mut s.mechanics.memosprites[0].unit;
        sprite.stats.speed = 200.;
        sprite.actions = vec![action("own", vec![fire_dot(Target::AbilityTarget)])];
        observe_dot_attack(&mut s);
        let recall = Effect::DismissMemosprite { id: UnitId(2) };
        s.mechanics
            .triggers
            .push(hook(UnitId(0), event, None, vec![recall]));
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, UnitId(2)).alive);
        let enemy = state(&r, UnitId(1));
        close(enemy.hp, 990.);
        let visible = &enemy.weaknesses.as_ref().unwrap().all;
        assert!(visible.contains(&Element::Fire));
        close(enemy.energy, 1.);
        assert_dot_totals(&r, 1., 1.);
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

#[test]
fn linked_true_damage_rechecks_the_attacker_before_each_target() {
    let sprite = UnitId(3);
    for observe in [false, true] {
        let hit = Effect::MaxHpTrueDamage {
            target: Target::AllEnemies,
            ratio: 0.1,
        };
        let mut s = joint_with_sprite(sprite, vec![linked_to(sprite, vec![hit])]);
        s.waves[0].push(unit(UnitId(2), 1.));
        let lock = crate::common::restrict_turn(
            &mut s,
            "lock",
            Permission::Action,
            Target::EventSource,
            None,
        );
        s.mechanics.triggers.push(Trigger {
            uses: 1,
            ..hook(UnitId(0), BattleEvent::Hit, Some(sprite), vec![lock])
        });
        if observe {
            s.mechanics.triggers.push(hook(
                UnitId(0),
                BattleEvent::BeforeFirstHit,
                Some(sprite),
                vec![],
            ));
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 900.);
        close(state(&r, UnitId(2)).hp, 1000.);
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
