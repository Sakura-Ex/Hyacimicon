//! 从生产入口验证分波、插入队列、资源耗尽和手动指定主目标。
use crate::common::*;
use battle_core::{
    batch::{run_batch, BatchRequest},
    decision::DecisionPoint,
    engine::{simulate, simulate_cancellable, BattleSession, BattleStep},
    model::*,
};

#[test]
fn empty_waves_are_reported_before_session_or_batch_execution() {
    let s = scenario(vec![unit(UnitId(0), 100.)], vec![]);
    assert!(BattleSession::new(&s, 42).is_err());
    assert!(run_batch(
        &s,
        &BatchRequest {
            trials: 1,
            seed: 42
        },
        &mut || false
    )
    .is_err());
}

#[test]
fn a_finite_queue_requires_slots_and_exactly_one_wave() {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.mechanics.queue_capacity = Some(0);
    assert!(BattleSession::new(&s, 42).is_err());
    s.mechanics.queue_capacity = Some(usize::MAX);
    assert!(BattleSession::new(&s, 42).is_err());
    s.mechanics.queue_capacity = Some(2);
    let queue = simulate(&s, 42).unwrap().queue.unwrap();
    assert_eq!(queue.active_slots, [Some(UnitId(1)), None]);
    s.waves.push(vec![unit(UnitId(2), 1.)]);
    assert!(BattleSession::new(&s, 42).is_err());
}

#[test]
fn zero_speed_enemies_require_inactive_turns_and_keep_their_spawn_slot() {
    for later in [false, true] {
        let mut hero = unit(UnitId(0), 100.);
        hero.actions = vec![action("sweep", vec![damage(1500., Target::AllEnemies)])];
        let mut s = scenario(
            vec![hero],
            vec![vec![unit(UnitId(1), 5.), unit(UnitId(2), 0.)]],
        );
        s.mechanics.queue_capacity = Some(if later { 1 } else { 2 });
        s.mechanics.enemy_spawn_delay_ratios = vec![0.5];
        assert!(BattleSession::new(&s, 42).is_err());
        s.mechanics.base_speed.insert(UnitId(2), 0.);
        assert!(BattleSession::new(&s, 42).is_err());
        s.mechanics.inactive_turns.insert(UnitId(2));
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.outcome, Outcome::Victory);
        close(r.elapsed_av, if later { 200. } else { 100. });
        close(state(&r, UnitId(2)).speed, 0.);
        s.waves[0][1].stats.speed = 1.;
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn a_zero_speed_summon_can_still_answer_an_insert_after_entry() {
    let hero = unit(UnitId(0), 100.);
    let mut owner = unit(UnitId(1), 200.);
    owner.actions = vec![action(
        "call",
        vec![Effect::SummonEnemyAt {
            reserve: 0,
            position: EnemyPlacement::NearestEnd,
            inherit_hp: false,
            delay_ratio: 0.,
        }],
    )];
    let mut reserve = unit(UnitId(2), 0.);
    reserve.actions = vec![Action::insert_effects(
        "assist",
        vec![damage(125., Target::AllEnemies)],
    )];
    let mut s = scenario(vec![hero], vec![vec![owner, reserve]]);
    s.max_av = 60.;
    s.mechanics.queue_capacity = Some(2);
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.mechanics.base_speed.insert(UnitId(2), 0.);
    s.mechanics.inactive_turns.insert(UnitId(2));
    s.mechanics.enemy_spawn_delay_ratios = vec![0.];
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(2),
            BattleEvent::EnemyEntered,
            vec![Effect::Request {
                kind: RequestKind::InsertEffects,
                action: Some("assist".into()),
                target: Target::SelfUnit,
            }],
        )
    });
    let r = simulate(&s, 3).unwrap();
    close(state(&r, UnitId(0)).hp, 875.);
    close(state(&r, UnitId(2)).speed, 0.);
    // 插入效果完成伤害，不消耗自然行动次数。
    assert_eq!(r.actions, 1);
}
#[test]
fn later_enemies_honor_inactive_turns_in_waves_and_queue() {
    for queue in [false, true] {
        let mut hero = unit(UnitId(0), 100.);
        hero.actions = vec![action("sweep", vec![damage(1500., Target::AllEnemies)])];
        let first = unit(UnitId(1), 1.);
        let mut reserve = unit(UnitId(2), 200.);
        reserve.actions = vec![action("counter", vec![damage(1500., Target::AllEnemies)])];
        let mut s = scenario(
            vec![hero],
            if queue {
                vec![vec![first, reserve]]
            } else {
                vec![vec![first], vec![reserve]]
            },
        );
        s.mechanics.queue_capacity = queue.then_some(1);
        assert_eq!(simulate(&s, 42).unwrap().outcome, Outcome::Defeat);
        s.mechanics.inactive_turns.insert(UnitId(2));
        let result = simulate(&s, 42).unwrap();
        assert_eq!((result.outcome, result.actions), (Outcome::Victory, 2));
        close(result.elapsed_av, 200.);
    }
}

#[test]
fn a_queued_callback_settles_elimination_phase_or_refill_before_the_first_decision() {
    for next in ["victory", "phase", "reserve"] {
        let mut hero = unit(UnitId(0), 100.);
        hero.initial_energy = 100.;
        hero.actions.push(finisher());
        hero.actions
            .push(Action::insert_effects("aid", idle().effects));
        let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
        if next == "phase" {
            s.mechanics.enemy_phases.insert(
                UnitId(1),
                vec![EnemyPhase {
                    max_hp: 500.,
                    ..Default::default()
                }],
            );
        } else if next == "reserve" {
            s.waves[0].push(unit(UnitId(2), 1.));
            s.mechanics.queue_capacity = Some(1);
        }
        s.mechanics.persistent_listeners.push(PersistentListener {
            owner: UnitId(0),
            condition: Condition::HasLivingEnemy,
            response: PersistentResponse::InsertEffects {
                action: "aid".into(),
            },
        });
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            action: Some("aid".into()),
            ..trigger(
                BattleEvent::InsertEffectsQueued,
                vec![Effect::SetHpFraction {
                    fraction: 0.,
                    target: Target::AllEnemies,
                }],
            )
        });
        let mut session = BattleSession::new(&s, 42).unwrap();
        if next == "victory" {
            assert!(matches!(
                session.advance().unwrap(),
                BattleStep::Finished(_)
            ));
            let r = session.into_result().unwrap();
            assert_eq!((r.outcome, r.actions), (Outcome::Victory, 0));
            close(state(&r, UnitId(0)).energy, 100.);
        } else {
            let BattleStep::Decision(d) = session.advance().unwrap() else {
                panic!("missing insert")
            };
            assert_eq!(d.point, DecisionPoint::Insert);
            assert!(d.observation.units.iter().any(|u| if next == "phase" {
                u.id == UnitId(1) && u.hp == 500.
            } else {
                u.id == UnitId(2) && u.hp == 1000.
            }));
        }
    }
}

#[test]
fn inserted_effect_requeue_cannot_evade_the_runtime_budget() {
    let request = Effect::Request {
        kind: RequestKind::InsertEffects,
        action: Some("rescue".into()),
        target: Target::SelfUnit,
    };
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![
        action("start", vec![request.clone()]),
        Action {
            kind: ActionKind::InsertEffects,
            ..action("rescue", vec![request])
        },
    ];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 2;
    // 即使保护失效，也让这条回归能自行结束。
    let mut remaining = 20_000;
    let error = simulate_cancellable(&s, 42, &mut || {
        remaining -= 1;
        remaining == 0
    })
    .unwrap_err();
    assert!(error.contains("scheduling budget"), "{error}");
    assert!(remaining > 0);
    s.allies[0].actions[1].effects = vec![Effect::Energy {
        amount: 3.,
        target: Target::SelfUnit,
    }];
    for (limit, energy) in [(1, 3.), (2, 6.)] {
        s.max_actions = limit;
        let result = simulate(&s, 42).unwrap();
        assert_eq!(result.actions, limit);
        close(state(&result, UnitId(0)).energy, energy);
    }
}

#[test]
fn unaffordable_turns_end_in_both_manual_and_automatic_sessions() {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action("skill", vec![damage(100., Target::AbilityTarget)])
    }];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.ally_skill_points.initial = 1;
    s.max_av = 320.;
    s.mechanics.inactive_turns.insert(UnitId(1));
    let mut battle = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = battle.advance().unwrap() {
        let choice = if d.point == DecisionPoint::Insert {
            None
        } else {
            Some(d.legal.first().expect("playable turn").clone())
        };
        let id = d.id;
        battle.submit(id, choice).unwrap();
    }
    for result in [battle.into_result().unwrap(), simulate(&s, 42).unwrap()] {
        assert_eq!(
            (result.actions, result.termination),
            (1, Termination::AvBudgetExhausted)
        );
        close(state(&result, UnitId(1)).hp, 900.);
    }
    let batch = run_batch(
        &s,
        &BatchRequest {
            trials: 2,
            seed: 42,
        },
        &mut || false,
    )
    .unwrap();
    assert_eq!(batch.completed, 2);
}

#[test]
fn a_later_enemy_phase_can_introduce_a_resource_ultimate() {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("strike", vec![damage(1500., Target::AbilityTarget)])];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.mechanics
        .resources
        .insert(UnitId(1), ResourceDefinition::paid(2., 2., 2.));
    let ult = Action {
        kind: ActionKind::Ultimate,
        ..action("finisher", vec![damage(1500., Target::AbilityTarget)])
    };
    let mut phase = EnemyPhase {
        max_hp: 1000.,
        toughness: None,
        actions: Some(vec![idle(), ult]),
        clear_modifiers: false,
    };
    s.mechanics
        .enemy_phases
        .insert(UnitId(1), vec![phase.clone()]);
    let result = simulate(&s, 42).unwrap();
    assert_eq!((result.actions, result.outcome), (2, Outcome::Defeat));
    assert_eq!(state(&result, UnitId(1)).phase, 2);
    phase.actions.as_mut().unwrap()[1].energy_cost = 1.;
    s.mechanics.enemy_phases.insert(UnitId(1), vec![phase]);
    assert!(simulate(&s, 42).unwrap_err().contains("zero energy_cost"));
    s.mechanics.enemy_phases.clear();
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("requires an ultimate"));
}

#[test]
fn true_damage_actions_allow_a_manual_primary_enemy() {
    for (effect, hp) in [
        (
            Effect::FixedDamage {
                target: Target::AbilityTarget,
            },
            0.,
        ),
        (
            Effect::MaxHpTrueDamage {
                target: Target::AbilityTarget,
                ratio: 0.25,
            },
            750.,
        ),
    ] {
        let mut hero = unit(UnitId(0), 100.);
        hero.actions = vec![action("hit", vec![effect])];
        let mut s = scenario(
            vec![hero],
            vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)]],
        );
        s.max_actions = 1;
        let mut battle = BattleSession::new(&s, 42).unwrap();
        while let BattleStep::Decision(d) = battle.advance().unwrap() {
            let id = d.id;
            if d.point == DecisionPoint::Insert {
                battle.submit(id, None).unwrap();
                continue;
            }
            let op = d.legal[0].clone();
            assert_eq!(
                battle.legal_primary_targets(id, &op).unwrap(),
                [UnitId(1), UnitId(2)]
            );
            battle.submit_targeted(id, op, UnitId(2)).unwrap();
        }
        let result = battle.into_result().unwrap();
        close(state(&result, UnitId(1)).hp, 1000.);
        close(state(&result, UnitId(2)).hp, hp);
    }
}

fn trigger(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: UnitId(0).into(),
        subject: None,
        event,
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects,
    }
}

fn skill_only() -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action("strike", vec![damage(1_000., Target::AbilityTarget)])
    }];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 150.;
    s
}

#[test]
fn repeated_skips_at_the_same_av_have_a_budget() {
    let mut s = skill_only();
    s.mechanics.triggers.push(trigger(
        BattleEvent::TurnEnd,
        vec![
            Effect::AdvanceNext {
                fraction: 1.,
                target: Target::SelfUnit,
            },
            Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            },
        ],
    ));
    let mut remaining = 40_000;
    let err = simulate_cancellable(&s, 42, &mut || {
        remaining -= 1;
        remaining == 0
    })
    .unwrap_err();
    assert!(err.contains("budget"), "{err}");
    assert!(remaining > 0);
    s.mechanics.triggers[0].uses = 5;
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(0)).energy, 5.);
    assert_eq!(
        (result.actions, result.termination),
        (0, Termination::AvBudgetExhausted)
    );
}

fn finisher() -> Action {
    Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("ult", vec![damage(1000., Target::AbilityTarget)])
    }
}

#[test]
fn a_held_ultimate_cannot_force_an_unaffordable_turn() {
    let mut s = skill_only();
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions.push(finisher());
    let mut hold = damage_mark(&mut s, "hold", 0.);
    if let Effect::AddModifier { target, .. } = &mut hold {
        *target = Target::SelfUnit;
    }
    s.mechanics
        .triggers
        .push(trigger(BattleEvent::BattleStart, vec![hold]));
    s.mechanics
        .auto_skip_with_modifier
        .insert(UnitId(0), [("ult".into(), "hold".into())].into());
    let result = simulate(&s, 42).unwrap();
    assert_eq!(
        (result.actions, result.termination),
        (0, Termination::AvBudgetExhausted)
    );
    close(state(&result, UnitId(0)).energy, 100.);
    let mut manual = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = manual.advance().unwrap() {
        assert_eq!(d.point, DecisionPoint::Insert);
        let id = d.id;
        manual.submit(id, None).unwrap();
    }
    assert_eq!(manual.into_result().unwrap().actions, 0);
}

#[test]
fn an_automatic_actor_can_insert_a_finisher_when_it_skips_the_only_turn_action() {
    let mut s = skill_only();
    s.ally_skill_points.initial = 1;
    s.allies[0].actions.push(finisher());
    s.mechanics.automatic_allies.insert(UnitId(0));
    let mut hold = damage_mark(&mut s, "hold", 0.);
    if let Effect::AddModifier { target, .. } = &mut hold {
        *target = Target::SelfUnit;
    }
    s.mechanics
        .auto_skip_with_modifier
        .insert(UnitId(0), [("strike".into(), "hold".into())].into());
    s.mechanics.triggers.push(trigger(
        BattleEvent::TurnStart,
        vec![
            hold,
            Effect::Energy {
                target: Target::SelfUnit,
                amount: 100.,
            },
        ],
    ));
    let automatic = simulate(&s, 42).unwrap();
    let mut session = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        assert_eq!(d.point, DecisionPoint::Insert);
        assert!(d.legal.is_empty());
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    for result in [automatic, session.into_result().unwrap()] {
        assert_eq!(result.termination, Termination::EnemiesDefeated);
        assert_eq!((result.actions, result.ally_skill_points), (1, 1));
        close(state(&result, UnitId(0)).energy, 0.);
    }
}

fn reinforcements() -> Scenario {
    let mut s = skill_only();
    s.ally_skill_points.initial = 1;
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions.push(finisher());
    s.waves[0].extend([unit(UnitId(2), 1.), unit(UnitId(3), 1.)]);
    s.mechanics.queue_capacity = Some(1);
    s
}

#[test]
fn reinforcement_casualties_settle_before_the_next_action() {
    let mut s = reinforcements();
    let mut arrival = trigger(
        BattleEvent::EnemyReinforced,
        vec![damage(1000., Target::AllEnemies)],
    );
    arrival.uses = 1;
    s.mechanics.triggers.push(arrival);
    let result = simulate(&s, 42).unwrap();
    assert_eq!((result.outcome, result.actions), (Outcome::Victory, 2));
    close(result.elapsed_av, 100.);
    let batch = run_batch(
        &s,
        &BatchRequest {
            trials: 2,
            seed: 42,
        },
        &mut || false,
    )
    .unwrap();
    assert_eq!(batch.wins, 2);
    // 末个候补也被补位监听击倒时，结算应早于下一次选招。
    s.mechanics.triggers[0].uses = 0;
    let result = simulate(&s, 42).unwrap();
    assert_eq!((result.outcome, result.actions), (Outcome::Victory, 1));
    close(result.elapsed_av, 0.);
}

#[test]
fn a_lethal_reinforcement_cancels_the_interrupted_turn() {
    let mut s = reinforcements();
    s.allies[0].initial_energy = 0.;
    s.mechanics.triggers.push(trigger(
        BattleEvent::TurnStart,
        vec![Effect::Energy {
            amount: 100.,
            target: Target::SelfUnit,
        }],
    ));
    s.mechanics.triggers.push(trigger(
        BattleEvent::EnemyReinforced,
        vec![damage(1000., Target::SelfUnit)],
    ));
    let mut manual = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = manual.advance().unwrap() {
        let id = d.id;
        let choice = d
            .legal
            .iter()
            .find(|op| op.actor == 0 && op.action == 1)
            .cloned();
        manual.submit(id, choice).unwrap();
    }
    let result = manual.into_result().unwrap();
    assert_eq!((result.outcome, result.actions), (Outcome::Defeat, 1));
    assert_eq!(result.ally_skill_points, 1);
}

#[test]
fn an_inactive_enemy_can_use_an_ultimate_only_phase() {
    let mut s = skill_only();
    s.ally_skill_points.initial = 1;
    let mut ult = finisher();
    ult.energy_cost = 0.;
    s.mechanics
        .resources
        .insert(UnitId(1), ResourceDefinition::paid(1., 1., 1.));
    s.mechanics.enemy_phases.insert(
        UnitId(1),
        vec![EnemyPhase {
            max_hp: 1000.,
            actions: Some(vec![ult]),
            ..Default::default()
        }],
    );
    assert!(BattleSession::new(&s, 42).is_err());
    s.mechanics.inactive_turns.insert(UnitId(1));
    let result = simulate(&s, 42).unwrap();
    assert_eq!((result.outcome, result.actions), (Outcome::Defeat, 2));
    close(result.elapsed_av, 100.);
}

#[test]
fn a_skipped_extra_turn_still_closes_its_event_pair() {
    let mut s = skill_only();
    s.mechanics.triggers.push(trigger(
        BattleEvent::BattleStart,
        vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        }],
    ));
    for (event, amount) in [
        (BattleEvent::ExtraTurnStart, 1.),
        (BattleEvent::ExtraTurnEnd, 10.),
    ] {
        s.mechanics.triggers.push(trigger(
            event,
            vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
        ));
    }
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(0)).energy, 11.);
    assert_eq!(result.actions, 0);
}

#[test]
fn turn_opening_casualties_refill_before_selecting_or_spending_resources() {
    for (event, action) in [
        (BattleEvent::TurnStart, None),
        (BattleEvent::ExtraTurnStart, None),
        (BattleEvent::ExtraTurnStart, Some("strike")),
    ] {
        let mut s = skill_only();
        s.waves[0].push(unit(UnitId(2), 1.));
        s.mechanics.queue_capacity = Some(1);
        s.ally_skill_points.initial = 1;
        if event == BattleEvent::ExtraTurnStart {
            s.max_av = 40.;
            s.mechanics.triggers.push(trigger(
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::ExtraTurn,
                    action: action.map(String::from),
                    target: Target::SelfUnit,
                }],
            ));
        }
        s.mechanics
            .triggers
            .push(trigger(event, vec![damage(1000., Target::AllEnemies)]));
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            (r.actions, r.outcome),
            (1, Outcome::Victory),
            "{event:?} {action:?}"
        );
        close(state(&r, UnitId(2)).hp, 0.);
    }
}

#[test]
fn a_missing_enemy_list_cannot_grant_a_free_victory() {
    let mut s = skill_only();
    s.waves[0].clear();
    assert!(BattleSession::new(&s, 42).is_err());
    s.waves.insert(0, vec![unit(UnitId(1), 1.)]);
    assert!(BattleSession::new(&s, 42).is_err());
}

#[test]
fn an_ultimate_can_restore_a_turn_with_no_affordable_skill() {
    let mut s = skill_only();
    let mut restore = finisher();
    restore.effects = vec![];
    restore.sp_gain = 1;
    s.allies[0].actions.push(restore);
    s.mechanics.triggers.push(trigger(
        BattleEvent::TurnStart,
        vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 100.,
        }],
    ));
    let mut manual = BattleSession::new(&s, 42).unwrap();
    let mut points = Vec::new();
    while let BattleStep::Decision(d) = manual.advance().unwrap() {
        let id = d.id;
        let choice = d.legal.first().cloned();
        if choice.is_some() {
            points.push(d.point);
        }
        manual.submit(id, choice).unwrap();
    }
    assert_eq!(points, [DecisionPoint::Insert, DecisionPoint::NormalTurn]);
    for r in [simulate(&s, 42).unwrap(), manual.into_result().unwrap()] {
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 2));
        close(r.elapsed_av, 100.);
    }
}

#[test]
fn visible_axes_preserve_order_without_granting_turns() {
    let (hero, paused, part, slow) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    let mut s = scenario(
        vec![unit(hero, 100.), unit(paused, 50.)],
        vec![vec![unit(part, 0.), unit(slow, 5.)]],
    );
    s.max_actions = 2;
    s.mechanics.inactive_turns.extend([paused, part]);
    s.mechanics.axis_visibility = vec![
        AxisDisplay {
            id: hero.into(),
            visibility: AxisVisibility::Hidden,
        },
        AxisDisplay {
            id: paused.into(),
            visibility: AxisVisibility::Persistent,
        },
    ];
    for id in [paused, part] {
        s.mechanics.register_trigger(Trigger::new(
            id,
            BattleEvent::BattleStart,
            vec![Effect::Advance {
                fraction: 0.5,
                target: Target::SelfUnit,
            }],
        ));
    }
    s.mechanics.register_trigger(Trigger::new(
        part,
        BattleEvent::BattleStart,
        vec![Effect::ActImmediately],
    ));
    s.allies[0].actions = vec![action(
        "pick",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::NextAction,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(10., Target::ContextTarget)],
        }],
    )];
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let mut turns = 0;
    while let BattleStep::Decision(d) = battle.advance().unwrap() {
        let op = if d.point == DecisionPoint::NormalTurn {
            turns += 1;
            let bar = &d.observation.axis;
            assert_eq!(
                bar.iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
                [paused, part, slow].map(EventId::Unit)
            );
            assert_eq!(
                d.observation
                    .scheduled_axes()
                    .map(|a| &a.id)
                    .collect::<Vec<_>>(),
                [&EventId::Unit(slow)]
            );
            close(bar[0].display_av, 100.);
            assert_eq!(bar[0].waiting_av, None);
            close(bar[1].display_av, 999.);
            close(bar[1].remaining_distance, 10000.);
            assert_eq!(bar[1].waiting_av, None);
            close(bar[2].waiting_av.unwrap(), 2000. - d.observation.now);
            let op = d.legal[0].clone();
            assert_eq!(op.actor, 0);
            Some(op)
        } else {
            None
        };
        let id = d.id;
        battle.submit(id, op).unwrap();
    }
    assert_eq!(turns, 2);
    let r = battle.into_result().unwrap();
    close(state(&r, part).hp, 1000.);
    close(state(&r, slow).hp, 980.);
    s.mechanics.axis_visibility.push(AxisDisplay {
        id: hero.into(),
        visibility: AxisVisibility::Automatic,
    });
    assert!(BattleSession::new(&s, 42).is_err());
}
