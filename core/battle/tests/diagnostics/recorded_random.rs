//! Replay recorded choices against independently calculated fixture results.
mod callback_targets;
mod controlled_reads;
mod elements;
mod instances;

use crate::common;

use battle_core::{
    diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    },
    expression::Expression,
    model::*,
};
use common::{action, damage, scenario, unit};
use serde_json::{json, Value};

fn run(input: &Scenario, script: Value, seed: u64) -> Result<Value, String> {
    let script: ReplayScript = serde_json::from_value(script).map_err(|e| e.to_string())?;
    let scenario = ScenarioFile::from_slice(&serde_json::to_vec(input).unwrap())?;
    Ok(serde_json::to_value(replay(&scenario, seed, &script)?).unwrap())
}

fn strike(amount: f64, target: Target, can_crit: bool) -> Effect {
    let mut effect = damage(amount, target);
    if let Effect::Damage {
        can_crit: enabled, ..
    } = &mut effect
    {
        *enabled = can_crit;
    }
    effect
}

fn input(effects: Vec<Effect>) -> Scenario {
    input_with_allies(effects, vec![])
}

fn input_with_allies(effects: Vec<Effect>, teammates: Vec<Unit>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.stats.crit_rate = 0.5;
    hero.actions = vec![action("strike", effects)];
    let mut allies = vec![hero];
    allies.extend(teammates);
    let first = allies.len();
    let mut input = scenario(
        allies,
        vec![vec![unit(UnitId(first), 1.0), unit(UnitId(first + 1), 1.0)]],
    );
    input.max_actions = 1;
    input.waves[0][0].initial_hp = 500.0;
    input
}

fn controlled_strike(effects: Vec<Effect>) -> Scenario {
    let mut s = input(effects);
    let control = common::timed_status(
        &mut s,
        "control",
        StatusKind::Control,
        1,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.mechanics
        .control_basics
        .insert("cw/status/control".into());
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![control],
    ));
    s
}

fn controlled_script(targets: &[UnitId]) -> Value {
    let draws: Vec<_> = targets
        .iter()
        .map(|target| {
            draw(
                Some(0),
                "strike",
                json!({"kind":"uniform_enemy","target":target}),
            )
        })
        .collect();
    json!({"schema_version":1,"steps":[skip()],"random_outcomes":draws})
}

#[test]
fn controlled_split_replays_only_the_draws_used_by_each_segment() {
    let mut s = controlled_strike(vec![
        damage(10., Target::AbilityTarget),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1., Target::AbilityTarget),
    ]);
    let report = run(&s, controlled_script(&[UnitId(2)]), 0).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 10., false), (UnitId(1), 1., false)]
    );

    s.allies[0].actions[0].effects.remove(0);
    let report = run(&s, controlled_script(&[]), 0).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(1), 1., false)]);
}

#[test]
fn uniform_segment_with_a_single_legal_center_preserves_the_next_hit_draw() {
    let mut s = input(vec![
        damage(1., Target::AbilityTarget),
        Effect::SelectNextEnemy {
            target: Target::EnemyRandomUniform,
        },
        damage(7., Target::AbilityTarget),
    ]);
    let hide = common::restrict_turn(
        &mut s,
        "hidden",
        Permission::PrimaryTarget,
        Target::SelfUnit,
        None,
    );
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![hide],
    ));
    let mut script = normal_script(None, vec![]);
    script["steps"].as_array_mut().unwrap().push(json!({
        "point":"segment_target", "choice":{"kind":"action","actor":0,"action":"strike"}
    }));
    let report = run(&s, script.clone(), 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 1., false), (UnitId(2), 7., false)]
    );

    // 普通随机命中仍可选到受限者，使用分段窗口中的第一条记录。
    s.allies[0].actions[0]
        .effects
        .push(damage(3., Target::EnemyRandomUniform));
    script["random_outcomes"] = json!([draw(
        Some(2),
        "strike",
        json!({"kind":"uniform_enemy", "target":1})
    )]);
    let report = run(&s, script, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(2), 1., false),
            (UnitId(2), 7., false),
            (UnitId(1), 3., false),
        ]
    );
}

fn conditional_opening(condition: Condition) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![damage(10., Target::AbilityTarget)],
        else_effects: vec![],
    }
}

#[test]
fn controlled_conditional_opening_draws_only_for_the_executed_branch() {
    for mode in [
        None,
        Some(AutoSegmentTarget::Rescore),
        Some(AutoSegmentTarget::Retain),
    ] {
        let mut s = controlled_strike(vec![
            conditional_opening(Condition::HasSelectableEnemy),
            Effect::SelectNextEnemy {
                target: Target::EnemyLowestHp,
            },
            damage(1., Target::AbilityTarget),
            damage(100., Target::EnemyRandomUniform),
        ]);
        if let Some(mode) = mode {
            let score = BlastScoring {
                element: battle_core::elements::Element::Fire,
                single: SingleAttackScoring::Health,
                weights: [100, 0, 0],
                prefer_lowest_hp: false,
            };
            s.mechanics
                .break_blast_targets
                .insert(UnitId(0), [("strike".into(), score)].into());
            s.mechanics
                .automatic_actions
                .entry(UnitId(0))
                .or_default()
                .entry("strike".into())
                .or_default()
                .segment_target = Some(mode);
        }
        let next = if mode == Some(AutoSegmentTarget::Retain) {
            UnitId(2)
        } else {
            UnitId(1)
        };
        let report = run(&s, controlled_script(&[UnitId(2), UnitId(1)]), 1).unwrap();
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(2), 10., false),
                (next, 1., false),
                (UnitId(1), 100., false)
            ]
        );
        s.allies[0].actions[0].effects[0] = conditional_opening(Condition::AfterFirstWave);
        let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
        assert_eq!(
            damage_events(&report),
            [(UnitId(1), 1., false), (UnitId(2), 100., false)]
        );
    }
}

#[test]
fn controlled_opening_rolls_chance_once_before_binding_both_hits() {
    let s = controlled_strike(vec![
        Effect::Chance {
            target: Target::SelfUnit,
            chance: Chance::Fixed(0.5),
            effects: vec![
                conditional_opening(Condition::InAction),
                conditional_opening(Condition::HasSelectableEnemy),
            ],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1., Target::AbilityTarget),
    ]);
    for success in [false, true] {
        let mut script = controlled_script(if success { &[UnitId(2)] } else { &[] });
        script["random_outcomes"].as_array_mut().unwrap().insert(
            0,
            draw(
                Some(0),
                "strike",
                json!({"kind":"effect_chance","target":0,"success":success}),
            ),
        );
        let report = run(&s, script, 1).unwrap();
        let mut expected = vec![(UnitId(2), 10., false); 2 * usize::from(success)];
        expected.push((UnitId(1), 1., false));
        assert_eq!(damage_events(&report), expected);
    }
}

#[test]
fn controlled_opening_keeps_the_enemy_selected_inside_the_branch() {
    let s = controlled_strike(vec![
        Effect::Conditional {
            condition: Condition::AfterFirstWave,
            then_effects: vec![],
            else_effects: vec![
                Effect::SelectNextEnemy {
                    target: Target::EnemyRandomUniform,
                },
                damage(10., Target::AbilityTarget),
            ],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1., Target::AbilityTarget),
    ]);
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 10., false), (UnitId(1), 1., false)]
    );
}

#[test]
fn controlled_opening_ends_even_when_no_enemy_can_be_selected() {
    let mut s = controlled_strike(vec![]);
    let hide = common::restrict_turn(&mut s, "hide", Permission::Target, Target::AllEnemies, None);
    s.allies[0].actions[0].effects = vec![
        conditional_opening(Condition::AfterFirstWave),
        hide,
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingUnselectable,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::Dispel {
                kind: StatusKind::Control,
                count: None,
                target: Target::ContextTarget,
            }],
        },
        damage(10., Target::AbilityTarget),
        damage(100., Target::EnemyRandomUniform),
    ];
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(2), 100., false)]);
}

#[test]
fn controlled_opening_announces_only_the_target_of_the_explicit_attack() {
    let mut s = controlled_strike(vec![
        Effect::AttackInstance {
            effects: vec![damage(10., Target::AbilityTarget)],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
    ]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BeforeAttackHit,
        vec![damage(1., Target::EventTarget)],
    ));
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 1., false), (UnitId(2), 10., false)]
    );
}

fn force_taunt(s: &mut Scenario, source: UnitId) {
    let taunt = common::timed_status(
        s,
        &format!("taunt{}", source.index()),
        StatusKind::Debuff,
        2,
        &[battle_core::modifiers::Property::ForcedTaunt],
        None,
        Target::EnemyAuraRecipients,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(source, BattleEvent::BattleStart, vec![taunt]));
}

#[test]
fn controlled_opening_falls_back_to_the_previous_eligible_taunt() {
    let mut s = controlled_strike(vec![]);
    force_taunt(&mut s, UnitId(2));
    force_taunt(&mut s, UnitId(1));
    let hide = common::restrict_turn(
        &mut s,
        "hide",
        Permission::Target,
        Target::ContextTarget,
        None,
    );
    s.allies[0].actions[0].effects = vec![
        Effect::WithTargets {
            selection: TargetSelection {
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![hide],
        },
        conditional_opening(Condition::HasSelectableEnemy),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1., Target::AbilityTarget),
    ];
    let report = run(&s, controlled_script(&[]), 1).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 10., false), (UnitId(2), 1., false)]
    );
}

#[test]
fn controlled_opening_draws_after_taunt_is_dispelled_before_the_hit() {
    let mut s = controlled_strike(vec![
        Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target: Target::SelfUnit,
        },
        conditional_opening(Condition::HasSelectableEnemy),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1., Target::AbilityTarget),
        damage(100., Target::EnemyRandomUniform),
    ]);
    force_taunt(&mut s, UnitId(1));
    let report = run(&s, controlled_script(&[UnitId(2), UnitId(1)]), 1).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(2), 10., false),
            (UnitId(1), 1., false),
            (UnitId(1), 100., false)
        ]
    );
}

#[test]
fn controlled_opening_announces_the_target_after_the_pre_cast_dispel() {
    let mut s = controlled_strike(vec![
        Effect::AttackInstance {
            effects: vec![damage(10., Target::AbilityTarget)],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
    ]);
    force_taunt(&mut s, UnitId(1));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BeforeSkillUse,
        vec![Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target: Target::SelfUnit,
        }],
    ));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::AttackStart,
        vec![Effect::Energy {
            amount: 7.,
            target: Target::EventTarget,
        }],
    ));
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(report["units"][1]["energy"], 0.);
    assert_eq!(report["units"][2]["energy"], 7.);
    assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
}

#[test]
fn controlled_opening_uses_the_branch_selection_inside_an_attack() {
    let choose = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let effects = vec![
        Effect::Conditional {
            condition: Condition::HasSelectableEnemy,
            then_effects: vec![choose.clone()],
            else_effects: vec![],
        },
        damage(10., Target::AbilityTarget),
    ];
    for attack in [
        Effect::AttackSegment {
            effects: effects.clone(),
        },
        Effect::AttackInstance { effects },
    ] {
        let s = controlled_strike(vec![
            attack,
            choose.clone(),
            damage(1., Target::AbilityTarget),
            damage(100., Target::EnemyRandomUniform),
        ]);
        let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(1), 10., false),
                (UnitId(1), 1., false),
                (UnitId(2), 100., false)
            ]
        );
    }
}

#[test]
fn controlled_opening_binds_the_first_executed_target_reference() {
    let mut s = controlled_strike(vec![Effect::Conditional {
        condition: Condition::AfterFirstWave,
        then_effects: vec![Effect::Energy {
            amount: 7.,
            target: Target::AbilityTarget,
        }],
        else_effects: vec![],
    }]);
    let skipped = run(&s, controlled_script(&[]), 1).unwrap();
    assert_eq!(skipped["units"][2]["energy"], 0.);
    s.allies[0].actions[0].effects.push(Effect::Energy {
        amount: 5.,
        target: Target::AbilityTarget,
    });
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(report["units"][1]["energy"], 0.);
    assert_eq!(report["units"][2]["energy"], 5.);
}

#[test]
fn controlled_opening_with_only_a_nested_selector_draws_once() {
    let mut s = controlled_strike(vec![Effect::AttackInstance {
        effects: vec![
            Effect::Conditional {
                condition: Condition::HasSelectableEnemy,
                then_effects: vec![Effect::SelectNextEnemy {
                    target: Target::EnemyRandomUniform,
                }],
                else_effects: vec![],
            },
            damage(10., Target::AbilityTarget),
        ],
    }]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BeforeAttackHit,
        vec![damage(1., Target::EventTarget)],
    ));
    let report = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 1., false), (UnitId(2), 10., false)]
    );
}

#[test]
fn controlled_conditional_opening_respects_taunt_without_a_later_primary_hit() {
    let mut s = controlled_strike(vec![
        conditional_opening(Condition::HasSelectableEnemy),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
    ]);
    force_taunt(&mut s, UnitId(2));
    let report = run(&s, controlled_script(&[]), 1).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(2), 10., false)]);
}

#[test]
fn controlled_taunt_keeps_the_first_draw_for_a_segment_after_dispel() {
    let mut s = controlled_strike(vec![damage(10., Target::AbilityTarget)]);
    force_taunt(&mut s, UnitId(1));
    let report = run(&s, controlled_script(&[]), 1).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(1), 10., false)]);
    let error = run(&s, controlled_script(&[UnitId(2)]), 1).unwrap_err();
    assert!(error.contains("unused random outcome 0"), "{error}");

    s.allies[0].actions[0].effects.extend([
        Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target: Target::SelfUnit,
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyRandomUniform,
        },
        damage(1., Target::AbilityTarget),
    ]);
    let report = run(&s, controlled_script(&[UnitId(2)]), 0).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 10., false), (UnitId(2), 1., false)]
    );
}

#[test]
fn modifier_outcome_skips_immune_roll_and_reports_failed_refresh_on_selected_enemy() {
    let mut s = input(vec![]);
    let immune = common::timed_status(
        &mut s,
        "immune",
        StatusKind::Buff,
        2,
        &[battle_core::modifiers::Property::Immunity(
            StatusKind::Debuff,
        )],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![immune],
    ));
    common::timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        Some(Chance::Fixed(0.5)),
        Target::AllEnemies,
    )
    .unwrap();
    let target = Target::ContextTarget;
    let mark = |recipient| Effect::ApplyModifier {
        id: "cw/status/mark".into(),
        stacks: Expression::Constant { value: 1. },
        target: recipient,
        options: Box::new(battle_core::model::ModifierOptions {
            on_success: vec![damage(10., target)],
            on_failure: vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: "cw/status/mark".into(),
                    target,
                },
                then_effects: vec![damage(20., target)],
                else_effects: vec![damage(1., target)],
            }],
            ..Default::default()
        }),
    };
    s.allies[0].actions[0].effects = vec![mark(Target::AllEnemies), mark(Target::AbilityTarget)];
    let roll = |success: bool| {
        draw(
            Some(1),
            "strike",
            json!({"kind":"effect_chance","target":2,"success":success}),
        )
    };
    let script = normal_script(Some(UnitId(2)), vec![roll(true), roll(false)]);
    let report = run(&s, script, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(1), 1., false),
            (UnitId(2), 10., false),
            (UnitId(2), 20., false)
        ]
    );
}

#[test]
fn control_chance_replay_checks_target_and_skips_certain_rolls() {
    let gate = |rate| Effect::Chance {
        chance: Chance::Fixed(rate),
        target: Target::EnemyLowestHp,
        effects: vec![damage(10., Target::ContextTarget)],
    };
    let s = input(vec![gate(0.), gate(1.), gate(0.5)]);
    let script = |target, success| {
        normal_script(
            None,
            vec![draw(
                Some(1),
                "strike",
                json!({"kind":"effect_chance","target":target,"success":success}),
            )],
        )
    };
    for success in [false, true] {
        let report = run(&s, script(UnitId(1), success), 42).unwrap();
        assert_eq!(damage_events(&report).len(), 1 + usize::from(success));
    }
    assert!(run(&s, script(UnitId(2), true), 42).is_err());
}

#[test]
fn control_replay_reports_adjusted_probability() {
    use battle_core::modifiers::{Property, PropertyChange};
    let mut s = input(vec![]);
    let mut effects = vec![];
    for (name, target, properties) in [
        ("hit", Target::SelfUnit, vec![(Property::EffectHit, 0.5)]),
        (
            "res",
            Target::EnemyLowestHp,
            vec![(Property::EffectRes, 0.25), (Property::ControlRes, 0.5)],
        ),
    ] {
        let buff = common::war_buff(&mut s, name, &[]);
        s.mechanics
            .modifier_definitions
            .get_mut(name)
            .unwrap()
            .properties = properties
            .into_iter()
            .map(|(property, value)| PropertyChange {
                property,
                value: Expression::Constant { value },
            })
            .collect();
        if let Effect::AddModifier { id, stacks, .. } = buff {
            effects.push(Effect::AddModifier { id, stacks, target });
        }
    }
    effects.push(crate::common::restrict_turn(
        &mut s,
        "lock",
        Permission::Skill,
        Target::EnemyLowestHp,
        Some(Chance::Base(0.8)),
    ));
    s.allies[0].actions[0].effects = effects;
    let script = normal_script(
        None,
        vec![draw(
            Some(1),
            "strike",
            json!({"kind":"effect_chance","target":1,"success":false}),
        )],
    );
    let report = run(&s, script, 5).unwrap();
    let event = report["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "effect_failed")
        .unwrap();
    common::close(event["amount"].as_f64().unwrap(), 0.45);
}
fn skip() -> Value {
    json!({"point":"insert", "choice":{"kind":"skip"}})
}

fn normal_script(target: Option<UnitId>, outcomes: Vec<Value>) -> Value {
    let mut choice = json!({"kind":"action", "actor":0, "action":"strike"});
    if let Some(target) = target {
        choice["target"] = json!(target);
    }
    json!({"schema_version":1, "steps":[skip(), {"point":"normal_turn", "choice":choice}],
           "random_outcomes":outcomes})
}

fn draw(step: Option<usize>, action: &str, result: Value) -> Value {
    json!({"step":step, "actor":0, "action":action, "result":result})
}

fn crit(step: Option<usize>, action: &str, target: UnitId, critical: bool) -> Value {
    draw(
        step,
        action,
        json!({"kind":"critical", "target":target, "critical":critical}),
    )
}

fn target(kind: &str, id: UnitId) -> Value {
    draw(Some(1), "strike", json!({"kind":kind,"target":id}))
}

fn damage_events(report: &Value) -> Vec<(UnitId, f64, bool)> {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "damage")
        .map(|e| {
            (
                serde_json::from_value(e["target"].clone()).unwrap(),
                e["amount"].as_f64().unwrap(),
                e["critical"].as_bool().unwrap(),
            )
        })
        .collect()
}

fn trigger(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        uses: 1,
        ..Trigger::new(UnitId(0), event, effects)
    }
}

#[test]
fn non_critical_damage_consumes_no_lucky_draw_even_with_a_panel() {
    let mut battle = input(vec![
        strike(100.0, Target::AbilityTarget, false),
        strike(100.0, Target::AbilityTarget, true),
    ]);
    battle
        .mechanics
        .currency_wars
        .push(CurrencyWarsPanel::default());
    let report = run(
        &battle,
        normal_script(
            Some(UnitId(2)),
            vec![
                crit(Some(1), "strike", UnitId(2), false),
                draw(
                    Some(1),
                    "strike",
                    json!({"kind":"lucky_hit","target":2,"lucky":true}),
                ),
            ],
        ),
        2,
    )
    .unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 100.0, false), (UnitId(2), 200.0, false)]
    );
}

#[test]
fn lucky_hit_records_are_independent_of_crit_and_check_the_target() {
    let mut battle = input(vec![strike(100.0, Target::AbilityTarget, true)]);
    battle
        .mechanics
        .currency_wars
        .push(CurrencyWarsPanel::default());
    let script = |target: UnitId| {
        let mut script = normal_script(
            Some(UnitId(2)),
            vec![
                crit(Some(1), "strike", UnitId(2), true),
                draw(
                    Some(1),
                    "strike",
                    json!({"kind":"lucky_hit","target":target,"lucky":true}),
                ),
            ],
        );
        // 整场回放的固定偏移保留幸运判定和伤害的相邻位置。
        script["steps"][1]["expect"] = json!([
            {"offset":2, "kind":"lucky_hit", "actor":0, "target":2, "action":"strike", "amount":2.0},
            {"offset":3, "kind":"damage", "actor":0, "target":2, "action":"strike", "amount":400.0}
        ]);
        script
    };
    for seed in [2, 17] {
        let report = run(&battle, script(UnitId(2)), seed).unwrap();
        assert_eq!(damage_events(&report), [(UnitId(2), 400.0, true)]);
        assert!(report["events"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .all(|(i, e)| e["index"] == i && e["kind"] != "hit_target"));
    }
    assert!(run(&battle, script(UnitId(1)), 2)
        .unwrap_err()
        .contains("mismatch"));
}

#[test]
fn chosen_primary_random_enemy_and_two_critical_outcomes_drive_damage() {
    let battle = input(vec![
        strike(100.0, Target::AbilityTarget, true),
        strike(100.0, Target::EnemyRandomUniform, true),
    ]);
    let outcomes = vec![
        crit(Some(1), "strike", UnitId(2), false),
        target("uniform_enemy", UnitId(1)),
        crit(Some(1), "strike", UnitId(1), true),
    ];
    for seed in [3, 42] {
        let report = run(
            &battle,
            normal_script(Some(UnitId(2)), outcomes.clone()),
            seed,
        )
        .unwrap();
        assert_eq!(
            damage_events(&report),
            [(UnitId(2), 100.0, false), (UnitId(1), 200.0, true)]
        );
        assert_eq!(report["random_outcomes"], json!(outcomes));
    }
    let bad = normal_script(Some(UnitId(2)), outcomes[..1].to_vec());
    assert!(run(&battle, bad, 42)
        .unwrap_err()
        .contains("script step 1, decision 1: missing random outcome 1"));

    let mut wrong_step = outcomes.clone();
    wrong_step[1]["step"] = json!(2);
    let bad = normal_script(Some(UnitId(2)), wrong_step);
    assert!(run(&battle, bad, 42)
        .unwrap_err()
        .contains("next record is for step Some(2)"));

    let mut wrong_kind = outcomes.clone();
    wrong_kind.swap(0, 1);
    assert!(run(&battle, normal_script(Some(UnitId(2)), wrong_kind), 42)
        .unwrap_err()
        .contains("random outcome 0 mismatch"));

    let mut extra = outcomes.clone();
    extra.push(crit(Some(1), "strike", UnitId(1), false));
    assert!(run(&battle, normal_script(Some(UnitId(2)), extra), 42)
        .unwrap_err()
        .contains("unused random outcome 3"));
    let mut wrong_source = outcomes;
    wrong_source[0]["actor"] = json!(1);
    assert!(
        run(&battle, normal_script(Some(UnitId(2)), wrong_source), 42)
            .unwrap_err()
            .contains("random outcome 0 mismatch")
    );
}

#[test]
fn critical_draws_distinguish_same_template_victims_in_hit_order() {
    let mut battle = input(vec![strike(100.0, Target::AllEnemies, true)]);
    let outcomes = vec![
        crit(Some(1), "strike", UnitId(1), false),
        crit(Some(1), "strike", UnitId(2), true),
    ];
    let with_tape = normal_script(None, outcomes.clone());
    let report = run(&battle, with_tape.clone(), 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 100., false), (UnitId(2), 200., true)]
    );
    assert_eq!(report["random_outcomes"], json!(outcomes));
    let mut swapped = outcomes;
    swapped.swap(0, 1);
    let error = run(&battle, normal_script(None, swapped), 42).unwrap_err();
    assert!(error.contains("random outcome 0 mismatch"), "{error}");
    let mut seeded = with_tape;
    seeded.as_object_mut().unwrap().remove("random_outcomes");
    assert_eq!(
        damage_events(&run(&battle, seeded, 42).unwrap()),
        [(UnitId(1), 200., true), (UnitId(2), 100., false)]
    );

    // 首名敌人已被非暴击伤害击败，剩余判定只属于第二个实例。
    battle.allies[0].actions[0]
        .effects
        .insert(0, strike(1000.0, Target::EnemyLowestHp, false));
    let stale = normal_script(None, vec![crit(Some(1), "strike", UnitId(1), true)]);
    assert!(run(&battle, stale, 42)
        .unwrap_err()
        .contains("random outcome 0 mismatch"));
    let script = normal_script(None, vec![crit(Some(1), "strike", UnitId(2), true)]);
    let report = run(&battle, script, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 1000.0, false), (UnitId(2), 200.0, true)]
    );
}

#[test]
fn filtered_targets_bind_controlled_primary_only_when_the_condition_reads_it() {
    let check = |left, draws: &[UnitId]| {
        let s = controlled_strike(vec![Effect::WithFilteredTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            condition: Condition::SameUnit {
                left,
                right: Target::AbilityTarget,
            },
            effects: vec![damage(10., Target::ContextTarget)],
            empty_effects: vec![],
        }]);
        damage_events(&run(&s, controlled_script(draws), 42).unwrap())
    };
    assert!(check(Target::OwnedMemosprite, &[]).is_empty());
    assert_eq!(
        check(Target::ContextTarget, &[UnitId(2)]),
        [(UnitId(2), 10., false)]
    );
}

#[test]
fn filtered_targets_replay_draws_only_among_unmarked_candidates() {
    let mut s = input(vec![]);
    let mark = common::timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        1,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.allies[0].actions[0].effects = vec![
        mark,
        Effect::WithFilteredTargets {
            selection: TargetSelection {
                order: TargetOrder::Random,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            condition: Condition::Not {
                condition: Box::new(Condition::HasModifier {
                    id: "cw/status/mark".into(),
                    target: Target::ContextTarget,
                }),
            },
            effects: vec![damage(10., Target::ContextTarget)],
            empty_effects: vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 5.,
            }],
        },
    ];
    let single = run(&s, normal_script(None, vec![]), 42).unwrap();
    assert_eq!(damage_events(&single), [(UnitId(2), 10., false)]);
    s.waves[0].push(unit(UnitId(3), 1.));
    let script = |id| normal_script(None, vec![target("formation", id)]);
    let report = run(&s, script(UnitId(3)), 42).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(3), 10., false)]);
    let error = run(&s, script(UnitId(1)), 42).unwrap_err();
    assert!(error.contains("outside the current pool"), "{error}");

    s.waves[0].truncate(1);
    let empty = run(&s, normal_script(None, vec![]), 42).unwrap();
    assert_eq!(empty["units"][0]["energy"], 5.);
    assert!(damage_events(&empty).is_empty());
}

#[test]
fn filtered_targets_use_the_manual_or_controlled_blast_center_before_filtering() {
    let effects = vec![Effect::WithFilteredTargets {
        selection: TargetSelection {
            area: TargetArea::Blast,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        condition: Condition::Compare {
            left: Expression::TargetContext {
                field: battle_core::expression::TargetContextField::Distance,
            },
            comparison: Comparison::Equal,
            right: Expression::Constant { value: 1. },
        },
        effects: vec![damage(10., Target::ContextTarget)],
        empty_effects: vec![],
    }];
    let manual = run(
        &input(effects.clone()),
        normal_script(Some(UnitId(2)), vec![]),
        42,
    )
    .unwrap();
    let controlled = run(
        &controlled_strike(effects),
        controlled_script(&[UnitId(2)]),
        42,
    )
    .unwrap();
    for report in [manual, controlled] {
        assert_eq!(damage_events(&report), [(UnitId(1), 10., false)]);
    }
}

#[test]
fn formation_draw_replays_only_from_the_filtered_pool() {
    let mut battle = input_with_allies(
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Row(BattleRow::Front),
                order: TargetOrder::Random,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 0.1 },
                minimum_hp: 0.0,
                target: Target::ContextTarget,
            }],
        }],
        vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)],
    );
    battle.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        BattlePosition::Support,
    ];
    let script = |id| normal_script(None, vec![target("formation", id)]);
    run(&battle, script(UnitId(1)), 42).unwrap();
    assert!(run(&battle, script(UnitId(2)), 42)
        .unwrap_err()
        .contains("outside the current pool"));
}

#[test]
fn weighted_formation_draw_tracks_the_actor_and_excludes_zero_score_instances() {
    let mut battle = input_with_allies(
        vec![Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::WeightedScore,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::Energy {
                target: Target::ContextTarget,
                amount: 7.,
            }],
        }],
        vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)],
    );
    battle.mechanics.target_scores.insert(
        UnitId(0),
        [(UnitId(0), 1.), (UnitId(1), 0.), (UnitId(2), 3.)].into(),
    );
    battle
        .mechanics
        .target_scores
        .insert(UnitId(1), [(UnitId(1), 1.)].into());
    let script = |id| normal_script(None, vec![target("formation", id)]);
    let report = run(&battle, script(UnitId(2)), 42).unwrap();
    assert_eq!(report["units"][2]["energy"], 7.);
    assert_eq!(report["units"][1]["energy"], 0.);
    let error = run(&battle, script(UnitId(1)), 42).unwrap_err();
    assert!(error.contains("outside the current pool"), "{error}");

    let mut seeded = normal_script(None, vec![]);
    seeded.as_object_mut().unwrap().remove("random_outcomes");
    for (first, last, chosen) in [(1., 3., UnitId(2)), (3., 1., UnitId(0))] {
        battle.mechanics.target_scores.insert(
            UnitId(0),
            [(UnitId(0), first), (UnitId(1), 0.), (UnitId(2), last)].into(),
        );
        let random = run(&battle, seeded.clone(), 42).unwrap();
        let strict = run(&battle, script(chosen), 42).unwrap();
        assert_eq!(random["units"][chosen.index()]["energy"], 7.);
        assert_eq!(random["units"], strict["units"]);
    }
    // 单一正权重时无需抽取，全部为零时恢复全池等概率抽取。
    battle
        .mechanics
        .target_scores
        .insert(UnitId(0), [(UnitId(1), 1.)].into());
    let report = run(&battle, normal_script(None, vec![]), 42).unwrap();
    assert_eq!(report["units"][1]["energy"], 7.);
    battle.mechanics.target_scores.remove(&UnitId(0));
    let report = run(&battle, script(UnitId(1)), 42).unwrap();
    assert_eq!(report["units"][1]["energy"], 7.);
}

#[test]
fn opening_can_consume_randomness_and_finish_without_a_decision() {
    let mut battle = input(vec![]);
    battle.waves[0].truncate(1);
    battle.waves[0][0].initial_hp = 150.0;
    battle.mechanics.triggers.push(trigger(
        BattleEvent::BattleStart,
        vec![strike(100.0, Target::AllEnemies, true)],
    ));
    let observed = crit(None, "event", UnitId(1), true);
    let report = run(
        &battle,
        json!({"schema_version":1, "steps":[], "random_outcomes":[observed.clone()]}),
        42,
    )
    .unwrap();
    assert_eq!(report["outcome"], "victory");
    assert_eq!(report["steps"], json!([]));
    assert_eq!(damage_events(&report), [(UnitId(1), 200.0, true)]);
    assert!(run(
        &battle,
        json!({"schema_version":1,"steps":[],"random_outcomes":[]}),
        42
    )
    .unwrap_err()
    .contains("opening: missing random outcome 0"));
    assert!(run(
        &battle,
        json!({"schema_version":1,"steps":[],"random_outcomes":[observed.clone(), observed]}),
        42
    )
    .unwrap_err()
    .contains("opening: unused random outcome 1"));
}

#[test]
fn final_advance_can_consume_a_draw_with_no_following_decision() {
    let mut battle = input(vec![]);
    battle.max_av = 40.0;
    battle.mechanics.triggers.push(trigger(
        BattleEvent::CycleEnd,
        vec![strike(100.0, Target::EnemyLowestHp, true)],
    ));
    let observed = crit(Some(0), "event", UnitId(1), true);
    let report = run(
        &battle,
        json!({"schema_version":1,"steps":[skip()],"random_outcomes":[observed]}),
        42,
    )
    .unwrap();
    assert_eq!(report["termination"], "av_budget_exhausted");
    assert_eq!(damage_events(&report), [(UnitId(1), 200.0, true)]);
    assert!(
        report["steps"][0]["event_after_submit"].as_u64()
            < report["steps"][0]["event_end"].as_u64()
    );
}

#[test]
fn an_insert_can_draw_during_a_later_step_than_its_submission() {
    let mut battle = input(vec![]);
    let hero = &mut battle.allies[0];
    hero.initial_energy = 20.0;
    hero.actions.push(Action {
        kind: ActionKind::Skill,
        ..action("prepared", vec![])
    });
    hero.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 20.0,
        ..action("ultimate", vec![strike(100.0, Target::AbilityTarget, true)])
    });
    battle.max_actions = 2;
    battle.mechanics.triggers.push(trigger(
        BattleEvent::BattleStart,
        vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some("prepared".into()),
            target: Target::SelfUnit,
        }],
    ));
    let mut script = json!({
        "schema_version":1, "steps":[
            {"point":"insert","choice":{"kind":"action","actor":0,"action":"ultimate","target":2}},
            skip()
        ], "random_outcomes":[crit(Some(1),"ultimate",UnitId(2),true)]
    });
    let report = run(&battle, script.clone(), 42).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(2), 200.0, true)]);
    script["random_outcomes"][0]["step"] = json!(0);
    assert!(run(&battle, script, 42)
        .unwrap_err()
        .contains("script step 0, decision 0: unused random outcome 0"));
}

#[test]
fn weighted_targets_require_positive_weights_and_live_instances() {
    let mut battle = input(vec![strike(100.0, Target::EnemyRandomTaunt, false)]);
    battle.waves[0][0].stats.taunt = 0.0;
    battle.waves[0].push(unit(UnitId(3), 1.0));
    assert!(run(
        &battle,
        normal_script(None, vec![target("taunt_enemy", UnitId(1))]),
        42
    )
    .unwrap_err()
    .contains("illegal taunt_enemy target"));
    let report = run(
        &battle,
        normal_script(None, vec![target("taunt_enemy", UnitId(3))]),
        42,
    )
    .unwrap();
    assert_eq!(damage_events(&report), [(UnitId(3), 100.0, false)]);

    battle.allies[0].actions[0].effects = vec![
        strike(600.0, Target::EnemyRandomUniform, false),
        strike(100.0, Target::EnemyRandomUniform, false),
    ];
    assert!(run(
        &battle,
        normal_script(
            None,
            vec![
                target("uniform_enemy", UnitId(1)),
                target("uniform_enemy", UnitId(1))
            ]
        ),
        42
    )
    .unwrap_err()
    .contains("illegal uniform_enemy target"));
    let report = run(
        &battle,
        normal_script(
            None,
            vec![
                target("uniform_enemy", UnitId(1)),
                target("uniform_enemy", UnitId(2)),
            ],
        ),
        42,
    )
    .unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 600.0, false), (UnitId(2), 100.0, false)]
    );
}

#[test]
fn retarget_draw_requires_an_enemy_that_this_action_has_already_hit() {
    let mut battle = input(vec![
        strike(100.0, Target::AbilityTarget, false),
        strike(100.0, Target::EnemyLowestHp, false),
        Effect::RetargetAttackRandom {
            effects: vec![strike(50.0, Target::ContextTarget, false)],
            empty_effects: vec![],
        },
    ]);
    battle.waves[0].push(unit(UnitId(3), 1.0));
    assert!(run(
        &battle,
        normal_script(Some(UnitId(2)), vec![target("hit_retarget", UnitId(3))]),
        42
    )
    .unwrap_err()
    .contains("illegal hit_retarget target"));
    let report = run(
        &battle,
        normal_script(Some(UnitId(2)), vec![target("hit_retarget", UnitId(1))]),
        42,
    )
    .unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(2), 100.0, false),
            (UnitId(1), 100.0, false),
            (UnitId(1), 50.0, false)
        ]
    );
}

#[test]
fn nested_random_target_scopes_draw_once_and_restore_the_outer_target() {
    let battle = input(vec![Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::RandomUniform,
        effects: vec![
            strike(100.0, Target::ContextTarget, false),
            Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::RandomUniform,
                effects: vec![strike(50.0, Target::ContextTarget, false)],
            },
            strike(25.0, Target::ContextTarget, false),
        ],
    }]);
    let script = normal_script(
        None,
        vec![
            target("uniform_enemy", UnitId(1)),
            target("uniform_enemy", UnitId(2)),
        ],
    );
    let report = run(&battle, script, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(1), 100.0, false),
            (UnitId(2), 50.0, false),
            (UnitId(1), 25.0, false)
        ]
    );
}

#[test]
fn random_target_scope_skips_its_effects_when_no_enemy_remains() {
    let battle = input(vec![
        strike(2_000.0, Target::AllEnemies, false),
        Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: vec![Effect::Energy {
                amount: 25.0,
                target: Target::SelfUnit,
            }],
        },
    ]);
    let report = run(&battle, normal_script(None, vec![]), 42).unwrap();
    assert_eq!(report["outcome"], "victory");
    assert_eq!(report["units"][0]["energy"], 0.0);
    assert_eq!(damage_events(&report).len(), 2);
}

#[test]
fn nested_attack_scope_does_not_replace_or_expand_the_outside_hits() {
    let battle = input(vec![Effect::AttackInstance {
        effects: vec![
            strike(100.0, Target::AbilityTarget, false),
            Effect::AttackInstance {
                effects: vec![
                    Effect::WithEnemyTargets {
                        selection: EnemyTargetSelection::RandomUniform,
                        effects: vec![strike(50.0, Target::ContextTarget, false)],
                    },
                    Effect::ForEachAttackTarget {
                        effects: vec![Effect::Energy {
                            amount: 5.0,
                            target: Target::ContextTarget,
                        }],
                    },
                ],
            },
            Effect::ForEachAttackTarget {
                effects: vec![
                    strike(20.0, Target::AllEnemies, false),
                    Effect::Energy {
                        amount: 7.0,
                        target: Target::ContextTarget,
                    },
                ],
            },
        ],
    }]);
    let script = normal_script(Some(UnitId(1)), vec![target("uniform_enemy", UnitId(2))]);
    let report = run(&battle, script, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(1), 100.0, false),
            (UnitId(2), 50.0, false),
            (UnitId(1), 20.0, false),
            (UnitId(2), 20.0, false),
        ]
    );
    assert_eq!(report["units"][1]["id"], 1);
    assert_eq!(report["units"][1]["energy"], 7.0);
    assert_eq!(report["units"][2]["id"], 2);
    assert_eq!(report["units"][2]["energy"], 5.0);
}

#[test]
fn attack_finish_listeners_see_the_same_recipients_after_additional_hits() {
    let mut battle = input(vec![
        strike(100.0, Target::AbilityTarget, false),
        Effect::AttackFinish,
    ]);
    battle.mechanics.triggers = vec![
        trigger(
            BattleEvent::AfterAttack,
            vec![strike(20.0, Target::AllEnemies, false)],
        ),
        trigger(
            BattleEvent::AfterAttack,
            vec![Effect::ForEachAttackTarget {
                effects: vec![Effect::Energy {
                    amount: 7.0,
                    target: Target::ContextTarget,
                }],
            }],
        ),
        trigger(
            BattleEvent::AfterAttack,
            vec![Effect::RetargetAttackRandom {
                effects: vec![strike(40.0, Target::ContextTarget, false)],
                empty_effects: vec![],
            }],
        ),
    ];
    let script = normal_script(Some(UnitId(1)), vec![target("hit_retarget", UnitId(2))]);
    let report = run(&battle, script, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(1), 100.0, false),
            (UnitId(1), 20.0, false),
            (UnitId(2), 20.0, false),
            (UnitId(2), 40.0, false),
        ]
    );
    assert_eq!(report["units"][1]["id"], 1);
    assert_eq!(report["units"][1]["energy"], 7.0);
    assert_eq!(report["units"][2]["id"], 2);
    assert_eq!(report["units"][2]["energy"], 0.0);
}

#[test]
fn ally_after_attack_draw_uses_listener_identity_and_original_recipients() {
    let mut battle = input_with_allies(
        vec![
            strike(100., Target::AbilityTarget, false),
            strike(100., Target::EnemyLowestHp, false),
        ],
        vec![unit(UnitId(1), 2.)],
    );
    battle.waves[0].push(unit(UnitId(4), 1.));
    battle.mechanics.triggers = vec![
        Trigger {
            subject: Some(UnitId(0).into()),
            ..trigger(
                BattleEvent::AfterAttack,
                vec![strike(20., Target::AllEnemies, false)],
            )
        },
        Trigger {
            owner: UnitId(1).into(),
            subject: Some(UnitId(0).into()),
            ..trigger(
                BattleEvent::AfterAttack,
                vec![Effect::RetargetAttackRandom {
                    effects: vec![Effect::Energy {
                        amount: 7.,
                        target: Target::ContextTarget,
                    }],
                    empty_effects: vec![],
                }],
            )
        },
    ];
    let script = |id| {
        let mut draw = target("hit_retarget", id);
        draw["actor"] = json!(1);
        normal_script(Some(UnitId(3)), vec![draw])
    };
    assert!(run(&battle, script(UnitId(4)), 42)
        .unwrap_err()
        .contains("illegal hit_retarget target"));
    for (chosen, left, right) in [(UnitId(2), 7., 0.), (UnitId(3), 0., 7.)] {
        let report = run(&battle, script(chosen), 42).unwrap();
        assert_eq!(report["units"][2]["energy"], left);
        assert_eq!(report["units"][3]["energy"], right);
        assert_eq!(report["units"][4]["energy"], 0.);
    }
}

#[test]
fn a_foreign_finish_preserves_the_active_attackers_recipient_snapshot() {
    let mut battle = input_with_allies(
        vec![
            strike(100.0, Target::AbilityTarget, false),
            Effect::AttackFinish,
        ],
        vec![unit(UnitId(1), 1.0)],
    );
    battle.mechanics.triggers = vec![
        Trigger {
            subject: Some(UnitId(0).into()),
            ..trigger(
                BattleEvent::AfterAttack,
                vec![strike(20.0, Target::AllEnemies, false)],
            )
        },
        Trigger {
            owner: UnitId(1).into(),
            subject: Some(UnitId(0).into()),
            ..trigger(BattleEvent::AfterAttack, vec![Effect::AttackFinish])
        },
        Trigger {
            subject: Some(UnitId(1).into()),
            ..trigger(
                BattleEvent::AfterAttack,
                vec![Effect::ForEachAttackTarget {
                    effects: vec![Effect::Energy {
                        amount: 3.0,
                        target: Target::ContextTarget,
                    }],
                }],
            )
        },
    ];
    let report = run(&battle, normal_script(Some(UnitId(2)), vec![]), 42).unwrap();
    assert_eq!(report["units"][2]["id"], 2);
    assert_eq!(report["units"][2]["energy"], 3.0);
    assert_eq!(report["units"][3]["id"], 3);
    assert_eq!(report["units"][3]["energy"], 0.0);
}

#[test]
fn deterministic_branches_are_inferred_and_null_recordings_are_rejected() {
    let mut battle = input(vec![strike(100.0, Target::EnemyRandomUniform, true)]);
    battle.waves[0].truncate(1);
    for (rate, expected) in [(0.0, 100.0), (1.0, 200.0)] {
        battle.allies[0].stats.crit_rate = rate;
        let report = run(&battle, normal_script(None, vec![]), 42).unwrap();
        assert_eq!(damage_events(&report), [(UnitId(1), expected, rate == 1.0)]);
        assert!(run(
            &battle,
            normal_script(None, vec![crit(Some(1), "strike", UnitId(1), rate == 0.0)]),
            42
        )
        .unwrap_err()
        .contains("unused random outcome 0"));
    }
    assert!(run(
        &battle,
        json!({"schema_version":1,"steps":[],"random_outcomes":null}),
        42
    )
    .is_err());
}

#[test]
fn recorded_integers_respect_both_endpoints_and_reject_impossible_rolls() {
    let s = input(vec![
        Effect::RandomInteger {
            key: "roll".into(),
            min: 1,
            max: 7,
        },
        Effect::SetDynamicValue {
            key: "copy".into(),
            value: Expression::Variable { key: "roll".into() },
            target: Target::SelfUnit,
        },
    ]);
    let script = |roll| {
        normal_script(
            None,
            vec![draw(
                Some(1),
                "strike",
                json!({"kind":"random_integer","value":roll}),
            )],
        )
    };
    for roll in [1, 7] {
        let a = run(&s, script(roll), 1).unwrap();
        let b = run(&s, script(roll), 123).unwrap();
        assert_eq!(a["events"], b["events"]);
    }
    for roll in [0, 8] {
        assert!(run(&s, script(roll), 42).unwrap_err().contains("outside"));
    }
}
