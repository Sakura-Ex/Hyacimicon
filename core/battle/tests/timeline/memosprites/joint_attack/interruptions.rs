//! 连携的原出手者被召回或失去行动权限后，跳过后续目标、段和效果。
use super::*;
#[cfg(feature = "diagnostics")]
use serde_json::json;

// 严格回放只提供中断前的随机结果。多抽一次即为失败。
#[cfg(feature = "diagnostics")]
fn replay_joint(
    s: &Scenario,
    actor: &str,
    target: Option<&str>,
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
        let mut s = joint(vec![linked(vec![hit, energy(10., Target::ActionCaster)])]);
        s.max_actions = 1;
        s.waves[0].push(unit("other", 1.));
        s.mechanics.triggers.push(Trigger {
            uses: 1,
            ..hook(
                "owner",
                BattleEvent::Hit,
                Some("sprite"),
                vec![
                    Effect::DismissMemosprite {
                        id: "sprite".into(),
                    },
                    summon(),
                ],
            )
        });
        #[cfg(not(feature = "diagnostics"))]
        let r = simulate(&s, 42).unwrap();
        #[cfg(feature = "diagnostics")]
        let r = replay_joint(&s, "owner", Some("enemy"), &[]);
        let sprites: Vec<_> = r
            .units
            .iter()
            .filter(|u| u.id == "sprite")
            .map(|u| u.alive)
            .collect();
        assert_eq!(sprites, [false, true]);
        close(state(&r, "other").hp, 1000.);
        close(state(&r, "enemy").hp, 990.);
        close(state(&r, "owner").energy, 0.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn recall_on_break_stops_before_a_second_random_toughness_draw() {
    let mut s = joint(vec![linked(vec![Effect::DynamicElementalToughness {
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
    }])]);
    s.max_actions = 1;
    s.waves[0][0].stats.toughness_broken = false;
    s.waves[0].push(unit("other", 1.));
    s.mechanics.toughness.insert("enemy".into(), 10.);
    s.mechanics.max_toughness.insert("enemy".into(), 20.);
    s.mechanics.triggers.push(hook(
        "owner",
        BattleEvent::Break,
        Some("enemy"),
        vec![
            Effect::DismissMemosprite {
                id: "sprite".into(),
            },
            summon(),
        ],
    ));
    let r = replay_joint(
        &s,
        "owner",
        None,
        &[
            json!({"step":1,"actor":"sprite","action":"joint","result":{"kind":"uniform_enemy","target":"enemy"}}),
        ],
    );
    close(state(&r, "enemy").hp, 850.);
    close(state(&r, "other").hp, 1000.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn interrupted_chance_does_not_roll_for_later_targets_or_repeated_scopes() {
    let mut s = joint(vec![linked(vec![Effect::Repeat {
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
    }])]);
    s.max_actions = 1;
    s.waves[0].push(unit("other", 1.));
    s.mechanics.triggers.push(hook(
        "owner",
        BattleEvent::Hit,
        Some("sprite"),
        vec![Effect::DismissMemosprite {
            id: "sprite".into(),
        }],
    ));
    let r = replay_joint(
        &s,
        "owner",
        None,
        &[
            json!({"step":1,"actor":"sprite","action":"joint","result":{"kind":"effect_chance","target":"enemy","success":true}}),
        ],
    );
    close(state(&r, "enemy").hp, 990.);
    close(state(&r, "other").hp, 1000.);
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
        let mut s = joint(vec![linked(vec![effect])]);
        s.allies[0].initial_hp = 500.;
        let mut later = unit("later", 1.);
        later.initial_hp = 500.;
        s.allies.push(later);
        s.mechanics.triggers.push(Trigger {
            uses: 1,
            ..hook(
                "owner",
                event,
                None,
                vec![Effect::DismissMemosprite {
                    id: "sprite".into(),
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, "sprite").alive, "{event:?}");
        let later = state(&r, "later");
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
        "sprite",
        None,
        &[
            json!({"step":1,"actor":"owner","action":"joint","result":{"kind":"effect_chance","target":"owner","success":true}}),
        ],
    );
    assert_eq!(state(&r, "owner").modifiers.len(), 1);
    assert!(state(&r, "sprite").modifiers.is_empty());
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
        let mut s = joint(vec![linked(vec![Effect::AttackInstance {
            effects: vec![effect],
        }])]);
        s.max_actions = 1;
        s.waves[0].push(unit("other", 1.));
        s.mechanics.triggers.push(hook(
            "owner",
            BattleEvent::AttackStart,
            Some("sprite"),
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: Expression::Event {
                        field: EventValue::AttackId,
                    },
                    comparison: Comparison::Equal,
                    right: Expression::Constant { value: 2. },
                },
                then_effects: vec![Effect::DismissMemosprite {
                    id: "sprite".into(),
                }],
                else_effects: vec![],
            }],
        ));
        let r = replay_joint(&s, "owner", None, &[]);
        assert!(!state(&r, "sprite").alive);
        close(state(&r, "enemy").hp, 1000.);
        close(state(&r, "other").hp, 1000.);
    }
}
