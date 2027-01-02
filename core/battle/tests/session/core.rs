//! 默认构建的简短主流程检查，保持正式入口独立于诊断功能。
use crate::common;
use battle_core::{
    batch::{run_batch, run_batch_parallel, BatchRequest},
    engine::{simulate, simulate_cancellable, BattleSession, BattleStep, PreparedBattle},
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
};
use common::*;

/// 提供局面层已经选好阵容与技能的最小战斗配置。
fn prepared() -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("strike", vec![damage(1000.0, Target::AllEnemies)])];
    scenario(vec![hero], vec![vec![unit(UnitId(1), 10.0)]])
}

#[test]
fn spending_the_last_substitute_notifies_once_after_payment_and_preserves_reapplication() {
    for stacks in [1, 2] {
        let mut s = prepared();
        let owner = UnitId(0);
        s.allies[0].initial_energy = 100.;
        s.allies[0].actions[0].energy_cost = 10.;
        s.allies[0].actions[0].sp_cost = 1;
        let token = timed_status(
            &mut s,
            "token",
            StatusKind::Buff,
            3,
            &[],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let key = "cw/status/token";
        let definition = s.mechanics.modifier_definitions.get_mut(key).unwrap();
        definition.stack_mode = StackMode::ReplaceGroup(7);
        definition.max_stacks = 2;
        s.mechanics
            .skill_point_substitutes
            .insert(owner, key.into());
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: key.into(),
                target: Target::SelfUnit,
                stacks: Expression::Constant {
                    value: f64::from(stacks),
                },
            }],
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(owner.into()),
            ..Trigger::new(
                owner,
                BattleEvent::ModifierRemoved,
                vec![Effect::Conditional {
                    condition: Condition::RemovedModifierGroup { group: 7 },
                    then_effects: vec![
                        Effect::Energy {
                            amount: 1.,
                            target: Target::SelfUnit,
                        },
                        token,
                    ],
                    else_effects: vec![],
                }],
            )
        });
        let result = simulate(&s, 7).unwrap();
        assert_eq!(result.outcome, Outcome::Victory);
        let actor = state(&result, owner);
        close(actor.energy, if stacks == 1 { 91. } else { 90. });
        assert_eq!(actor.modifiers.len(), 1);
        assert_eq!(actor.modifiers[0].stacks, 1);
    }
}

#[test]
fn substitute_spends_one_installation_before_the_removal_handler_reads_the_next() {
    let mut s = prepared();
    let owner = UnitId(0);
    let target = Target::SelfUnit;
    s.ally_skill_points.initial = 1;
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions[0].energy_cost = 10.;
    s.allies[0].actions[0].sp_cost = 2;
    let token = timed_status(&mut s, "token", StatusKind::Buff, 3, &[], None, target).unwrap();
    let key = "cw/status/token";
    let rule = s.mechanics.modifier_definitions.get_mut(key).unwrap();
    rule.stack_mode = StackMode::Independent;
    rule.max_stacks = 2;
    s.mechanics
        .skill_point_substitutes
        .insert(owner, key.into());
    let slot = ModifierVariable {
        source: target,
        holder: target,
        id: key.into(),
        key: "refund".into(),
    };
    let second = Effect::ApplyModifier {
        id: key.into(),
        target,
        stacks: Expression::Constant { value: 2. },
        options: Box::new(ModifierOptions {
            variables: vec![(slot.key.clone(), Expression::Constant { value: 7. })],
            ..Default::default()
        }),
    };
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::BattleStart,
        vec![token.clone(), second],
    ));
    // 第一件只抵一层，另一点走实付。移除回调只能读到第二件的变量。
    s.mechanics.register_trigger(Trigger::new(
        owner,
        ModifierKey::new(key).on_remove(),
        vec![
            Effect::DynamicEnergy {
                target,
                amount: slot.read(),
            },
            token,
        ],
    ));
    let result = simulate(&s, 7).unwrap();
    assert_eq!(result.outcome, Outcome::Victory);
    let actor = state(&result, owner);
    close(actor.energy, 97.);
    assert_eq!(
        actor.modifiers.iter().map(|m| m.stacks).collect::<Vec<_>>(),
        [2, 1]
    );
}

#[test]
fn prepared_input_executes_through_the_production_api() {
    let input = prepared();
    let result = simulate(&input, 7).unwrap();
    assert_eq!((result.outcome, result.actions), (Outcome::Victory, 1));
    close(result.elapsed_av, 100.0);
    close(input.allies[0].initial_hp, 1000.0);
}

#[test]
fn prepared_sessions_restart_spawn_draws_and_finite_opening_hooks() {
    let mut input = prepared();
    input.mechanics.enemy_spawn_delay_ratios = vec![0., 0.5];
    let mut once = Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 7.,
        }],
    );
    once.uses = 1;
    input.mechanics.register_trigger(once);
    for war in [false, true] {
        if war {
            input
                .mechanics
                .currency_wars
                .push(CurrencyWarsPanel::default());
        }
        let scene = PreparedBattle::new(&input).unwrap();
        let mut distances = Vec::new();
        for seed in 0..32 {
            let mut reused = scene.start(seed).unwrap();
            let mut fresh = BattleSession::new(&input, seed).unwrap();
            let BattleStep::Decision(a) = reused.advance().unwrap() else {
                panic!("missing opening")
            };
            let BattleStep::Decision(b) = fresh.advance().unwrap() else {
                panic!("missing reference opening")
            };
            close(a.observation.units[0].energy, 7.);
            let distance = a.observation.units[1].remaining_distance;
            close(distance, b.observation.units[1].remaining_distance);
            distances.push(distance);
            let result = scene.simulate(seed).unwrap();
            assert_eq!((result.outcome, result.actions), (Outcome::Victory, 1));
        }
        assert!(distances.contains(&10_000.) && distances.contains(&15_000.));
    }
}

#[test]
fn cancellation_before_the_first_trial_skips_even_scenario_binding() {
    let mut input = prepared();
    input.waves.clear();
    let request = BatchRequest {
        trials: 2,
        seed: 42,
    };
    let batch = run_batch(&input, &request, &mut || true).unwrap();
    assert_eq!(
        (batch.started, batch.unstarted, batch.cancellation_requested),
        (0, 2, true)
    );
    assert_eq!(
        run_batch(&input, &request, &mut || false).unwrap_err(),
        "trial 0, seed 929680476152720637: scenario requires at least one wave"
    );
}

#[test]
fn parallel_batches_preserve_statistics_and_check_arguments_before_polling() {
    let input = prepared();
    let request = BatchRequest {
        trials: 7,
        seed: 42,
    };
    let no_poll = || panic!("invalid request polled cancellation");
    assert_eq!(
        run_batch_parallel(&input, &request, 0, &no_poll).unwrap_err(),
        "workers must be positive"
    );
    for trials in [0, 1_000_001] {
        let invalid = BatchRequest { trials, seed: 42 };
        assert_eq!(
            run_batch_parallel(&input, &invalid, 3, &no_poll).unwrap_err(),
            "trials must be 1..1000000"
        );
    }
    for workers in [1, 2, 4, usize::MAX] {
        let batch = run_batch_parallel(&input, &request, workers, &|| false).unwrap();
        assert_eq!((batch.started, batch.completed, batch.wins), (7, 7, 7));
        assert_eq!(batch.probability_denominator, 7);
        assert_eq!(batch.win_rate, Some(1.));
        assert_eq!(
            (batch.incomplete, batch.unstarted, batch.cancelled),
            (0, 0, 0)
        );
        assert!(!batch.cancellation_requested);
    }
}

#[test]
fn parallel_errors_report_the_lowest_failed_index_and_its_seed() {
    let mut input = prepared();
    let request = BatchRequest {
        trials: 16,
        seed: 42,
    };
    input.allies[0].actions[0].effects = vec![Effect::DynamicEnergy {
        amount: Expression::Variable {
            key: "missing".into(),
        },
        target: Target::SelfUnit,
    }];
    let error = run_batch_parallel(&input, &request, 4, &|| false).unwrap_err();
    assert_eq!(
        error,
        format!(
            "trial 0, seed 929680476152720637: unresolved dynamic key {}",
            battle_core::variables::ValueKey::from("missing")
        )
    );
    input.waves.clear();
    assert_eq!(
        run_batch_parallel(&input, &request, 3, &|| false).unwrap_err(),
        "trial 0, seed 929680476152720637: scenario requires at least one wave"
    );
    let batch = run_batch_parallel(&input, &request, 3, &|| true).unwrap();
    assert_eq!(
        (batch.started, batch.unstarted, batch.cancelled),
        (0, 16, 0)
    );
    assert!(batch.cancellation_requested);
    assert!(batch.win_rate.is_none() && batch.win_rate_ci95.is_none());
}

#[test]
fn sessions_keep_the_same_public_api_with_or_without_diagnostics() {
    let input = prepared();
    let mut session = BattleSession::new(&input, 7).unwrap();
    loop {
        let (id, choice) = match session.advance().unwrap() {
            BattleStep::Decision(d) => (d.id, d.legal.first().cloned()),
            BattleStep::Finished(r) => {
                assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
                break;
            }
        };
        session.submit(id, choice).unwrap();
        assert!(session.submit(id, None).is_err());
    }
}

#[test]
fn cancellation_and_batch_frequencies_keep_their_runtime_meaning() {
    let input = prepared();
    let cancelled = simulate_cancellable(&input, 7, &mut || true).unwrap();
    assert_eq!(
        (cancelled.outcome, cancelled.termination),
        (Outcome::Incomplete, Termination::Cancelled)
    );
    let batch = run_batch(&input, &BatchRequest { trials: 3, seed: 7 }, &mut || false).unwrap();
    assert_eq!(
        (batch.completed, batch.wins, batch.win_rate),
        (3, 3, Some(1.0))
    );
}

#[test]
fn timed_trigger_requires_positive_duration_and_unlimited_trigger_still_runs() {
    let mut input = scenario(
        vec![unit(UnitId(0), 1.0)],
        vec![vec![unit(UnitId(1), 200.0)]],
    );
    input.max_av = 125.0;
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::TurnEnd,
        subject: Some(UnitId(1).into()),
        action: None,
        uses: 0,
        effects: vec![Effect::Energy {
            amount: 7.0,
            target: Target::SelfUnit,
        }],
        expires_on: Some(BattleEvent::NormalTurnStartEnd),
        duration: 0,
    });
    assert_eq!(
        BattleSession::new(&input, 7).err().as_deref(),
        Some("mechanics.triggers[0].duration must be positive when expires_on is set (owner Unit(UnitId(1)))"),
    );

    let mut grouped = input.clone();
    let invalid = grouped.mechanics.triggers.pop().unwrap();
    grouped.mechanics.register_trigger_at(-70, invalid);
    let problem = BattleSession::new(&grouped, 7).err().unwrap();
    assert!(
        problem.contains("priority_triggers[-70][0].duration"),
        "{problem}"
    );
    input.mechanics.triggers[0].duration = 2;
    let timed = simulate(&input, 7).unwrap();
    close(state(&timed, UnitId(1)).energy, 7.0);

    input.mechanics.triggers[0].expires_on = None;
    input.mechanics.triggers[0].duration = 0;
    let unlimited = simulate(&input, 7).unwrap();
    close(state(&unlimited, UnitId(1)).energy, 14.0);
}

#[test]
fn invalid_insert_declarations_fail_before_the_first_turn() {
    let mut s = prepared();
    let mut effect = Action::insert_effects("save", idle().effects);
    effect.sp_gain = 1;
    s.allies[0].actions.push(effect);
    let problem = |s: &Scenario| {
        BattleSession::new(s, 7)
            .err()
            .expect("应在建场时拒绝无效的插入声明")
    };
    assert!(problem(&s).contains("invalid or duplicate inserted effect UnitId(0)/\"save\""));
    s.allies[0].actions[1].sp_gain = 0;
    assert!(BattleSession::new(&s, 7).is_ok());
    s.mechanics.set_insert_action_priority(
        UnitId(0),
        RequestKind::InsertEffects,
        "save",
        InsertActionPriority::Chain,
    );
    assert!(problem(&s).contains("insert_action_priorities[UnitId(0)][0]"));
    s.mechanics.insert_action_priorities.clear();
    s.mechanics
        .set_insert_ability_priority(UnitId(0), "missing", InsertAbilityPriority::HealSelf);
    assert!(problem(&s).contains("insert_abilities[UnitId(0)][\"missing\"]"));
}

#[test]
fn ordinary_timed_modifier_requires_positive_ticks() {
    let mut input = scenario(
        vec![unit(UnitId(0), 1.0)],
        vec![vec![unit(UnitId(1), 200.0)]],
    );
    input.max_actions = 1;
    input.mechanics.modifier_definitions.insert(
        "opening_buff".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 0,
            }),
            properties: vec![],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![Effect::AddModifier {
            id: "opening_buff".into(),
            target: Target::SelfUnit,
            stacks: Expression::Constant { value: 1.0 },
        }],
        expires_on: None,
        duration: 0,
    });
    assert_eq!(
        BattleSession::new(&input, 7).err().as_deref(),
        Some("mechanics.modifier_definitions[\"opening_buff\"].lifetime.ticks must be positive"),
    );

    input
        .mechanics
        .modifier_definitions
        .get_mut("opening_buff")
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .ticks = 2;
    let result = simulate(&input, 7).unwrap();
    let modifiers = &state(&result, UnitId(1)).modifiers;
    assert_eq!(modifiers.len(), 1);
    assert_eq!(modifiers[0].id, "opening_buff");
    assert_eq!(modifiers[0].remaining_ticks, Some(1));
}
