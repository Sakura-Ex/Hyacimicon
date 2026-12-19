//! Exercise explicit targets at the live session and replay entry points.

use crate::common;

use battle_core::{
    decision::{Decision, DecisionPoint},
    diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    },
    elements::Element,
    engine::{BattleSession, BattleStep},
    expression::Expression,
    model::*,
    modifiers::{ModifierDefinition, StackMode},
};
use common::{action, damage, scenario, state, unit};
use serde_json::{json, to_value};

fn next(session: &mut BattleSession<'_>) -> Decision {
    match session.advance().unwrap() {
        BattleStep::Decision(decision) => decision.clone(),
        BattleStep::Finished(_) => panic!("expected a battle decision"),
    }
}

fn next_turn(session: &mut BattleSession<'_>) -> Decision {
    loop {
        let decision = next(session);
        if decision.point != DecisionPoint::Insert {
            return decision;
        }
        session.submit(decision.id, None).unwrap();
    }
}

fn finish_without_inserts(mut session: BattleSession<'_>) -> BattleResult {
    while let BattleStep::Decision(decision) = session.advance().unwrap() {
        let choice = if decision.point == DecisionPoint::Insert {
            None
        } else {
            decision.legal.first().cloned()
        };
        let id = decision.id;
        session.submit(id, choice).unwrap();
    }
    session.into_result().unwrap()
}

#[test]
fn blast_binds_selected_enemy_and_preserves_slots_after_queue_replacement() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action(
        "blast",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Blast,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(100.0, Target::ContextTarget)],
        }],
    )];
    let mut s = two_enemies(hero);
    s.waves[0].extend([unit("edge", 1.0), unit("reserve", 1.0)]);
    s.mechanics.queue_capacity = Some(3);
    s.max_actions = 2;
    let mut battle = BattleSession::with_trace(&s, 42, true).unwrap();
    for target in ["low", "reserve"] {
        let turn = next_turn(&mut battle);
        let op = turn.legal[0].clone();
        assert!(battle
            .legal_primary_targets(turn.id, &op)
            .unwrap()
            .contains(&target));
        battle.submit_targeted(turn.id, op, target).unwrap();
    }
    let result = finish_without_inserts(battle);
    assert_eq!(state(&result, "high").hp, 800.0);
    assert_eq!(state(&result, "edge").hp, 1000.0);
    assert_eq!(state(&result, "reserve").hp, 900.0);
}

fn friendly_scene() -> Scenario {
    let mut caster = unit("caster", 100.);
    caster.actions = vec![Action {
        kind: ActionKind::Skill,
        ..action(
            "aid",
            vec![
                Effect::Heal {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 300.,
                    target: Target::AbilityTarget,
                },
                Effect::Energy {
                    amount: 10.,
                    target: Target::AbilityTarget,
                },
            ],
        )
    }];
    let mut left = unit("left", 1.);
    left.initial_hp = 400.;
    let mut support = unit("support", 1.);
    support.initial_hp = 500.;
    let mut beyond = unit("beyond", 1.);
    beyond.initial_hp = 1.;
    let mut s = scenario(
        vec![caster, left, support, beyond],
        vec![vec![unit("enemy", 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
        BattlePosition::Support,
        BattlePosition::Beyond,
    ];
    s.mechanics
        .ally_target_actions
        .insert("caster".into(), ["aid".into()].into());
    s
}

#[test]
fn friendly_choice_binds_once_and_replays_the_same_recipient() {
    let s = friendly_scene();
    let auto = battle_core::engine::simulate(&s, 42).unwrap();
    assert_eq!(state(&auto, "left").hp, 700.);
    assert_eq!(state(&auto, "left").energy, 10.);
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    for target in ["left", "support"] {
        let mut battle = BattleSession::with_trace(&s, 42, true).unwrap();
        let turn = next_turn(&mut battle);
        let op = turn.legal[0].clone();
        assert_eq!(
            battle.legal_primary_targets(turn.id, &op).unwrap(),
            ["caster", "left", "support"]
        );
        for invalid in ["enemy", "beyond", "missing"] {
            assert!(battle
                .submit_targeted(turn.id, op.clone(), invalid)
                .is_err());
            assert_eq!(next(&mut battle).id, turn.id);
        }
        battle.submit_targeted(turn.id, op, target).unwrap();
        let live = finish_without_inserts(battle);
        for (id, hp) in [("left", 400.), ("support", 500.)] {
            assert_eq!(
                state(&live, id).hp,
                hp + if target == id { 300. } else { 0. }
            );
            assert_eq!(state(&live, id).energy, if target == id { 10. } else { 0. });
        }
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1, "steps":[
                {"point":"insert","choice":{"kind":"skip"}},
                {"point":"normal_turn","choice":{"kind":"action","actor":"caster","action":"aid","target":target}}
            ]
        })).unwrap();
        let report = to_value(replay(&file, 42, &script).unwrap()).unwrap();
        for (key, value) in to_value(live).unwrap().as_object().unwrap() {
            assert_eq!(&report[key], value, "{key}");
        }
    }
}

#[test]
fn friendly_ultimate_pays_once_for_the_selected_support() {
    let mut s = friendly_scene();
    let hero = &mut s.allies[0];
    hero.initial_energy = 20.;
    hero.actions[0].kind = ActionKind::Ultimate;
    hero.actions[0].energy_cost = 20.;
    hero.actions.push(common::idle());
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let insert = next(&mut battle);
    battle
        .submit_targeted(insert.id, insert.legal[0].clone(), "support")
        .unwrap();
    let result = finish_without_inserts(battle);
    assert_eq!(state(&result, "caster").energy, 0.);
    assert_eq!(state(&result, "support").hp, 800.);
    assert_eq!(state(&result, "left").hp, 400.);
}

#[test]
fn friendly_binding_requires_a_unique_caster_and_selectable_action() {
    for case in 0..5 {
        let mut s = friendly_scene();
        match case {
            0 => s.allies[0].id = "other".into(),
            1 => s.allies[1].id = "caster".into(),
            2 => s.allies[0].actions[0].id = "other".into(),
            3 => {
                let duplicate = s.allies[0].actions[0].clone();
                s.allies[0].actions.push(duplicate);
            }
            _ => s.allies[0].actions[0].kind = ActionKind::FollowUp,
        }
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn queued_friendly_ultimate_keeps_energy_when_target_becomes_unselectable() {
    let mut s = friendly_scene();
    s.max_actions = 5;
    s.max_av = 101.;
    let lock = s
        .register_status(
            "status 1 lock 4.7\ncontrol turns=1 target",
            Target::AllyLowestHp,
        )
        .unwrap();
    let caster = &mut s.allies[0];
    caster.actions[0].kind = ActionKind::Ultimate;
    caster.actions[0].energy_cost = 20.;
    caster.actions.push(action(
        "prepare",
        vec![
            Effect::Energy {
                amount: 20.,
                target: Target::SelfUnit,
            },
            Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: Target::SelfUnit,
            },
        ],
    ));
    caster.actions.push(action("lock", vec![lock]));
    let mut battle = BattleSession::with_trace(&s, 42, true).unwrap();
    let turn = next_turn(&mut battle);
    battle.submit(turn.id, Some(turn.legal[0].clone())).unwrap();
    let insert = next(&mut battle);
    battle
        .submit_targeted(insert.id, insert.legal[0].clone(), "left")
        .unwrap();
    let extra = next_turn(&mut battle);
    assert_eq!(extra.point, DecisionPoint::ExtraTurn);
    battle
        .submit(extra.id, Some(extra.legal[1].clone()))
        .unwrap();
    let result = finish_without_inserts(battle);
    assert_eq!(state(&result, "caster").energy, 20.);
    assert_eq!(state(&result, "left").hp, 400.);
    assert_eq!(state(&result, "support").hp, 500.);
    assert!(result
        .events
        .iter()
        .any(|e| e.kind == "request_target_invalid" && e.target.as_deref() == Some("left")));
}

#[test]
fn friendly_default_uses_hp_fraction_and_preserves_the_bound_event_target() {
    let mut s = friendly_scene();
    s.allies[2].stats.max_hp = 2000.;
    s.mechanics.triggers.push(Trigger {
        owner: "caster".into(),
        subject: Some("caster".into()),
        event: BattleEvent::BeforeSkillUse,
        action: Some("aid".into()),
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            target: Target::EventTarget,
            amount: 5.,
        }],
    });
    // 500/2000 低于 400/1000。治疗后两者比例相同，后续回能仍给后援。
    let result = battle_core::engine::simulate(&s, 42).unwrap();
    assert_eq!(state(&result, "support").hp, 800.);
    assert_eq!(state(&result, "support").energy, 15.);
    assert_eq!(state(&result, "left").energy, 0.);
    s.allies[2].initial_hp = 800.;
    let tied = battle_core::engine::simulate(&s, 42).unwrap();
    assert_eq!(state(&tied, "left").energy, 15.);
}

#[test]
fn friendly_center_never_splashes_onto_opposing_slots() {
    let mut s = friendly_scene();
    s.waves[0].push(unit("adjacent", 1.));
    s.allies[0].actions[0].effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Blast,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(100., Target::ContextTarget)],
    });
    let result = battle_core::engine::simulate(&s, 42).unwrap();
    assert_eq!(state(&result, "left").hp, 700.);
    assert_eq!(state(&result, "adjacent").hp, 1000.);
}

fn two_enemies(hero: Unit) -> Scenario {
    let mut low = unit("low", 1.0);
    low.initial_hp = 50.0;
    let high = unit("high", 1.0);
    scenario(vec![hero], vec![vec![low, high]])
}

fn ultimate() -> Action {
    Action {
        kind: ActionKind::Ultimate,
        energy_cost: 20.0,
        ..action("ultimate", vec![damage(100.0, Target::AbilityTarget)])
    }
}

/// Use the fixed primary target for both the weakness check and the reduction.
fn gated_toughness() -> Effect {
    Effect::Conditional {
        condition: Condition::AbilityTargetHasWeakness {
            element: Element::Imaginary,
        },
        then_effects: vec![Effect::Toughness {
            amount: 10.0,
            target: Target::AbilityTarget,
        }],
        else_effects: vec![],
    }
}

#[test]
fn bound_target_weakness_controls_toughness_without_retargeting_the_hit() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![Action {
        energy_gain: 20.0,
        sp_gain: 1,
        ..action(
            "strike",
            vec![damage(10.0, Target::AbilityTarget), gated_toughness()],
        )
    }];
    let mut input = two_enemies(hero);
    input.max_actions = 1;
    input.ally_skill_points.initial = 3;
    input.mechanics.toughness = [("low".into(), 20.0), ("high".into(), 20.0)].into();
    input.mechanics.natural_weaknesses = [
        ("low".into(), vec![Element::Wind]),
        ("high".into(), vec![Element::Imaginary]),
    ]
    .into();

    for (selected, other, expected_toughness) in [("high", "low", 10.0), ("low", "high", 20.0)] {
        let mut session = BattleSession::new(&input, 42).unwrap();
        let decision = next_turn(&mut session);
        session
            .submit_targeted(decision.id, decision.legal[0].clone(), selected)
            .unwrap();
        let result = finish_without_inserts(session);
        let selected_input = input.waves[0]
            .iter()
            .find(|unit| unit.id == selected)
            .unwrap();
        let other_input = input.waves[0].iter().find(|unit| unit.id == other).unwrap();
        assert!(state(&result, selected).hp < selected_input.initial_hp);
        assert_eq!(state(&result, other).hp, other_input.initial_hp);
        assert_eq!(state(&result, selected).toughness, expected_toughness);
        assert_eq!(state(&result, other).toughness, 20.0);
        assert_eq!(state(&result, "hero").energy, 20.0);
        assert_eq!(result.ally_skill_points, 4);
    }

    input.waves[0][0].initial_hp = 5.0;
    input.mechanics.natural_weaknesses.remove("low");
    let result = battle_core::engine::simulate(&input, 42).unwrap();
    assert!(!state(&result, "low").alive);
    assert_eq!(state(&result, "low").toughness, 20.0);
    assert_eq!(state(&result, "high").toughness, 20.0);
}

#[test]
fn bound_target_weakness_reads_attached_state_at_each_effect() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action(
        "strike",
        vec![
            damage(10.0, Target::AbilityTarget),
            gated_toughness(),
            Effect::AddModifier {
                id: "implant".into(),
                stacks: Expression::Constant { value: 1.0 },
                target: Target::AbilityTarget,
            },
            gated_toughness(),
            Effect::RemoveModifier {
                id: "implant".into(),
                from_any_source: false,
                target: Target::AbilityTarget,
            },
            gated_toughness(),
        ],
    )];
    let mut input = two_enemies(hero);
    input.max_actions = 1;
    input.mechanics.toughness.insert("low".into(), 40.0);
    input
        .mechanics
        .natural_weaknesses
        .insert("low".into(), vec![]);
    input
        .mechanics
        .modifier_weaknesses
        .insert("implant".into(), vec![Element::Imaginary]);
    input.mechanics.modifier_definitions.insert(
        "implant".into(),
        ModifierDefinition {
            burn_ratio: None,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );

    let result = battle_core::engine::simulate(&input, 42).unwrap();
    assert_eq!(state(&result, "low").toughness, 30.0);
    assert_eq!(state(&result, "high").toughness, 0.0);

    input.mechanics.natural_weaknesses.remove("low");
    let error = battle_core::engine::simulate(&input, 42).unwrap_err();
    assert_eq!(
        error,
        "missing natural weaknesses for ability target \"low\""
    );
}

#[test]
fn ordinary_and_extra_turns_bind_the_explicit_enemy_after_invalid_submissions() {
    let mut hero = unit("hero", 100.0);
    hero.stats.crit_rate = 0.5;
    let mut hit = damage(100.0, Target::AbilityTarget);
    if let Effect::Damage { can_crit, .. } = &mut hit {
        *can_crit = true;
    }
    hero.actions = vec![action(
        "strike",
        vec![
            hit,
            Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: Target::SelfUnit,
            },
        ],
    )];
    let mut input = two_enemies(hero);
    input.max_actions = 2;
    input.waves.push(vec![unit("future", 1.0)]);

    let run = |reject_first: bool| {
        let mut battle = BattleSession::with_trace(&input, 42, true).unwrap();
        let ordinary = next_turn(&mut battle);
        assert_eq!(ordinary.point, DecisionPoint::NormalTurn);
        let op = ordinary.legal[0].clone();
        assert_eq!(
            battle.legal_primary_targets(ordinary.id, &op).unwrap(),
            ["high", "low"]
        );
        if reject_first {
            let original = to_value(&ordinary).unwrap();
            for invalid in ["hero", "missing", "future"] {
                let error = battle
                    .submit_targeted(ordinary.id, op.clone(), invalid)
                    .unwrap_err();
                assert!(error.contains("not an active living enemy"));
                assert_eq!(to_value(next(&mut battle)).unwrap(), original);
            }
            assert_eq!(
                battle
                    .submit_targeted(ordinary.id - 1, op.clone(), "high")
                    .unwrap_err(),
                "stale decision id"
            );
            assert_eq!(to_value(next(&mut battle)).unwrap(), original);
        }
        battle.submit_targeted(ordinary.id, op, "high").unwrap();
        let extra = next_turn(&mut battle);
        assert_eq!(extra.point, DecisionPoint::ExtraTurn);
        battle
            .submit_targeted(extra.id, extra.legal[0].clone(), "high")
            .unwrap();
        finish_without_inserts(battle)
    };

    let chosen = run(true);
    assert_eq!(to_value(&chosen).unwrap(), to_value(run(false)).unwrap());
    assert_eq!(state(&chosen, "low").hp, 50.0);
    assert!(state(&chosen, "high").hp < 1000.0);
    assert_eq!(
        chosen
            .events
            .iter()
            .filter(|e| e.kind == "damage" && e.target.as_deref() == Some("high"))
            .count(),
        2
    );
}

#[test]
fn queued_ultimate_binds_high_enemy_and_never_retargets_a_later_hit() {
    let mut hero = unit("hero", 100.0);
    hero.initial_energy = 20.0;
    hero.actions.push(Action {
        effects: vec![
            damage(2000.0, Target::AbilityTarget),
            damage(20.0, Target::AbilityTarget),
        ],
        ..ultimate()
    });
    let mut input = two_enemies(hero);
    input.max_av = 20.0;
    let mut battle = BattleSession::with_trace(&input, 42, true).unwrap();
    let insert = next(&mut battle);
    assert_eq!(insert.point, DecisionPoint::Insert);
    battle
        .submit_targeted(insert.id, insert.legal[0].clone(), "high")
        .unwrap();
    let result = finish_without_inserts(battle);
    assert_eq!(state(&result, "hero").energy, 0.0);
    assert_eq!(state(&result, "high").hp, 0.0);
    assert_eq!(state(&result, "low").hp, 50.0);
    assert_eq!(
        result
            .events
            .iter()
            .filter(|e| e.kind == "damage")
            .map(|e| e.target.as_deref())
            .collect::<Vec<_>>(),
        [Some("high")]
    );
}

#[test]
fn invalidated_queued_ultimate_does_not_spend_energy_or_take_the_reused_slot() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![
        action(
            "prepare",
            vec![
                Effect::Energy {
                    amount: 20.0,
                    target: Target::SelfUnit,
                },
                Effect::Request {
                    kind: RequestKind::ExtraTurn,
                    action: None,
                    target: Target::SelfUnit,
                },
            ],
        ),
        Action {
            kind: ActionKind::Skill,
            ..action("finish_low", vec![damage(1000.0, Target::EnemyLowestHp)])
        },
        ultimate(),
    ];
    let mut input = two_enemies(hero);
    input.waves[0].push(unit("reserve", 1.0));
    input.mechanics.queue_capacity = Some(2);
    input.max_av = 101.0;
    let mut battle = BattleSession::with_trace(&input, 42, true).unwrap();
    let ordinary = next_turn(&mut battle);
    battle
        .submit(ordinary.id, Some(ordinary.legal[0].clone()))
        .unwrap();
    let insert = next(&mut battle);
    battle
        .submit_targeted(insert.id, insert.legal[0].clone(), "low")
        .unwrap();
    let extra = next_turn(&mut battle);
    assert_eq!(extra.point, DecisionPoint::ExtraTurn);
    battle
        .submit(extra.id, Some(extra.legal[1].clone()))
        .unwrap();
    let refill = next(&mut battle);
    assert!(refill
        .observation
        .units
        .iter()
        .any(|u| u.id == "reserve" && u.alive));
    battle.submit(refill.id, None).unwrap();
    let retry = next(&mut battle);
    assert_eq!(
        battle
            .legal_primary_targets(retry.id, &retry.legal[0])
            .unwrap(),
        ["high", "reserve"]
    );
    assert!(battle
        .submit_targeted(retry.id, retry.legal[0].clone(), "low")
        .is_err());
    let result = finish_without_inserts(battle);
    assert_eq!(state(&result, "hero").energy, 20.0);
    assert_eq!(state(&result, "reserve").hp, 1000.0);
    assert_eq!(state(&result, "high").hp, 1000.0);
    assert!(!result
        .events
        .iter()
        .any(|e| e.kind == "ultimate_turn_start"));
    assert!(result
        .events
        .iter()
        .any(|e| e.kind == "request_target_invalid" && e.target.as_deref() == Some("low")));
}

#[test]
fn ultimate_skips_normal_turn_start_and_hits_the_bound_target() {
    let mut hero = unit("hero", 100.0);
    hero.initial_energy = 20.0;
    hero.actions.push(ultimate());
    let mut input = two_enemies(hero);
    input.max_av = 20.0;
    input.mechanics.triggers.push(Trigger {
        owner: "hero".into(),
        subject: Some("hero".into()),
        event: BattleEvent::TurnStart,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![damage(1000.0, Target::EnemyLowestHp)],
    });
    let mut battle = BattleSession::with_trace(&input, 42, true).unwrap();
    let insert = next(&mut battle);
    battle
        .submit_targeted(insert.id, insert.legal[0].clone(), "low")
        .unwrap();
    let result = finish_without_inserts(battle);
    assert_eq!(state(&result, "hero").energy, 0.0);
    assert_eq!(state(&result, "low").hp, 0.0);
    assert_eq!(state(&result, "high").hp, 1000.0);
    assert!(!result
        .events
        .iter()
        .any(|e| e.kind == "request_target_invalid"));
    assert!(result.events.iter().any(|e| e.kind == "extra_turn_end"));
    assert!(result
        .events
        .iter()
        .any(|e| e.action.as_deref() == Some("ultimate") && e.kind == "action"));
}

#[test]
fn rejects_ambiguous_ids_and_actions_without_an_explicit_bound_hit() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![
        action("strike", vec![damage(10.0, Target::AbilityTarget)]),
        action("aoe", vec![damage(10.0, Target::AllEnemies)]),
        action("random", vec![damage(10.0, Target::EnemyRandomUniform)]),
        action(
            "random_bounce",
            vec![Effect::DynamicBounce {
                hits: Expression::Constant { value: 3. },
                selection: BounceSelection::Random,
                repeat_factor: 1.0,
                effects: vec![damage(10.0, Target::ContextTarget)],
            }],
        ),
    ];
    let mut input = two_enemies(hero);
    input.waves[0].push(unit("high", 1.0));
    let mut battle = BattleSession::new(&input, 42).unwrap();
    let decision = next_turn(&mut battle);
    let op = decision.legal[0].clone();
    assert_eq!(
        battle.legal_primary_targets(decision.id, &op).unwrap(),
        ["low"]
    );
    assert_eq!(
        battle.submit_targeted(decision.id, op, "high").unwrap_err(),
        "ambiguous primary target \"high\""
    );
    for op in &decision.legal[1..] {
        assert_eq!(
            battle
                .submit_targeted(decision.id, op.clone(), "low")
                .unwrap_err(),
            "action does not accept a primary enemy target"
        );
    }
    assert_eq!(
        to_value(next(&mut battle)).unwrap(),
        to_value(decision).unwrap()
    );
}

#[test]
fn primary_target_after_wave_change_resolves_past_the_hidden_opening_actor() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action("strike", vec![damage(100.0, Target::AbilityTarget)])];
    let mut input = two_enemies(hero);
    let second_wave = input.waves.pop().unwrap();
    let mut first = unit("first", 1.0);
    first.initial_hp = 1.0;
    input.waves = vec![vec![first], second_wave];
    input.max_actions = 2;
    input.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "train-source".into(),
        stats: unit("unused", 999.0).stats,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("pass", vec![damage(100.0, Target::AllEnemies)])
        },
    });
    let mut battle = BattleSession::with_trace(&input, 42, true).unwrap();
    let turn = next_turn(&mut battle);
    assert_eq!(turn.observation.units.len(), 4);
    assert_eq!(
        battle
            .legal_primary_targets(turn.id, &turn.legal[0])
            .unwrap(),
        ["high", "low"]
    );
    battle
        .submit_targeted(turn.id, turn.legal[0].clone(), "high")
        .unwrap();
    let result = finish_without_inserts(battle);
    assert_eq!(result.waves_cleared, 1);
    assert_eq!(state(&result, "low").hp, 50.0);
    assert_eq!(state(&result, "high").hp, 900.0);
}

#[test]
fn replay_names_the_selected_target_and_matches_the_live_session() {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action("strike", vec![damage(100.0, Target::AbilityTarget)])];
    let mut input = two_enemies(hero);
    input.max_actions = 1;
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&input).unwrap()).unwrap();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version": 1,
        "steps": [
            {"point":"insert", "choice":{"kind":"skip"}},
            {"point":"normal_turn", "choice":{"kind":"action","actor":"hero","action":"strike","target":"high"}}
        ]
    })).unwrap();
    let report = to_value(replay(&file, 42, &script).unwrap()).unwrap();
    let mut battle = BattleSession::with_trace(&file.battle, 42, true).unwrap();
    let turn = next_turn(&mut battle);
    battle
        .submit_targeted(turn.id, turn.legal[0].clone(), "high")
        .unwrap();
    let live = to_value(finish_without_inserts(battle)).unwrap();
    for (key, value) in live.as_object().unwrap() {
        assert_eq!(&report[key], value, "{key}");
    }
    assert_eq!(report["steps"][1]["choice"]["target"], "high");
    assert!(serde_json::from_value::<ReplayScript>(json!({
        "schema_version":1, "steps":[{"point":"insert","choice":{"kind":"skip","target":"high"}}]
    }))
    .is_err());
}
