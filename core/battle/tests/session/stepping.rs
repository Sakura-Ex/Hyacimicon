//! 分步调用、外部选招、暂停稳定性与两个独立结算触发的回归。
use crate::common;

use battle_core::{
    decision::{Decision, DecisionPoint, Operation},
    diagnostics::simulate,
    engine::{BattleSession, BattleStep},
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use common::*;

fn decision(session: &mut BattleSession<'_>) -> Decision {
    match session.advance().unwrap() {
        BattleStep::Decision(value) => value.clone(),
        BattleStep::Finished(_) => panic!("expected a decision"),
    }
}

fn finish(mut session: BattleSession<'_>) -> BattleResult {
    loop {
        let (id, choice) = match session.advance().unwrap() {
            BattleStep::Decision(d) => (d.id, d.legal.first().cloned()),
            BattleStep::Finished(_) => return session.into_result().unwrap(),
        };
        session.submit(id, choice).unwrap();
    }
}

fn turn(session: &mut BattleSession<'_>) -> Decision {
    loop {
        let d = decision(session);
        if d.point != DecisionPoint::Insert {
            return d;
        }
        session.submit(d.id, None).unwrap();
    }
}

fn interrupt_case() -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions.push(Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action("skill", vec![damage(20.0, Target::AllEnemies)])
    });
    let mut support = unit(UnitId(1), 1.0);
    support.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 20.0,
        sp_gain: 1,
        ..action("ult", vec![damage(10.0, Target::AbilityTarget)])
    });
    let mut input = scenario(vec![hero, support], vec![vec![unit(UnitId(2), 1.0)]]);
    input.max_av = 101.0;
    input.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::TurnStart,
        vec![Effect::Energy {
            amount: 20.0,
            target: Target::SelfUnit,
        }],
    ));
    input
}

#[test]
fn targeted_ultimate_during_selection_restores_the_same_turn_and_refreshes_legality() {
    let input = interrupt_case();
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let first = turn(&mut session);
    assert_eq!(first.point, DecisionPoint::NormalTurn);
    assert_eq!(first.legal.len(), 2);
    let ult = first.legal.iter().find(|op| op.actor == 1).unwrap().clone();
    assert!(session
        .submit_targeted(first.id, ult.clone(), UnitId(999))
        .is_err());
    session.submit_targeted(first.id, ult, UnitId(2)).unwrap();
    let resumed = decision(&mut session);
    assert_eq!(resumed.point, DecisionPoint::NormalTurn);
    assert_ne!(first.id, resumed.id);
    assert!(session
        .submit(first.id, Some(first.legal[0].clone()))
        .is_err());
    close(resumed.observation.now, 100.0);
    close(resumed.observation.units[1].energy, 0.0);
    assert_eq!(resumed.observation.ally_skill_points, 1);
    assert!(resumed.legal.iter().all(|op| op.actor == 0));
    let skill = resumed
        .legal
        .iter()
        .find(|op| op.action == 1)
        .unwrap()
        .clone();
    session.submit(resumed.id, Some(skill)).unwrap();
    let result = finish(session);
    close(state(&result, UnitId(2)).hp, 970.0);
    let costs: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == "energy_cost" && e.action.as_deref() == Some("ult"))
        .map(|e| e.amount)
        .collect();
    assert_eq!(costs, [Some(20.0)]);
    for kind in ["normal_turn_start", "normal_turn_end"] {
        assert_eq!(
            result.events.iter().filter(|e| e.kind == kind).count(),
            1,
            "{kind}"
        );
    }
}

#[test]
fn queued_extra_turn_blocks_a_later_ultimate_until_the_natural_turn_ends() {
    let mut input = interrupt_case();
    input.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::TurnStart,
        vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        }],
    ));
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let first = turn(&mut session);
    let ult = first.legal.iter().find(|op| op.actor == 1).unwrap().clone();
    session.submit(first.id, Some(ult.clone())).unwrap();
    let still = decision(&mut session);
    assert_eq!(still.point, DecisionPoint::NormalTurn);
    close(still.observation.units[1].energy, 20.0);
    assert!(!still.legal.contains(&ult));
    session
        .submit(still.id, Some(still.legal[0].clone()))
        .unwrap();
    let extra = turn(&mut session);
    assert_eq!(extra.point, DecisionPoint::ExtraTurn);
    close(extra.observation.units[0].remaining_distance, 10000.0);
    close(extra.observation.units[1].energy, 20.0);
    session
        .submit(extra.id, Some(extra.legal[0].clone()))
        .unwrap();
    let result = finish(session);
    let events: Vec<_> = result
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.kind.as_str(),
                "normal_turn_end" | "extra_turn_start" | "ultimate_turn_start" | "action"
            )
        })
        .map(|e| e.action.as_deref().unwrap_or(&e.kind))
        .collect();
    assert_eq!(
        events,
        [
            "wait",
            "normal_turn_end",
            "extra_turn_start",
            "wait",
            "ultimate_turn_start",
            "ult"
        ]
    );
}

#[test]
fn a_lethal_interrupt_does_not_restore_a_dead_actors_choice() {
    let mut input = interrupt_case();
    input.allies[0].initial_hp = 1.0;
    input.allies[1].actions[1].effects = vec![damage(1.0, Target::AllyLowestHp)];
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let first = turn(&mut session);
    let ult = first.legal.iter().find(|op| op.actor == 1).unwrap().clone();
    session.submit(first.id, Some(ult)).unwrap();
    let result = finish(session);
    assert!(!state(&result, UnitId(0)).alive);
    assert_eq!(result.actions, 1);
    assert_eq!(
        result
            .events
            .iter()
            .filter(|e| e.kind == "normal_turn_end")
            .count(),
        1
    );
}

#[test]
fn an_ultimate_queued_first_at_turn_start_runs_before_the_normal_and_extra_actions() {
    let mut input = interrupt_case();
    input.mechanics.triggers[0].effects.extend([
        Effect::Request {
            kind: RequestKind::Ultimate,
            action: Some("ult".into()),
            target: Target::SelfUnit,
        },
        Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some("wait".into()),
            target: Target::SelfUnit,
        },
    ]);
    let report = simulate(&input, 7, true).unwrap();
    let events: Vec<_> = report
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.kind.as_str(),
                "normal_turn_start" | "normal_turn_end" | "action"
            )
        })
        .map(|e| (e.actor.clone(), e.action.as_deref().unwrap_or(&e.kind)))
        .collect();
    assert_eq!(
        events,
        [
            (EventId::Unit(UnitId(0)), "normal_turn_start"),
            (EventId::Unit(UnitId(1)), "ult"),
            (EventId::Unit(UnitId(0)), "wait"),
            (EventId::Unit(UnitId(0)), "normal_turn_end"),
            (EventId::Unit(UnitId(1)), "wait")
        ]
    );
    let automatic = battle_core::engine::simulate(&input, 7).unwrap();
    assert_eq!(automatic.actions, 3);
    close(state(&automatic, UnitId(2)).hp, 990.0);
}

#[test]
fn battle_clock_validates_explicit_cycle_allowances() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    input.max_av = 199.0;
    input.mechanics.cycles = vec![50.0, 100.0];
    assert_eq!(
        BattleSession::new(&input, 42).err().as_deref(),
        Some("mechanics.cycles sum to 150 AV, expected max_av 199"),
    );
    input.mechanics.cycles = vec![f64::MAX, f64::MAX];
    assert_eq!(
        BattleSession::new(&input, 42).err().as_deref(),
        Some("nonfinite mechanics.cycles total AV"),
    );
    input.mechanics.cycles = vec![200.0, -1.0];
    assert_eq!(
        BattleSession::new(&input, 42).err().as_deref(),
        Some("mechanics.cycles must contain finite, non-negative AV"),
    );
    input.max_av = 0.3;
    input.mechanics.cycles = vec![0.1, 0.2];
    let result = finish(BattleSession::new(&input, 42).unwrap());
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    assert_eq!(result.remaining_av, 0.0);
    close(result.elapsed_av, 0.3);
}

#[test]
fn battle_clock_rejects_overflow_hidden_by_forward_rounding() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    input.max_av = f64::from_bits(f64::MAX.to_bits() - 1);
    let half_ulp = 2.0_f64.powi(970);
    input.mechanics.cycles = vec![input.max_av, half_ulp, half_ulp, half_ulp];
    assert_eq!(input.mechanics.cycles.iter().sum::<f64>(), input.max_av);
    assert_eq!(
        BattleSession::new(&input, 42).err().as_deref(),
        Some("nonfinite mechanics.cycles total AV"),
    );
    input.mechanics.cycles.pop();
    let first = decision(&mut BattleSession::new(&input, 42).unwrap());
    assert_eq!(first.observation.remaining_av, f64::MAX);
}

#[test]
fn battle_clock_preserves_battle_order_rounding_of_fractional_av() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    input.max_av = 0.61;
    input.mechanics.cycles = vec![0.01, 0.1, 0.2, 0.3];
    let first = decision(&mut BattleSession::new(&input, 42).unwrap());
    assert_eq!(first.observation.remaining_av, 0.6100000000000001);
}

#[test]
fn battle_clock_checks_aggregation_after_a_cycle_transition() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    input.max_av = f64::from_bits(f64::MAX.to_bits() - 1);
    let half_ulp = 2.0_f64.powi(970);
    input.mechanics.cycles = vec![0.0, input.max_av, half_ulp, half_ulp, half_ulp];
    let mut battle = BattleSession::new(&input, 42).unwrap();
    assert_eq!(
        battle.advance().unwrap_err(),
        "nonfinite mechanics.cycles total AV"
    );
}

fn hook(owner: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: Some(EventId::Unit(UnitId(0))),
        action: None,
        uses: 1,
        effects,
        expires_on: None,
        duration: 0,
    }
}

#[test]
fn discarded_requests_and_pure_effects_only_offer_newly_unlocked_ultimates() {
    for unlock in [false, true] {
        let mut hero = unit(UnitId(0), 100.);
        hero.initial_energy = 10.;
        for (id, energy_cost) in [("ready", 10.), ("later", 20.)] {
            hero.actions.push(Action {
                kind: ActionKind::Ultimate,
                energy_cost,
                ..action(id, vec![damage(1., Target::AllEnemies)])
            });
        }
        let mut ally = unit(UnitId(1), 1.);
        ally.actions.push(Action {
            kind: ActionKind::InsertEffects,
            ..action(
                "refill",
                vec![Effect::Energy {
                    amount: 10.,
                    target: Target::AllAllies,
                }],
            )
        });
        let mut s = scenario(vec![hero, ally], vec![vec![unit(UnitId(2), 1.)]]);
        s.max_av = 10.;
        let mut effects = vec![Effect::Request {
            kind: RequestKind::InsertEffects,
            action: Some("refill".into()),
            target: Target::SelfUnit,
        }];
        if !unlock {
            effects.push(restrict_turn(
                &mut s,
                "lock",
                Permission::Action,
                Target::SelfUnit,
                None,
            ));
        }
        s.mechanics
            .register_trigger(Trigger::new(UnitId(1), BattleEvent::BattleStart, effects));
        let mut session = BattleSession::new(&s, 7).unwrap();
        let d = decision(&mut session);
        assert_eq!(d.legal.len(), 1);
        assert_eq!(d.legal[0].action, 1);
        session.submit(d.id, None).unwrap();
        if unlock {
            let d = decision(&mut session);
            assert_eq!(d.legal.len(), 1);
            assert_eq!(d.legal[0].action, 2);
            session.submit(d.id, None).unwrap();
        }
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));
    }
}

#[test]
fn paused_reads_invalid_choices_and_stale_ids_leave_the_decision_unchanged() {
    let mut hero = unit(UnitId(0), 100.0);
    let mut skill = action("paid", vec![damage(10.0, Target::AllEnemies)]);
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    hero.actions.insert(0, skill);
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    s.ally_skill_points.initial = 3;
    s.max_actions = 1;
    let input = s;
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let insert = decision(&mut session);
    assert_eq!(insert.point, DecisionPoint::Insert);
    session.submit(insert.id, None).unwrap();
    let d = decision(&mut session);
    assert_eq!(d.point, DecisionPoint::NormalTurn);
    assert_eq!(d.observation.ally_skill_points, 3);
    assert_eq!(d.observation.enemy_skill_points, 0);
    close(d.observation.remaining_av, 900.0);
    let encoded = serde_json::to_value(&d).unwrap();
    for _ in 0..3 {
        assert_eq!(
            serde_json::to_value(decision(&mut session)).unwrap(),
            encoded
        );
    }
    assert_eq!(
        session
            .submit(insert.id, d.legal.first().cloned())
            .unwrap_err(),
        "stale decision id"
    );
    assert_eq!(
        session
            .submit(
                d.id,
                Some(Operation {
                    actor: 999,
                    action: 999
                })
            )
            .unwrap_err(),
        "policy returned an illegal operation"
    );
    assert_eq!(
        session.submit(d.id, None).unwrap_err(),
        "turn policy declined all legal actions"
    );
    assert_eq!(
        serde_json::to_value(decision(&mut session)).unwrap(),
        encoded
    );
    session.submit(d.id, d.legal.first().cloned()).unwrap();
    assert_eq!(
        session.submit(d.id, d.legal.first().cloned()).unwrap_err(),
        "battle is not awaiting a decision"
    );
    let result = finish(session);
    assert_eq!(result.actions, 1);
    assert_eq!(result.ally_skill_points, 2);
    close(state(&result, UnitId(1)).hp, 990.0);
}

#[test]
fn step_by_step_replays_the_full_existing_scenarios_and_independent_sessions() {
    for raw in [
        include_str!("../../examples/duel.json"),
        include_str!("../../examples/team-waves.json"),
        include_str!("../../examples/revival-budget.json"),
        include_str!("../../examples/anaxa-s2-full-battle.json"),
    ] {
        let input = battle_core::diagnostics::ScenarioFile::from_slice(raw.as_bytes())
            .unwrap()
            .battle;
        let mut left = BattleSession::with_trace(&input, 7, true).unwrap();
        let mut right = BattleSession::with_trace(&input, 42, true).unwrap();
        for session in [&mut left, &mut right] {
            let d = decision(session);
            session.submit(d.id, d.legal.first().cloned()).unwrap();
        }
        for (seed, session) in [(42, right), (7, left)] {
            let result = finish(session);
            let expected = simulate(&input, seed, true).unwrap();
            assert_eq!(
                serde_json::to_value(result).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }
}

#[test]
fn shared_scenario_keeps_speed_and_break_local_to_each_session() {
    let mut hero = unit(UnitId(0), 200.0);
    hero.actions = vec![action(
        "slow_and_break",
        vec![
            Effect::Speed {
                value: 50.0,
                target: Target::AllEnemies,
            },
            Effect::Toughness {
                amount: 10.0,
                target: Target::AllEnemies,
            },
        ],
    )];
    let mut enemy = unit(UnitId(1), 100.0);
    enemy.stats.toughness_broken = false;
    let mut input = scenario(vec![hero], vec![vec![enemy]]);
    input.mechanics.toughness.insert(UnitId(1), 10.0);
    input.max_actions = 1;
    let left = BattleSession::new(&input, 7).unwrap();
    let mut right = BattleSession::new(&input, 7).unwrap();
    let result = finish(left);
    let broken = state(&result, UnitId(1));
    close(broken.speed, 50.0);
    close(broken.toughness, 0.0);

    let start = turn(&mut right);
    let fresh = &start.observation.units[1];
    assert_eq!(fresh.id, UnitId(1));
    close(fresh.speed, 100.0);
    close(fresh.toughness, 10.0);
    close(input.waves[0][0].stats.speed, 100.0);
    assert!(!input.waves[0][0].stats.toughness_broken);
}

#[test]
fn observations_refresh_variables_and_statuses_when_slots_are_reused() {
    let mut s = scenario(
        vec![
            unit(UnitId(0), 150.),
            unit(UnitId(1), 140.),
            unit(UnitId(2), 130.),
        ],
        vec![vec![unit(UnitId(3), 1.)]],
    );
    s.max_actions = 3;
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [("z".into(), 0.)].into());
    for id in ["x", "replacement"] {
        s.mechanics.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 3,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                properties: vec![],
            },
        );
    }
    let set = |key: &str, value| Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Constant { value },
        target: Target::AllAllies,
    };
    let add = |id: &str, value| Effect::AddModifier {
        id: id.into(),
        stacks: Expression::Constant { value },
        target: Target::AllAllies,
    };
    let remove = |id: &str| Effect::RemoveModifier {
        id: id.into(),
        from_any_source: true,
        target: Target::AllAllies,
    };
    s.allies[0].actions = vec![action("one", vec![set("z", -0.), add("x", 1.)])];
    s.allies[1].actions = vec![action(
        "two",
        vec![set("z", 4.), remove("x"), add("replacement", 3.)],
    )];
    s.allies[2].actions = vec![action("three", vec![set("a", 7.), remove("replacement")])];
    let mut session = BattleSession::new(&s, 7).unwrap();
    let first = turn(&mut session);
    session
        .submit(first.id, first.legal.first().cloned())
        .unwrap();
    for (value, id, source, stacks, ticks) in [
        (-0.0_f64, "x", UnitId(0), 1, 2),
        (4., "replacement", UnitId(1), 3, 3),
    ] {
        let d = turn(&mut session);
        let u = &d.observation.units[0];
        assert_eq!(u.dynamic_values[&"z".into()].to_bits(), value.to_bits());
        assert_eq!(u.modifiers.len(), 1);
        let m = &u.modifiers[0];
        assert_eq!(
            (m.id.as_str(), &m.source, m.stacks, m.remaining_ticks),
            (id, &EventId::Unit(source), stacks, Some(ticks))
        );
        session.submit(d.id, d.legal.first().cloned()).unwrap();
    }
    let r = finish(session);
    assert!(r.units[0].modifiers.is_empty());
    assert_eq!(
        r.units[0].dynamic_values,
        [("a".into(), 7.), ("z".into(), 4.)].into()
    );
    assert_eq!(
        serde_json::to_value(&r).unwrap(),
        serde_json::to_value(simulate(&s, 7, false).unwrap()).unwrap()
    );
}

#[test]
fn refreshed_observation_keeps_history_and_replaces_inactive_axes() {
    let mut hero = unit(UnitId(0), 200.);
    hero.actions = vec![action("clear", vec![damage(2000., Target::AllEnemies)])];
    let s = scenario(
        vec![hero],
        vec![
            vec![
                unit(UnitId(1), 10.),
                unit(UnitId(2), 100.),
                unit(UnitId(3), 50.),
            ],
            vec![unit(UnitId(4), 10.), unit(UnitId(5), 10.)],
        ],
    );
    let mut session = BattleSession::new(&s, 7).unwrap();
    let first = turn(&mut session);
    session
        .submit(first.id, first.legal.first().cloned())
        .unwrap();
    let second = turn(&mut session);
    let axis_ids = |d: &Decision| {
        d.observation
            .axis
            .iter()
            .map(|a| a.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        axis_ids(&first),
        [
            EventId::Unit(UnitId(0)),
            EventId::Unit(UnitId(2)),
            EventId::Unit(UnitId(3)),
            EventId::Unit(UnitId(1))
        ]
    );
    assert_eq!(
        axis_ids(&second),
        [
            EventId::Unit(UnitId(0)),
            EventId::Unit(UnitId(4)),
            EventId::Unit(UnitId(5))
        ]
    );
    let units = &second.observation.units;
    assert_eq!(units.len(), 6);
    assert!(units[1..4].iter().all(|u| !u.alive));
    assert!(units[4..].iter().all(|u| u.alive));
    assert_eq!(units[4].id, UnitId(4));
    assert_eq!(units[5].id, UnitId(5));
    assert!(session
        .submit(first.id, first.legal.first().cloned())
        .is_err());
    assert_eq!(
        serde_json::to_vec(&second).unwrap(),
        serde_json::to_vec(&decision(&mut session)).unwrap()
    );
    let result = finish(session);
    assert_eq!(result.waves_cleared, 2);
    assert!(result.units.iter().skip(1).all(|u| !u.alive));
}

#[test]
fn linked_attacks_refresh_the_observers_charge_at_the_next_insert() {
    let input = battle_core::diagnostics::ScenarioFile::from_slice(include_bytes!(
        "../../examples/linked-counter.json"
    ))
    .unwrap()
    .battle;
    let mut session = BattleSession::new(&input, 42).unwrap();
    let sweep = turn(&mut session);
    session
        .submit(sweep.id, sweep.legal.first().cloned())
        .unwrap();

    // 守卫反击后有 5 点，主人和忆灵的攻击各加 0.5 点。
    let joint = turn(&mut session);
    let observer = &joint.observation.units[1];
    assert_eq!(observer.id, UnitId(1));
    assert_eq!(observer.ultimate_resource, Some(5.));
    session
        .submit(joint.id, joint.legal.first().cloned())
        .unwrap();
    let insert = decision(&mut session);
    assert_eq!(insert.point, DecisionPoint::Insert);
    assert_eq!(insert.observation.units[1].ultimate_resource, Some(6.));
    assert!(insert.legal.iter().any(|op| op.actor == 1));
}

#[test]
fn automatic_matches_observed_choices_and_trace_for_fixed_seeds() {
    use battle_core::{decision::Observation, diagnostics, engine};

    for raw in [
        include_str!("../../examples/duel.json"),
        include_str!("../../examples/team-waves.json"),
        include_str!("../../examples/anaxa-s2-full-battle.json"),
        include_str!("../../examples/linked-counter.json"),
    ] {
        let input = diagnostics::ScenarioFile::from_slice(raw.as_bytes())
            .unwrap()
            .battle;
        for seed in 0..32 {
            let mut saw_axis = false;
            let mut first = |_: DecisionPoint, state: &Observation, legal: &[Operation]| {
                assert!(!state.units.is_empty());
                saw_axis |= !state.axis.is_empty();
                legal.first().cloned()
            };
            let mut observed =
                diagnostics::simulate_with_policy(&input, seed, true, &mut || false, &mut first)
                    .unwrap();
            assert!(saw_axis);
            assert!(!observed.events.is_empty());
            let traced = simulate(&input, seed, true).unwrap();
            assert_eq!(
                serde_json::to_vec(&traced).unwrap(),
                serde_json::to_vec(&observed).unwrap(),
                "trace seed {seed}"
            );
            observed.events.clear();
            let fast = engine::simulate(&input, seed).unwrap();
            assert_eq!(
                serde_json::to_vec(&fast).unwrap(),
                serde_json::to_vec(&observed).unwrap(),
                "result seed {seed}"
            );
        }
    }
}

#[test]
fn an_external_policy_can_choose_a_different_action_without_changing_the_engine() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("basic", vec![damage(1.0, Target::AllEnemies)])];
    let mut skill = action("skill", vec![damage(1000.0, Target::AllEnemies)]);
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    hero.actions.push(skill);
    let mut enemy = unit(UnitId(1), 50.0);
    enemy.actions = vec![action("kill", vec![damage(1000.0, Target::AllEnemies)])];
    let mut s = scenario(vec![hero], vec![vec![enemy]]);
    s.ally_skill_points.initial = 3;
    let input = s;
    assert_eq!(simulate(&input, 7, false).unwrap().outcome, Outcome::Defeat);
    let mut session = BattleSession::with_trace(&input, 7, false).unwrap();
    let d = turn(&mut session);
    session.submit(d.id, d.legal.last().cloned()).unwrap();
    let result = finish(session);
    assert_eq!(result.outcome, Outcome::Victory);
    assert_eq!(result.actions, 1);
    assert_eq!(result.ally_skill_points, 2);
}

#[test]
fn replacement_ultimates_keep_priority_and_visible_indices_after_opening_event() {
    let ready = |id: UnitId| {
        let mut u = unit(id, 50.);
        u.initial_energy = 100.;
        for name in ["first", "second"] {
            u.actions.push(Action {
                kind: ActionKind::Ultimate,
                energy_cost: 100.,
                ..action(name, vec![damage(1., Target::AbilityTarget)])
            });
        }
        u
    };
    for queue in [false, true] {
        let old = vec![
            unit(UnitId(1), 50.),
            unit(UnitId(2), 50.),
            unit(UnitId(3), 50.),
        ];
        let new = vec![ready(UnitId(4)), ready(UnitId(5)), ready(UnitId(6))];
        let waves = if queue {
            vec![old.into_iter().chain(new).collect()]
        } else {
            vec![old, new]
        };
        let mut s = scenario(vec![unit(UnitId(0), 100.)], waves);
        s.mechanics.queue_capacity = queue.then_some(3);
        s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
            id: "opening".into(),
            stats: unit(UnitId(0), 100.).stats,
            action: Action {
                kind: ActionKind::FollowUp,
                ..action("clear", vec![damage(2000., Target::AllEnemies)])
            },
        });
        s.mechanics.ultimate_priority = [
            (UnitId(4), i32::MIN),
            (UnitId(5), i32::MAX),
            (UnitId(6), i32::MAX),
        ]
        .into();
        for (larger, order) in [(true, [5, 6, 4]), (false, [4, 5, 6])] {
            s.mechanics.larger_priority_first = larger;
            let mut session = BattleSession::new(&s, 7).unwrap();
            let initial = decision(&mut session);
            assert!(initial.legal.is_empty());
            session.submit(initial.id, None).unwrap();
            let after = decision(&mut session);
            assert_eq!(after.point, DecisionPoint::Insert);
            let expected: Vec<_> = order
                .into_iter()
                .flat_map(|actor| [1, 2].map(|action| Operation { actor, action }))
                .collect();
            assert_eq!(after.legal, expected);
            session.submit(after.id, Some(expected[0].clone())).unwrap();
            let next = decision(&mut session);
            assert_eq!(next.legal, expected[2..]);
        }
    }
}

#[test]
fn selecting_an_ultimate_queues_it_and_payment_happens_on_actual_turn_entry() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.initial_energy = 100.0;
    let mut ultimate = action("ultimate", vec![damage(1000.0, Target::AllEnemies)]);
    ultimate.kind = ActionKind::Ultimate;
    ultimate.energy_cost = 100.0;
    hero.actions.insert(0, ultimate);
    let input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let d = decision(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    close(d.observation.units[0].energy, 100.0);
    session.submit(d.id, d.legal.first().cloned()).unwrap();
    let result = finish(session);
    assert_eq!(result.outcome, Outcome::Victory);
    close(state(&result, UnitId(0)).energy, 0.0);
    assert_eq!(
        result
            .events
            .iter()
            .filter(|e| e.kind == "energy_cost")
            .count(),
        1
    );
    assert_eq!(result.actions, 1);
}

#[test]
fn cancellation_while_waiting_returns_an_incomplete_snapshot_without_an_action() {
    let input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let d = turn(&mut session);
    close(d.observation.now, 100.0);
    let first = match session.advance_cancellable(&mut || true).unwrap() {
        BattleStep::Finished(result) => {
            assert_eq!(result.termination, Termination::Cancelled);
            assert_eq!(result.outcome, Outcome::Incomplete);
            assert_eq!(result.actions, 0);
            close(result.elapsed_av, 100.0);
            assert!(!result.events.is_empty());
            serde_json::to_vec(result).unwrap()
        }
        BattleStep::Decision(_) => panic!("cancellation must end this session"),
    };
    let BattleStep::Finished(repeated) = session.advance().unwrap() else {
        panic!("finished session requested another decision")
    };
    assert_eq!(serde_json::to_vec(repeated).unwrap(), first);
    assert_eq!(
        serde_json::to_vec(&session.into_result().unwrap()).unwrap(),
        first
    );
}

#[test]
fn cancellation_after_insert_submission_prevents_time_advance_and_ultimate_payment() {
    for choose_ultimate in [false, true] {
        let mut hero = unit(UnitId(0), 100.0);
        hero.initial_energy = 100.0;
        if choose_ultimate {
            let mut ultimate = action("ultimate", vec![damage(1000.0, Target::AllEnemies)]);
            ultimate.kind = ActionKind::Ultimate;
            ultimate.energy_cost = 100.0;
            hero.actions.insert(0, ultimate);
        }
        let input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
        let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
        let d = decision(&mut session);
        assert_eq!(d.point, DecisionPoint::Insert);
        let choice = if choose_ultimate {
            d.legal.first().cloned()
        } else {
            None
        };
        session.submit(d.id, choice).unwrap();
        let mut polls = 0;
        match session
            .advance_cancellable(&mut || {
                polls += 1;
                true
            })
            .unwrap()
        {
            BattleStep::Finished(result) => {
                assert_eq!(result.outcome, Outcome::Incomplete);
                assert_eq!(result.termination, Termination::Cancelled);
                assert_eq!(result.actions, 0);
                close(result.elapsed_av, 0.0);
                close(state(result, UnitId(0)).energy, 100.0);
                close(state(result, UnitId(1)).hp, 1000.0);
                assert!(!result.events.iter().any(|e| e.kind == "energy_cost"));
            }
            BattleStep::Decision(_) => panic!("resume must observe cancellation first"),
        }
        assert_eq!(polls, 1);
        let mut polled_again = false;
        assert!(matches!(
            session
                .advance_cancellable(&mut || {
                    polled_again = true;
                    true
                })
                .unwrap(),
            BattleStep::Finished(_)
        ));
        assert!(!polled_again);
    }
}

#[test]
fn execution_error_ends_the_session_and_cannot_be_retried_on_partially_changed_state() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions[0].effects = vec![Effect::DynamicEnergy {
        amount: Expression::Variable {
            key: "missing".into(),
        },
        target: Target::SelfUnit,
    }];
    let input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let d = turn(&mut session);
    let error = session.submit(d.id, d.legal.first().cloned()).unwrap_err();
    assert_eq!(error, "unresolved dynamic key missing");
    assert_eq!(session.advance().unwrap_err(), error);
    assert_eq!(session.into_result().unwrap_err(), error);
}

fn exhausted_during_action() -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("strike", vec![damage(1.0, Target::AllEnemies)])];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    s.mechanics.currency_wars_revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 50.0,
    });
    s.max_av = 150.0;
    s.max_actions = 1;
    // 显式命中监听造成伤害，用于软件调度回归；没有隐含自伤或真实技能认定。
    s.mechanics.triggers = vec![hook(
        UnitId(1),
        BattleEvent::Hit,
        vec![damage(1000.0, Target::AllEnemies)],
    )];
    s
}

#[test]
fn zero_budget_does_not_interrupt_an_entered_turn_and_turn_end_precedes_cycle_end() {
    let mut s = exhausted_during_action();
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::TurnEnd,
        vec![Effect::Energy {
            amount: 7.0,
            target: Target::SelfUnit,
        }],
    ));
    let input = s;
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let d = turn(&mut session);
    assert_eq!(d.point, DecisionPoint::NormalTurn);
    close(d.observation.cycle_remaining_av, 50.0);
    close(d.observation.units[0].hp, 1000.0);
    session.submit(d.id, d.legal.first().cloned()).unwrap();
    let result = finish(session);
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    assert_eq!(result.outcome, Outcome::Defeat);
    assert_eq!(result.actions, 1);
    close(state(&result, UnitId(0)).energy, 7.0);
    close(result.elapsed_av, 100.0);
    close(result.penalty_av, 50.0);
    let turn_end = result
        .events
        .iter()
        .position(|e| e.kind == "normal_turn_end")
        .unwrap();
    let cycle_end = result
        .events
        .iter()
        .position(|e| e.kind == "cycle_end")
        .unwrap();
    assert!(turn_end < cycle_end);
}

#[test]
fn revival_exhausts_the_countdown_and_interrupts_the_original_attack() {
    let mut s = exhausted_during_action();
    s.allies[0].actions[0]
        .effects
        .push(damage(1000.0, Target::AllEnemies));
    let result = simulate(&s, 7, true).unwrap();
    assert_eq!(result.outcome, Outcome::Defeat);
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    close(state(&result, UnitId(1)).hp, 999.0);
    assert_eq!(result.actions, 1);
    close(result.remaining_av, 0.0);
    assert!(result.events.iter().any(|e| e.kind == "cycle_end"));
}

#[test]
fn independent_turn_end_kill_precedes_the_countdown_turn() {
    let mut s = exhausted_during_action();
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::TurnEnd,
        vec![damage(1000.0, Target::AllEnemies)],
    ));
    let result = simulate(&s, 7, true).unwrap();
    assert_eq!(result.outcome, Outcome::Victory);
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    close(state(&result, UnitId(1)).hp, 0.0);
    assert_eq!(result.actions, 1);
    close(result.remaining_av, 0.0);
    assert!(!result.events.iter().any(|e| e.kind == "cycle_end"));
}

#[test]
fn zero_budget_preserves_insert_priority_and_turn_owned_modifiers_until_followup() {
    for unit_before_cycle in [false, true] {
        let mut hero = unit(UnitId(0), 100.0);
        let mut follow = action("follow", vec![damage(600.0, Target::AllEnemies)]);
        follow.kind = ActionKind::FollowUp;
        hero.actions = vec![
            action(
                "hit",
                vec![
                    damage(1000.0, Target::AllEnemies),
                    Effect::Request {
                        kind: RequestKind::FollowUp,
                        action: Some("follow".into()),
                        target: Target::SelfUnit,
                    },
                ],
            ),
            follow,
        ];
        let mut enemy = unit(UnitId(1), 1.0);
        enemy.revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.0,
            av_penalty: 50.0,
        });
        let mut s = scenario(vec![hero], vec![vec![enemy]]);
        s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
        s.max_av = 150.0;
        s.mechanics.unit_before_cycle = unit_before_cycle;
        s.mechanics.modifier_definitions.insert(
            "buff".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 1,
                }),
                properties: vec![PropertyChange {
                    property: Property::DamageBonus,
                    value: Expression::Constant { value: 1.0 },
                }],
            },
        );
        let mut start = hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: "buff".into(),
                stacks: Expression::Constant { value: 1.0 },
                target: Target::SelfUnit,
            }],
        );
        start.subject = None;
        s.mechanics.triggers.push(start);
        let result = simulate(&s, 7, true).unwrap();
        close(result.remaining_av, 0.0);
        if unit_before_cycle {
            assert_eq!(result.outcome, Outcome::Victory);
            assert_eq!(result.actions, 2);
            close(state(&result, UnitId(1)).hp, 0.0);
            let hit = result
                .events
                .iter()
                .find(|e| e.kind == "damage" && e.action.as_deref() == Some("follow"))
                .unwrap();
            assert_eq!(hit.amount, Some(1200.0));
            assert!(!result.events.iter().any(|e| e.kind == "modifier_expired"
                || e.kind == "normal_turn_end"
                || e.kind == "cycle_end"));
        } else {
            assert_eq!(result.outcome, Outcome::Defeat);
            assert_eq!(result.termination, Termination::AvBudgetExhausted);
            assert_eq!(result.actions, 1);
            close(state(&result, UnitId(1)).hp, 1000.0);
            let turn_end = result
                .events
                .iter()
                .position(|e| e.kind == "normal_turn_end")
                .unwrap();
            let cycle_end = result
                .events
                .iter()
                .position(|e| e.kind == "cycle_end")
                .unwrap();
            assert!(turn_end < cycle_end);
        }
    }
}

#[test]
fn zero_time_turn_bookkeeping_finishes_before_new_action_limits_or_cancellation() {
    for cancel_after_action in [false, true] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.0)],
            vec![vec![unit(UnitId(1), 1.0)]],
        );
        s.max_av = 100.0;
        s.max_actions = if cancel_after_action { 1000 } else { 1 };
        s.mechanics.unit_before_cycle = true;
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::TurnEnd,
            vec![Effect::Energy {
                amount: 7.0,
                target: Target::SelfUnit,
            }],
        ));
        let input = s;
        let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
        let d = turn(&mut session);
        close(d.observation.cycle_remaining_av, 0.0);
        session.submit(d.id, d.legal.first().cloned()).unwrap();
        let mut polls = 0;
        match session
            .advance_cancellable(&mut || {
                polls += 1;
                cancel_after_action
            })
            .unwrap()
        {
            BattleStep::Finished(result) => {
                assert_eq!(result.outcome, Outcome::Defeat);
                assert_eq!(result.termination, Termination::AvBudgetExhausted);
                assert_eq!(result.actions, 1);
                close(state(result, UnitId(0)).energy, 7.0);
                let turn_end = result
                    .events
                    .iter()
                    .position(|e| e.kind == "normal_turn_end")
                    .unwrap();
                let cycle_end = result
                    .events
                    .iter()
                    .position(|e| e.kind == "cycle_end")
                    .unwrap();
                assert!(turn_end < cycle_end);
            }
            BattleStep::Decision(_) => panic!("only turn/cycle bookkeeping remains"),
        }
        assert_eq!(polls, 0);
    }
}

#[test]
fn declining_the_last_insert_finishes_the_expired_turn_before_new_cancellation() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions[0].energy_gain = 100.0;
    let mut ultimate = action("ultimate", vec![damage(1.0, Target::AllEnemies)]);
    ultimate.kind = ActionKind::Ultimate;
    ultimate.energy_cost = 100.0;
    hero.actions.push(ultimate);
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_av = 100.0;
    s.mechanics.unit_before_cycle = true;
    let input = s;
    let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
    let d = turn(&mut session);
    session.submit(d.id, d.legal.first().cloned()).unwrap();
    let insert = decision(&mut session);
    assert_eq!(insert.point, DecisionPoint::Insert);
    assert_eq!(insert.legal.len(), 1);
    close(insert.observation.cycle_remaining_av, 0.0);
    session.submit(insert.id, None).unwrap();
    let mut polls = 0;
    match session
        .advance_cancellable(&mut || {
            polls += 1;
            true
        })
        .unwrap()
    {
        BattleStep::Finished(result) => {
            assert_eq!(result.termination, Termination::AvBudgetExhausted);
            assert_eq!(result.actions, 1);
            close(state(result, UnitId(0)).energy, 100.0);
            assert!(result.events.iter().any(|e| e.kind == "normal_turn_end"));
            assert!(result.events.iter().any(|e| e.kind == "cycle_end"));
        }
        BattleStep::Decision(_) => panic!("declined insert leaves only turn/cycle bookkeeping"),
    }
    assert_eq!(polls, 0);
}

fn mixed_ultimate_scene(forced_first: bool) -> Scenario {
    let ready = |id: UnitId| {
        let mut u = unit(id, 100.);
        u.initial_energy = 100.;
        u.actions.push(Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("ult", vec![damage(15., Target::AllEnemies)])
        });
        u
    };
    let mut s = scenario(
        vec![ready(UnitId(0)), ready(UnitId(1))],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.mechanics.automatic_allies.insert(UnitId(1));
    s.mechanics.larger_priority_first = forced_first;
    s.mechanics.ultimate_priority = [(UnitId(0), 1), (UnitId(1), 2)].into();
    s
}

#[test]
fn automatic_ultimate_respects_insert_order_and_rechecks_after_a_pass() {
    for forced_first in [true, false] {
        let s = mixed_ultimate_scene(forced_first);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let first = decision(&mut session);
        assert_eq!(first.point, DecisionPoint::Insert);
        assert_eq!(first.legal.len(), 1);
        assert_eq!(first.legal[0].actor, 0);
        if !forced_first {
            close(first.observation.units[1].energy, 100.);
            close(first.observation.units[2].hp, 1000.);
            session.submit(first.id, None).unwrap();
        }
        let after = decision(&mut session);
        assert_eq!(after.id, first.id + u64::from(!forced_first));
        assert_eq!(after.point, DecisionPoint::Insert);
        assert_eq!(after.legal, first.legal);
        close(after.observation.units[0].energy, 100.);
        close(after.observation.units[1].energy, 0.);
        close(after.observation.units[2].hp, 985.);
    }
}

#[test]
fn automatic_skip_is_respected_at_the_head_and_after_passing() {
    for forced_first in [true, false] {
        let mut s = mixed_ultimate_scene(forced_first);
        s.allies[1].stats.speed = 50.;
        s.max_actions = 1;
        let mut hold = damage_mark(&mut s, "hold", 0.);
        if let Effect::AddModifier { target, .. } = &mut hold {
            *target = Target::AllAllies;
        }
        let mut start = hook(UnitId(0), BattleEvent::BattleStart, vec![hold]);
        start.subject = None;
        s.mechanics.triggers.push(start);
        for u in &s.allies {
            s.mechanics
                .auto_skip_with_modifier
                .insert(u.id, [("ult".into(), "hold".into())].into());
        }
        let automatic = simulate(&s, 42, true).unwrap();
        close(state(&automatic, UnitId(1)).energy, 100.);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = decision(&mut session);
        assert_eq!(d.point, DecisionPoint::Insert);
        assert_eq!(d.legal.len(), 1);
        assert_eq!(d.legal[0].actor, 0);
        close(d.observation.units[1].energy, 100.);
        session.submit(d.id, None).unwrap();
        let d = decision(&mut session);
        assert_eq!(d.point, DecisionPoint::NormalTurn);
        close(d.observation.units[1].energy, 100.);
        close(d.observation.units[2].hp, 1000.);

        // 若唯一可插入的自动项也跳过，直接进入正常选招。
        s.allies[0].initial_energy = 0.;
        let mut only = BattleSession::new(&s, 42).unwrap();
        let turn = decision(&mut only);
        assert_eq!(turn.point, DecisionPoint::NormalTurn);
        assert!(!turn.legal.is_empty());
        assert!(turn.legal.iter().all(|op| op.actor == 0));
        close(turn.observation.units[1].energy, 100.);
    }
}
