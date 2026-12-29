//! 合成场景覆盖绑定的实际消费者。每个期望数值均按施加和触发的先后顺序手算。

use super::*;
use crate::dynamic_scope::DynamicScope;
use crate::elements::ElementProfile;
use crate::mechanics::binding::{CapturePoint, ValueBinding};
use crate::modifiers::{Lifetime, ModifierDefinition, PropertyChange, StackMode, TickUnit};
use crate::variables::VariableId;

const SOURCE: UnitId = UnitId(0);
const OTHER: UnitId = UnitId(1);

fn scene() -> Scenario {
    let mut scene =
        crate::diagnostics::ScenarioFile::from_slice(include_bytes!("../../../examples/duel.json"))
            .unwrap()
            .battle;
    scene.max_actions = 1;
    scene
}

fn two_allies() -> Scenario {
    let mut scene = scene();
    let mut ally = scene.allies[0].clone();
    ally.id = OTHER;
    scene.allies.push(ally);
    scene.waves[0][0].id = UnitId(2);
    scene
}

fn constant(value: f64) -> Expression {
    Expression::Constant { value }
}

fn define(scene: &mut Scenario, id: &str, properties: Vec<PropertyChange>) {
    scene.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties,
        },
    );
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: constant(1.),
    }
}

#[test]
fn shared_formula_preserves_owner_holder_and_healing_panel_on_refresh() -> Result<(), String> {
    let mut scene = two_allies();
    scene.allies[1].initial_hp = 10.;
    let key = crate::variables::ValueKey::from("points");
    let change = |property| PropertyChange {
        property,
        value: Expression::Variable { key: key.clone() },
    };
    define(
        &mut scene,
        "mixed",
        vec![
            change(Property::snapshot(Attribute::Attack)),
            change(Property::conversion(Attribute::Attack)),
            change(Property::HolderConversion(Attribute::Attack)),
            change(Property::PeriodicHealing),
        ],
    );
    define(
        &mut scene,
        "out",
        vec![PropertyChange {
            property: Property::Bonus(Attribute::HealingBonus),
            value: constant(0.5),
        }],
    );
    define(
        &mut scene,
        "in",
        vec![PropertyChange {
            property: Property::Bonus(Attribute::IncomingHealingBonus),
            value: constant(0.25),
        }],
    );
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    let action = "basic".into();
    state.write_dynamic_value(SOURCE, SOURCE, &key, 4.)?;
    state.write_dynamic_value(SOURCE, OTHER, &key, 5.)?;
    let give = apply("mixed", Target::AllAllies);
    state.apply_effect(SOURCE, action, &give)?;
    state.write_dynamic_value(SOURCE, SOURCE, &key, 8.)?;
    state.write_dynamic_value(SOURCE, OTHER, &key, 11.)?;
    // 100 白值 + 4 施加值 + 8 当前来源 + 11 当前持有者。
    assert_eq!(state.total(OTHER, Attribute::Attack)?, 123.);
    state.apply_effect(SOURCE, action, &apply("out", Target::SelfUnit))?;
    state.apply_effect(OTHER, action, &apply("in", Target::SelfUnit))?;
    state.tick_healing(OTHER)?;
    assert_eq!(state.units[OTHER].hp, 15.); // 10 + 4 × 1.25
                                            // 改由持有者代施，显式指定原来源。持有者的 11 不应成为施加快照。
    let refresh = Effect::ApplyModifier {
        id: "mixed".into(),
        stacks: constant(1.),
        target: Target::AllAllies,
        options: Box::new(ModifierOptions {
            source: Some(Target::AbilityTarget),
            ..Default::default()
        }),
    };
    state.with_bound_target(Some(SOURCE), |state| {
        state.apply_effect(OTHER, action, &refresh)
    })?;
    assert_eq!(state.total(OTHER, Attribute::Attack)?, 127.);
    state.tick_healing(OTHER)?;
    assert_eq!(state.units[OTHER].hp, 29.); // 15 + 8 × 1.75
    Ok(())
}

#[test]
fn nested_variable_writes_preserve_outer_event_and_live_recipient() -> Result<(), String> {
    let mut scene = two_allies();
    let write = |key: &str, value, target| Effect::SetDynamicValue {
        key: key.into(),
        value,
        target,
    };
    let event = Expression::Event {
        field: EventValue::DynamicValueAfter,
    };
    let input = Expression::Variable {
        key: "points".into(),
    };
    for (id, points) in [(SOURCE, 3.), (OTHER, 8.)] {
        scene.mechanics.dynamic_values.insert(
            id,
            [
                ("points".into(), points),
                ("copied".into(), 0.),
                ("start".into(), 0.),
            ]
            .into(),
        );
    }
    scene
        .mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            SOURCE,
            "start",
            vec![
                write("copied", event.clone(), Target::AllAllies),
                write("each", input, Target::AllAllies),
            ],
        ));
    scene
        .mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            SOURCE,
            "copied",
            vec![write("points", constant(9.), Target::SelfUnit)],
        ));
    scene
        .mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            SOURCE,
            "points",
            vec![write("nested", event, Target::SelfUnit)],
        ));
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 2, false);
    state.apply_effect(
        SOURCE,
        "basic".into(),
        &write("start", constant(5.), Target::SelfUnit),
    )?;
    let get = |id, key: &str| state.evaluate(id, &Expression::Variable { key: key.into() });
    assert_eq!(get(SOURCE, "nested")?, 9.);
    assert_eq!(get(SOURCE, "copied")?, 5.);
    assert_eq!(get(OTHER, "copied")?, 5.);
    assert_eq!(get(SOURCE, "each")?, 9.);
    assert_eq!(get(OTHER, "each")?, 8.);
    Ok(())
}

#[test]
fn frozen_input_ignores_other_steps_and_repeated_random_reads() -> Result<(), String> {
    let scene = scene();
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 4, false);
    let mut value = ValueBinding::Snapshot(CapturePoint::DotFirstInstall, SOURCE);
    let start = state.effect_chances.get_word_pos();
    let draw = |state: &mut State<'_, StandardDamage>, actor| {
        state.draw_effect_integer(actor, "basic".into(), 0, 15)
    };
    value.capture(CapturePoint::DotInstall, |owner| draw(&mut state, owner))?;
    assert_eq!(state.effect_chances.get_word_pos(), start);
    let first = value.read_at(CapturePoint::DotFirstInstall, |owner| {
        draw(&mut state, owner)
    })?;
    let again = value.read_at(CapturePoint::DotFirstInstall, |owner| {
        draw(&mut state, owner)
    })?;
    assert_eq!(again, first);
    // 16 个等概率结果恰好一次取样，其他时点和重复访问都不推进随机流。
    assert_eq!(state.effect_chances.get_word_pos(), start + 1);
    Ok(())
}

#[test]
fn task_dot_refresh_preserves_the_outer_scope_and_the_first_fixed_base() -> Result<(), String> {
    let mut scene = scene();
    let element = Element::Thunder;
    let scope = DynamicScope::TaskTemplate;
    let id = VariableId::new(0);
    for unit in [SOURCE, OTHER] {
        scene.mechanics.element_profiles.insert(
            unit,
            ElementProfile {
                damage_bonus: [(element, 0.)].into(),
                resistance: [(element, 0.)].into(),
            },
        );
    }
    for (name, property) in [
        ("fixed", Property::BaseDamageDot(element)),
        ("formula", Property::FormulaDot(element)),
        ("outer", Property::FormulaDot(element)),
    ] {
        define(
            &mut scene,
            name,
            vec![PropertyChange {
                property,
                value: Expression::ScopedVariable { scope, id },
            }],
        );
        scene
            .mechanics
            .modifier_definitions
            .get_mut(name)
            .unwrap()
            .max_stacks = 3;
    }
    let set = |amount| Effect::SetScopedDynamicValue {
        scope,
        id,
        value: constant(amount),
    };
    let dot = |name| apply(name, Target::AllEnemies);
    scene.allies[0].actions[0].effects = vec![
        Effect::WithDynamicScope {
            scope,
            effects: vec![
                set(7.),
                dot("fixed"),
                dot("formula"),
                Effect::WithDynamicScope {
                    scope,
                    effects: vec![set(13.), dot("fixed"), dot("formula")],
                },
                dot("outer"),
            ],
        },
        // 此处已无任务槽。固定基础伤害继续叠加首次数值。
        dot("fixed"),
        Effect::Detonate {
            ratio: 1.,
            element: None,
            target: Target::AllEnemies,
        },
    ];
    let result = crate::diagnostics::simulate(&scene, 2, true)?;
    let amounts: Vec<_> = result
        .events
        .iter()
        .filter(|event| event.kind == "damage")
        .map(|event| event.amount)
        .collect();
    assert_eq!(amounts, [Some(21.), Some(26.), Some(7.)]);
    scene.allies[0].actions[0].effects[1] = dot("formula");
    let error = crate::engine::simulate(&scene, 2).unwrap_err();
    assert_eq!(error, "unresolved TaskTemplate dynamic slot 0");
    Ok(())
}

#[test]
fn break_reads_after_preview_and_super_break_captures_at_segment_start() -> Result<(), String> {
    let mut scene = scene();
    let target = &mut scene.waves[0][0];
    target.initial_hp = 1000.;
    target.stats.max_hp = 1000.;
    target.stats.toughness_broken = false;
    scene.mechanics.toughness.insert(OTHER, 10.);
    scene.mechanics.max_toughness.insert(OTHER, 10.);
    scene
        .mechanics
        .natural_weaknesses
        .insert(OTHER, vec![Element::Fire]);
    define(
        &mut scene,
        "early",
        vec![PropertyChange {
            property: Property::SuperBreakBeforeBreak,
            value: constant(1.),
        }],
    );
    define(
        &mut scene,
        "power",
        vec![PropertyChange {
            property: Property::Bonus(Attribute::BreakEffect),
            value: constant(1.),
        }],
    );
    scene.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            SOURCE,
            BattleEvent::BeforeDamage,
            vec![apply("power", Target::SelfUnit)],
        )
    });
    let hit = Effect::ElementalToughness {
        element: Element::Fire,
        amount: 10.,
        efficiency: 0.,
        ignore_weakness: 0.,
        super_break: Some(1.),
        break_damage: BreakDamage {
            level_multiplier: 40.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target: Target::AllEnemies,
    };
    scene.allies[0].actions[0].effects = vec![apply("early", Target::SelfUnit), hit.clone(), hit];
    let result = crate::diagnostics::simulate(&scene, 1, true)?;
    let hits: Vec<_> = result
        .events
        .iter()
        .filter(|event| matches!(event.kind.as_str(), "break_damage" | "super_break_damage"))
        .map(|event| (event.kind.as_str(), event.amount))
        .collect();
    // 普通火击破 60 × 2，段首超击破 40，下一段超击破 40 × 2。
    assert_eq!(
        hits,
        [
            ("break_damage", Some(120.)),
            ("super_break_damage", Some(40.)),
            ("super_break_damage", Some(80.)),
        ]
    );
    Ok(())
}

#[test]
fn controlled_action_draws_once_for_snapshot_and_skips_unused_conversion() -> Result<(), String> {
    use crate::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    for (property, draws) in [
        (Property::conversion(Attribute::Attack), json!([])),
        (
            Property::snapshot(Attribute::Attack),
            json!([{
                "step": 0, "actor": 0, "action": "basic",
                "result": {"kind": "uniform_enemy", "target": 2}
            }]),
        ),
    ] {
        let mut scene = scene();
        let mut enemy = scene.waves[0][0].clone();
        enemy.id = UnitId(2);
        scene.waves[0].push(enemy);
        define(&mut scene, "control", vec![]);
        scene.mechanics.status_rules.insert(
            "control".into(),
            StatusRule {
                kind: StatusKind::Control,
                dispellable: true,
                chance: None,
            },
        );
        scene.mechanics.control_basics.insert("control".into());
        scene.mechanics.register_trigger(Trigger::new(
            OTHER,
            BattleEvent::BattleStart,
            vec![apply("control", Target::EnemyLowestHp)],
        ));
        define(
            &mut scene,
            "primary",
            vec![PropertyChange {
                property,
                value: Expression::Instance {
                    target: Target::AbilityTarget,
                },
            }],
        );
        // 连续两次施加都没有读取攻击力。快照在施加时选敌，第二次复用已绑定的主目标。
        scene.allies[0].actions[0].effects = vec![apply("primary", Target::SelfUnit); 2];
        let input = ScenarioFile::from_slice(&serde_json::to_vec(&scene).unwrap())?;
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version": 1,
            "steps": [{"point": "insert", "choice": {"kind": "skip"}}],
            "random_outcomes": draws,
        }))
        .unwrap();
        let report = replay(&input, 37, &script)?;
        let added = report
            .battle_result()
            .events
            .iter()
            .filter(|e| e.kind == "modifier_applied" && e.action.as_deref() == Some("primary"))
            .count();
        assert_eq!(added, 2);
    }
    Ok(())
}

#[test]
fn one_input_is_captured_per_batch_per_target_or_read_live() -> Result<(), String> {
    let mut scene = scene();
    let mut enemy = scene.waves[0][0].clone();
    enemy.id = UnitId(2);
    scene.waves[0].push(enemy);
    let amount = Expression::Variable {
        key: "points".into(),
    };
    let properties = [
        Property::snapshot(Attribute::Attack),
        Property::conversion(Attribute::Attack),
        Property::BaseDamageDot(Element::Imaginary),
    ]
    .map(|property| PropertyChange {
        property,
        value: amount.clone(),
    });
    define(&mut scene, "batch", properties.into());
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    let set = |value| Effect::SetDynamicValue {
        key: "points".into(),
        value: constant(value),
        target: Target::SelfUnit,
    };
    let action = "basic".into();
    state.apply_effect(SOURCE, action, &set(7.))?;
    let give = Effect::ApplyModifier {
        id: "batch".into(),
        stacks: constant(1.),
        target: Target::AllEnemies,
        options: Box::new(ModifierOptions {
            on_success: vec![set(11.)],
            ..Default::default()
        }),
    };
    state.apply_effect(SOURCE, action, &give)?;
    state.apply_effect(SOURCE, action, &set(13.))?;
    // 两人都用整批施加时的 7 和当前的 13。逐个成功安装的伤害跨过了第一人的回调。
    for target in [OTHER, UnitId(2)] {
        assert_eq!(state.total(target, Attribute::Attack)?, 170.);
    }
    state.apply_effect(
        SOURCE,
        action,
        &Effect::Detonate {
            ratio: 1.,
            element: None,
            target: Target::AllEnemies,
        },
    )?;
    assert_eq!(state.units[OTHER].hp, 143.);
    assert_eq!(state.units[UnitId(2)].hp, 139.);
    Ok(())
}

const SINGLE_HIT_HEAL: Property = Property::LimitedHealingOnHit {
    hits: 1,
    full_hp_energy: 5,
};

/// 同一来源在开场连续施加两次同名状态，首次回合或受击时均从 60 生命开始治疗。
fn healing_scene(property: Property, mode: StackMode) -> Scenario {
    let mut scene = scene();
    scene.allies[0].initial_hp = 60.;
    if property != Property::PeriodicHealing {
        scene.allies[0].initial_hp = 70.;
        scene.waves[0][0].stats.speed = 120.;
        scene.waves[0][0].stats.attack = 10.;
    }
    let set = |amount| Effect::SetDynamicValue {
        key: "base".into(),
        value: constant(amount),
        target: Target::SelfUnit,
    };
    define(
        &mut scene,
        "regen",
        vec![PropertyChange {
            property,
            value: Expression::Variable { key: "base".into() },
        }],
    );
    scene
        .mechanics
        .modifier_definitions
        .get_mut("regen")
        .unwrap()
        .stack_mode = mode;
    scene.mechanics.register_trigger(Trigger::new(
        SOURCE,
        BattleEvent::BattleStart,
        vec![
            set(10.),
            apply("regen", Target::SelfUnit),
            set(30.),
            apply("regen", Target::SelfUnit),
        ],
    ));
    scene
}

fn regen_events(result: &BattleResult) -> Vec<(&str, Option<f64>)> {
    result
        .events
        .iter()
        .filter(|e| {
            e.action.as_deref() == Some("regen")
                && matches!(e.kind.as_str(), "heal" | "modifier_removed")
        })
        .map(|e| (e.kind.as_str(), e.amount))
        .collect()
}

#[test]
fn independent_turn_heals_use_each_snapshot_once() -> Result<(), String> {
    let scene = healing_scene(Property::PeriodicHealing, StackMode::Independent);
    let result = crate::diagnostics::simulate(&scene, 1, true)?;
    assert_eq!(
        regen_events(&result),
        [("heal", Some(10.)), ("heal", Some(30.))]
    );
    let holder = result.units.iter().find(|u| u.id == SOURCE).unwrap();
    assert_eq!(holder.hp, 100.);
    assert_eq!(holder.modifiers.len(), 2);
    assert!(holder
        .modifiers
        .iter()
        .all(|m| m.remaining_ticks == Some(2)));
    Ok(())
}

#[test]
fn independent_hit_heals_consume_and_remove_each_instance_after_its_own_heal() -> Result<(), String>
{
    let scene = healing_scene(SINGLE_HIT_HEAL, StackMode::Independent);
    let result = crate::diagnostics::simulate(&scene, 1, true)?;
    assert_eq!(
        regen_events(&result),
        [
            ("heal", Some(10.)),
            ("modifier_removed", None),
            ("heal", Some(30.)),
            ("modifier_removed", None),
        ]
    );
    let holder = result.units.iter().find(|u| u.id == SOURCE).unwrap();
    assert_eq!(holder.hp, 100.);
    assert_eq!(holder.energy, 5.); // 第一份移除时只有 70 生命，第二份才满足回能条件。
    assert!(holder.modifiers.is_empty());
    Ok(())
}

#[test]
fn independent_hit_heal_reinstalled_by_a_callback_waits_for_the_next_attack() -> Result<(), String>
{
    let mut scene = healing_scene(SINGLE_HIT_HEAL, StackMode::Independent);
    scene.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            SOURCE,
            BattleEvent::Heal,
            vec![
                Effect::RemoveModifier {
                    id: "regen".into(),
                    from_any_source: false,
                    target: Target::SelfUnit,
                },
                apply("regen", Target::SelfUnit),
            ],
        )
    });
    let result = crate::diagnostics::simulate(&scene, 1, true)?;
    assert_eq!(
        regen_events(&result),
        [
            ("heal", Some(10.)),
            ("modifier_removed", None),
            ("modifier_removed", None),
        ]
    );
    let holder = result.units.iter().find(|u| u.id == SOURCE).unwrap();
    assert_eq!(holder.hp, 70.);
    assert_eq!(holder.modifiers.len(), 1);

    // 让敌人再次出手，检查新实例确实保留一次独立的 30 点治疗。
    scene.max_actions = 3;
    scene.allies[0].actions[0].effects = vec![Effect::SetDynamicValue {
        key: "base".into(),
        value: constant(50.),
        target: Target::SelfUnit,
    }];
    let next = crate::diagnostics::simulate(&scene, 1, true)?;
    assert_eq!(
        regen_events(&next),
        [
            ("heal", Some(10.)),
            ("modifier_removed", None),
            ("modifier_removed", None),
            ("heal", Some(30.)),
            ("modifier_removed", None),
        ]
    );
    Ok(())
}

#[test]
fn last_hit_heal_keeps_charges_restored_by_a_same_serial_refresh() -> Result<(), String> {
    let mut scene = healing_scene(SINGLE_HIT_HEAL, StackMode::AddBySource);
    scene.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            SOURCE,
            BattleEvent::Heal,
            vec![apply("regen", Target::SelfUnit)],
        )
    });
    let result = crate::diagnostics::simulate(&scene, 1, true)?;
    assert_eq!(regen_events(&result), [("heal", Some(30.))]);
    let holder = result.units.iter().find(|u| u.id == SOURCE).unwrap();
    assert_eq!(holder.hp, 90.);
    assert_eq!(holder.modifiers.len(), 1);
    Ok(())
}
