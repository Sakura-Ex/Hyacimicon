use crate::common;

use battle_core::{
    diagnostics::{simulate, simulate_cancellable},
    model::*,
};
use common::*;

fn run(input: Scenario) -> BattleResult {
    simulate(&input, 42, true).expect("finite artificial battle")
}

fn actions(result: &BattleResult) -> Vec<(EventId, &str, f64)> {
    result
        .events
        .iter()
        .filter(|event| event.kind == "action")
        .map(|event| {
            (
                event.actor.clone(),
                event.action.as_deref().expect("action id"),
                event.av,
            )
        })
        .collect()
}

fn shield(amount: f64, cap: f64, duration: u16) -> Effect {
    Effect::Shield {
        scale: Scale::Attack,
        ratio: 0.0,
        flat: amount,
        max_total: cap,
        duration_turns: duration,
        target: Target::SelfUnit,
    }
}

#[test]
fn speed_queue_and_equal_time_ties_follow_input_order() {
    let mut input = scenario(
        vec![unit(UnitId(0), 200.0), unit(UnitId(1), 100.0)],
        vec![vec![unit(UnitId(2), 50.0)]],
    );
    input.max_av = 201.0;
    let result = run(input);
    assert_eq!(
        actions(&result),
        vec![
            (EventId::Unit(UnitId(0)), "wait", 50.0),
            (EventId::Unit(UnitId(0)), "wait", 100.0),
            (EventId::Unit(UnitId(1)), "wait", 100.0),
            (EventId::Unit(UnitId(0)), "wait", 150.0),
            (EventId::Unit(UnitId(0)), "wait", 200.0),
            (EventId::Unit(UnitId(1)), "wait", 200.0),
            (EventId::Unit(UnitId(2)), "wait", 200.0),
        ]
    );
    assert_eq!(result.actions, 7);
    assert!(result
        .events
        .windows(2)
        .all(|pair| pair[0].av <= pair[1].av));
}

#[test]
fn an_action_exactly_at_the_deadline_is_not_executed() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.actions = vec![action("lethal", vec![damage(2000.0, Target::AllEnemies)])];
    let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 100.0)]]);
    input.max_av = 100.0;
    let result = run(input);
    assert_eq!(result.actions, 0);
    assert!(actions(&result).is_empty());
    close(state(&result, UnitId(1)).hp, 1000.0);
    assert_eq!(result.outcome, Outcome::Defeat);
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
}

#[test]
fn terminal_elimination_settles_before_action_limit() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.actions = vec![action(
        "lethal",
        vec![damage(2000.0, Target::EnemyLowestHp)],
    )];
    let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 100.0)]]);
    input.max_actions = 1;
    let result = run(input);
    assert_eq!(result.outcome, Outcome::Victory);
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    close(state(&result, UnitId(1)).hp, 0.0);
    assert_eq!(result.actions, 1);
}

#[test]
fn critical_probability_endpoints_have_hand_computed_damage() {
    for (rate, expected_hp, expected_critical) in [(0.0, 990.0, false), (1.0, 980.0, true)] {
        let mut ally = unit(UnitId(0), 100.0);
        ally.stats.crit_rate = rate;
        ally.actions = vec![action(
            "hit",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.0,
                flat: 0.0,
                hits: 1,
                can_crit: true,
                target: Target::EnemyLowestHp,
            }],
        )];
        let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 1.0)]]);
        input.max_av = 101.0;
        let result = run(input);
        close(state(&result, UnitId(1)).hp, expected_hp);
        let hits: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.kind == "damage")
            .collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].critical, Some(expected_critical));
        close(hits[0].amount.expect("damage amount"), 1000.0 - expected_hp);
    }
}

#[test]
fn priority_chooses_affordable_skill_and_pays_before_gaining() {
    let mut ally = unit(UnitId(0), 100.0);
    let mut skill = action("skill", vec![damage(30.0, Target::EnemyLowestHp)]);
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 2;
    let mut basic = action("basic", vec![damage(10.0, Target::EnemyLowestHp)]);
    basic.sp_gain = 1;
    ally.actions = vec![skill, basic];
    let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 1.0)]]);
    input.ally_skill_points.initial = 1;
    input.enemy_skill_points.initial = 4;
    input.max_av = 301.0;
    let result = run(input);
    assert_eq!(
        actions(&result),
        vec![
            (EventId::Unit(UnitId(0)), "basic", 100.0),
            (EventId::Unit(UnitId(0)), "skill", 200.0),
            (EventId::Unit(UnitId(0)), "basic", 300.0)
        ]
    );
    close(state(&result, UnitId(1)).hp, 950.0);
    assert_eq!(result.ally_skill_points, 1);
    assert_eq!(result.enemy_skill_points, 4);
}

#[test]
fn automatic_ultimates_do_not_consume_the_next_normal_turn() {
    let mut ally = unit(UnitId(0), 100.0);
    let mut ult = action("ult", vec![damage(5.0, Target::EnemyLowestHp)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.0;
    let mut basic = action("basic", vec![damage(10.0, Target::EnemyLowestHp)]);
    basic.energy_gain = 100.0;
    ally.actions = vec![ult, basic];
    let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 1.0)]]);
    input.max_av = 201.0;
    let result = run(input);
    assert_eq!(
        actions(&result),
        vec![
            (EventId::Unit(UnitId(0)), "basic", 100.0),
            (EventId::Unit(UnitId(0)), "ult", 100.0),
            (EventId::Unit(UnitId(0)), "basic", 200.0),
            (EventId::Unit(UnitId(0)), "ult", 200.0)
        ]
    );
    close(state(&result, UnitId(1)).hp, 970.0);
    close(state(&result, UnitId(0)).energy, 0.0);
    assert_eq!(result.actions, 4);
}

#[test]
fn health_shields_energy_and_skill_points_are_capped() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.initial_hp = 20.0;
    ally.initial_energy = 90.0;
    let mut support = action(
        "support",
        vec![
            Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.0,
                flat: 2000.0,
                target: Target::SelfUnit,
            },
            shield(80.0, 100.0, 2),
            shield(80.0, 100.0, 2),
            Effect::Energy {
                amount: 1000.0,
                target: Target::SelfUnit,
            },
        ],
    );
    support.sp_gain = 2;
    support.energy_gain = 100.0;
    ally.actions = vec![support];
    let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 1.0)]]);
    input.ally_skill_points.initial = 4;
    input.max_av = 101.0;
    let result = run(input);
    close(state(&result, UnitId(0)).hp, 1000.0);
    close(state(&result, UnitId(0)).shield, 100.0);
    close(state(&result, UnitId(0)).energy, 100.0);
    assert_eq!(result.ally_skill_points, 5);
}

#[test]
fn shield_absorbs_before_hp_and_expires_at_recipient_turn_start() {
    for (duration, expected_hp) in [(1, 960.0), (2, 985.0)] {
        let mut ally = unit(UnitId(0), 100.0);
        let mut cast = action("shield", vec![shield(25.0, 25.0, duration)]);
        cast.kind = ActionKind::Skill;
        cast.sp_cost = 1;
        ally.actions = vec![cast, idle()];
        let mut enemy = unit(UnitId(1), 50.0);
        enemy.actions = vec![action("hit", vec![damage(40.0, Target::EnemyLowestHp)])];
        let mut input = scenario(vec![ally], vec![vec![enemy]]);
        input.ally_skill_points.initial = 1;
        input.max_av = 201.0;
        let result = run(input);
        close(state(&result, UnitId(0)).hp, expected_hp);
        close(state(&result, UnitId(0)).shield, 0.0);
    }
}

#[test]
fn next_turn_distance_replaces_pending_shifts_and_is_consumed_once() {
    use battle_core::expression::Expression;
    let owner = UnitId(0);
    let target = Target::SelfUnit;
    for (ratio, second) in [(0., 100.), (0.5, 137.5), (1.25, 212.5)] {
        let mut s = scenario(vec![unit(owner, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
        s.max_actions = 3;
        s.mechanics
            .dynamic_values
            .insert(owner, [("cost".into(), ratio)].into());
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![
                Effect::AdvanceNext {
                    fraction: 0.25,
                    target,
                },
                Effect::SetNextTurnDistance {
                    ratio: Expression::Variable { key: "cost".into() },
                    target,
                },
                Effect::AdvanceNext {
                    fraction: 0.125,
                    target,
                },
            ],
        ));
        let result = run(s);
        let times: Vec<_> = actions(&result).into_iter().map(|(_, _, av)| av).collect();
        assert_eq!(times, [100., second, second + 100.]);
    }
}

#[test]
fn next_turn_distance_checks_the_change_from_the_pending_schedule() {
    use battle_core::expression::Expression;
    let owner = UnitId(0);
    let target = Target::SelfUnit;
    let mut s = scenario(vec![unit(owner, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 2;
    let protection = restrict_turn(&mut s, "protected", Permission::ReceiveDelay, target, None);
    s.allies[0].actions[0].effects = vec![
        protection,
        Effect::AdvanceNext {
            fraction: 0.75,
            target,
        },
        // 新距离小于标准距离，却比已排定的四分之一条更晚。
        Effect::SetNextTurnDistance {
            ratio: Expression::Constant { value: 0.5 },
            target,
        },
    ];
    assert_eq!(actions(&run(s))[1].2, 125.);
}

#[test]
fn next_turn_distance_rejects_negative_and_overflowing_distances() {
    use battle_core::expression::Expression;
    for (value, reason) in [
        (-0.1, "negative next turn distance"),
        (f64::MAX, "nonfinite next turn distance"),
    ] {
        let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
        s.allies[0].actions[0].effects = vec![Effect::SetNextTurnDistance {
            ratio: Expression::Constant { value },
            target: Target::SelfUnit,
        }];
        assert_eq!(simulate(&s, 42, false).unwrap_err(), reason);
    }
}

#[test]
fn explicit_next_advance_applies_only_when_turn_finishes() {
    for (fraction, expected_times) in [
        (0.5, vec![100.0, 150.0, 200.0, 250.0]),
        (-0.5, vec![100.0, 250.0]),
    ] {
        let mut ally = unit(UnitId(0), 100.0);
        ally.actions = vec![action(
            "shift",
            vec![Effect::AdvanceNext {
                fraction,
                target: Target::SelfUnit,
            }],
        )];
        let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 1.0)]]);
        input.max_av = 251.0;
        let result = run(input);
        let actual: Vec<_> = actions(&result).into_iter().map(|(_, _, av)| av).collect();
        assert_eq!(actual, expected_times);
    }
}

fn targeting_scenario(can_crit: bool) -> Scenario {
    let low = unit(UnitId(0), 1.0);
    let mut high = unit(UnitId(1), 1.0);
    high.stats.taunt = 3.0;
    let mut enemy = unit(UnitId(2), 100.0);
    enemy.stats.crit_rate = 0.5;
    enemy.actions = vec![action(
        "sample",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 0.0,
            hits: 100,
            can_crit,
            target: Target::EnemyRandomTaunt,
        }],
    )];
    let mut input = scenario(vec![low, high], vec![vec![enemy]]);
    input.max_actions = 20;
    input.max_av = 2500.0;
    input
}

fn hit_targets(result: &BattleResult) -> Vec<EventId> {
    result
        .events
        .iter()
        .filter(|event| event.kind == "damage")
        .map(|event| event.target.clone().expect("damage target"))
        .collect()
}

#[test]
fn weighted_targets_obey_support_and_a_predeclared_probability_band() {
    // For weights 1:3, P(high)=0.75. This fixed wide smoke-test band rejects
    // a uniform sampler; it is not a precision claim or real-game validation.
    let result = run(targeting_scenario(false));
    let targets = hit_targets(&result);
    assert_eq!(targets.len(), 2000);
    assert!(targets
        .iter()
        .all(|id| matches!(*id, EventId::Unit(UnitId(0 | 1)))));
    let frequency = targets
        .iter()
        .filter(|id| **id == EventId::Unit(UnitId(1)))
        .count() as f64
        / 2000.0;
    assert!(
        (0.70..=0.80).contains(&frequency),
        "observed high-weight frequency {frequency}"
    );
    assert!(!(0.70..=0.80).contains(&0.5));
    close(state(&result, UnitId(0)).hp, 1000.0);
    close(state(&result, UnitId(1)).hp, 1000.0);
}

#[test]
fn target_stream_is_independent_of_critical_sampling() {
    let without_crits = run(targeting_scenario(false));
    let with_crits = run(targeting_scenario(true));
    assert_eq!(hit_targets(&without_crits), hit_targets(&with_crits));
}

#[test]
fn multihit_random_damage_retargets_only_living_enemies() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 10.0,
            hits: 100,
            can_crit: false,
            target: Target::EnemyRandomTaunt,
        }],
    )];
    let mut first = unit(UnitId(1), 1.0);
    let mut second = unit(UnitId(2), 1.0);
    first.initial_hp = 10.0;
    second.initial_hp = 10.0;
    first.stats.taunt = 1e6;
    let result = run(scenario(vec![ally], vec![vec![first, second]]));
    let hits = hit_targets(&result);
    assert_eq!(hits.len(), 2);
    assert_ne!(hits[0], hits[1]);
    assert_eq!(result.outcome, Outcome::Victory);
}

#[test]
fn waves_preserve_the_global_av_budget_and_ally_schedule() {
    for (budget, expected_outcome, expected_cleared, expected_actions) in [
        (150.0, Outcome::Defeat, 1, 1),
        (200.0, Outcome::Defeat, 1, 1),
        (201.0, Outcome::Victory, 2, 2),
    ] {
        let mut ally = unit(UnitId(0), 100.0);
        ally.actions = vec![action("hit", vec![damage(10.0, Target::EnemyLowestHp)])];
        let mut first = unit(UnitId(1), 50.0);
        let mut second = unit(UnitId(2), 50.0);
        first.initial_hp = 10.0;
        second.initial_hp = 10.0;
        let mut input = scenario(vec![ally], vec![vec![first], vec![second]]);
        input.max_av = budget;
        let result = run(input);
        assert_eq!(result.outcome, expected_outcome);
        assert_eq!(result.waves_cleared, expected_cleared);
        assert_eq!(result.actions, expected_actions);
        if expected_outcome == Outcome::Victory {
            close(result.elapsed_av, 200.0);
        }
    }
}

#[test]
fn revival_charges_and_penalties_use_a_separate_clock() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.stats.max_hp = 10.0;
    ally.initial_hp = 10.0;
    ally.initial_energy = 70.0;
    let mut enemy = unit(UnitId(1), 200.0);
    enemy.actions = vec![action("lethal", vec![damage(10.0, Target::EnemyLowestHp)])];
    let mut input = scenario(vec![ally], vec![vec![enemy]]);
    input.mechanics.currency_wars_revival = Some(Revival {
        charges: 2,
        hp_fraction: 1.0,
        av_penalty: 30.0,
    });
    let mut collision = input.clone();
    collision
        .mechanics
        .traditional_summons
        .push(TraditionalSummon {
            id: "$countdown".into(),
            owner: UnitId(0),
            speed: 1.,
            action: Action {
                kind: ActionKind::FollowUp,
                ..idle()
            },
        });
    assert!(matches!(BattleSession::new(&collision, 42), Err(e) if e.contains("$countdown")));
    let result = run(input.clone());
    use battle_core::engine::{BattleSession, BattleStep};
    let mut session = BattleSession::new(&input, 42).unwrap();
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing normal turn")
        };
        let mut clocks = d
            .observation
            .axis
            .iter()
            .filter(|a| matches!(&a.id, EventId::Axis(name) if name == "$countdown"));
        let clock = clocks.next().unwrap();
        assert!(clock.summon_owner.is_none() && clocks.next().is_none());
        close(clock.waiting_av.unwrap(), d.observation.cycle_remaining_av);
        let id = d.id;
        if d.point == battle_core::decision::DecisionPoint::NormalTurn {
            let op = d.legal[0].clone();
            if op.actor == 0 {
                close(d.observation.now, 100.);
                close(clock.waiting_av.unwrap(), input.max_av - 100. - 30.);
                break;
            }
            close(d.observation.now, 50.);
            close(clock.waiting_av.unwrap(), input.max_av - 50.);
            session.submit(id, Some(op)).unwrap();
        } else {
            session.submit(id, None).unwrap();
        }
    }
    assert_eq!(
        actions(&result),
        vec![
            (EventId::Unit(UnitId(1)), "lethal", 50.0),
            (EventId::Unit(UnitId(0)), "wait", 100.0),
            (EventId::Unit(UnitId(1)), "lethal", 100.0),
            (EventId::Unit(UnitId(1)), "lethal", 150.0)
        ]
    );
    close(result.elapsed_av, 150.0);
    close(result.penalty_av, 60.0);
    close(state(&result, UnitId(0)).hp, 0.0);
    close(state(&result, UnitId(0)).energy, 70.0);
    assert_eq!(state(&result, UnitId(0)).revivals_left, 0);
    assert_eq!(result.outcome, Outcome::Defeat);
    assert_eq!(result.termination, Termination::AlliesDefeated);
}

#[test]
fn paid_personal_revival_requires_an_explicit_countdown_before_battle() {
    use battle_core::engine::BattleSession;

    let mut input = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 100.)]],
    );
    let mut later = unit(UnitId(2), 100.);
    later.revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 5.,
    });
    input.waves.push(vec![later]);
    assert!(matches!(
        BattleSession::new(&input, 42),
        Err(e) if e.contains("penalty for 2 ") && e.contains("mechanics.currency_wars_revival")
    ));
    input.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    assert!(BattleSession::new(&input, 42).is_ok());
    for invalid in [-1., f64::NAN, f64::INFINITY] {
        input.waves[1][0].revival.as_mut().unwrap().av_penalty = invalid;
        assert!(matches!(
            BattleSession::new(&input, 42),
            Err(e) if e.contains("revival AV penalty")
        ));
    }
}

#[test]
fn personal_revival_overrides_team_charges_health_and_penalty() {
    let mut enemy = unit(UnitId(1), 200.);
    enemy.actions = vec![action("lethal", vec![damage(1500., Target::AllEnemies)])];
    let mut input = scenario(vec![unit(UnitId(0), 100.)], vec![vec![enemy]]);
    input.max_actions = 1;
    input.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let free = run(input.clone());
    close(state(&free, UnitId(0)).hp, 500.);
    close(free.penalty_av, 0.);

    input.mechanics.currency_wars_revival = Some(Revival {
        charges: 2,
        hp_fraction: 1.,
        av_penalty: 30.,
    });
    for penalty in [0., 5.] {
        input.allies[0].revival.as_mut().unwrap().av_penalty = penalty;
        let result = run(input.clone());
        close(state(&result, UnitId(0)).hp, 500.);
        assert_eq!(state(&result, UnitId(0)).revivals_left, 0);
        close(result.penalty_av, penalty);
    }
}

#[test]
fn revival_penalty_can_exhaust_budget_without_advancing_natural_time() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.stats.max_hp = 10.0;
    ally.initial_hp = 10.0;
    let mut enemy = unit(UnitId(1), 200.0);
    enemy.actions = vec![action("lethal", vec![damage(10.0, Target::EnemyLowestHp)])];
    let mut input = scenario(vec![ally], vec![vec![enemy]]);
    input.mechanics.currency_wars_revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 50.0,
    });
    input.max_av = 100.0;
    let mut protected = input.clone();
    protected.max_actions = 1;
    protected.mechanics.triggers.push(Trigger {
        subject: Some(EventId::Unit(UnitId(0))),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BeforeIncapacitation,
            vec![Effect::RestoreEventHp { fraction: 0.5 }],
        )
    });
    let saved = run(protected);
    close(saved.penalty_av, 0.);
    assert_eq!(state(&saved, UnitId(0)).revivals_left, 1);
    assert!(!saved
        .events
        .iter()
        .any(|e| matches!(e.kind.as_str(), "death" | "revive" | "revival_av_penalty")));
    let result = run(input);
    close(result.elapsed_av, 50.0);
    close(result.penalty_av, 50.0);
    close(state(&result, UnitId(0)).hp, 5.0);
    assert_eq!(result.actions, 1);
    assert_eq!(result.outcome, Outcome::Defeat);
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
}

#[test]
fn action_limit_and_cancellation_are_incomplete_not_defeats() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 100.0)]],
    );
    input.max_actions = 1;
    let validated = input;
    let limited = simulate(&validated, 42, true).unwrap();
    assert_eq!(limited.outcome, Outcome::Incomplete);
    assert_eq!(limited.termination, Termination::ActionLimit);
    assert_eq!(limited.actions, 1);
    let cancelled = simulate_cancellable(&validated, 42, true, &mut || true).unwrap();
    assert_eq!(cancelled.outcome, Outcome::Incomplete);
    assert_eq!(cancelled.termination, Termination::Cancelled);
    assert_eq!(cancelled.actions, 0);
}

#[test]
fn same_seed_replays_the_full_result_and_trace_does_not_change_state() {
    let validated = targeting_scenario(true);
    for seed in [0, 1, 42, u64::MAX] {
        let first = simulate(&validated, seed, true).unwrap();
        let second = simulate(&validated, seed, true).unwrap();
        assert_eq!(
            serde_json::to_value(&first).unwrap(),
            serde_json::to_value(&second).unwrap()
        );
        let mut traced = serde_json::to_value(&first).unwrap();
        let quiet = simulate(&validated, seed, false).unwrap();
        assert!(quiet.events.is_empty());
        traced["events"] = serde_json::json!([]);
        assert_eq!(traced, serde_json::to_value(quiet).unwrap());
    }
    assert_ne!(
        hit_targets(&simulate(&validated, 0, true).unwrap()),
        hit_targets(&simulate(&validated, 1, true).unwrap())
    );
}

#[test]
fn unknown_fields_and_effects_are_not_silently_dropped() {
    let base = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 100.0)]],
    );
    let mut unknown_field = serde_json::to_value(&base).unwrap();
    unknown_field["hidden_buff"] = serde_json::json!(10);
    assert!(serde_json::from_value::<Scenario>(unknown_field).is_err());
    let mut unknown_effect = serde_json::to_value(&base).unwrap();
    unknown_effect["allies"][0]["actions"][0]["effects"][0] =
        serde_json::json!({"type": "summon", "id": "extra"});
    assert!(serde_json::from_value::<Scenario>(unknown_effect).is_err());
}

#[test]
fn valid_over_reduction_and_negative_penetration_reach_settlement() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.stats.defense_reduction = 1.1;
    ally.stats.defense_ignore = 1.1;
    ally.stats.resistance_penetration = -0.1;
    ally.actions = vec![action("hit", vec![damage(10.0, Target::EnemyLowestHp)])];
    let mut enemy = unit(UnitId(1), 1.0);
    enemy.stats.defense = 1000.0;
    let mut input = scenario(vec![ally], vec![vec![enemy]]);
    input.max_av = 101.0;
    // Effective defense is clamped to zero; resistance multiplier is 0.9.
    close(state(&run(input), UnitId(1)).hp, 991.0);
}

#[test]
fn waves_preserve_team_resources_but_load_new_enemy_initial_energy() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.initial_hp = 30.0;
    let mut basic = action("hit", vec![damage(10.0, Target::EnemyLowestHp)]);
    basic.energy_gain = 5.0;
    basic.sp_gain = 1;
    ally.actions = vec![basic];
    let mut skill = action("skill", vec![damage(7.0, Target::EnemyLowestHp)]);
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 2;
    let mut first = unit(UnitId(1), 200.0);
    first.initial_hp = 10.0;
    first.actions = vec![skill.clone(), idle()];
    let mut second = unit(UnitId(2), 200.0);
    second.initial_hp = 10.0;
    second.initial_energy = 50.0;
    let mut ultimate = action("ult", vec![damage(3.0, Target::EnemyLowestHp)]);
    ultimate.kind = ActionKind::Ultimate;
    ultimate.energy_cost = 50.0;
    second.actions = vec![ultimate, skill, idle()];
    let mut input = scenario(vec![ally], vec![vec![first], vec![second]]);
    input.enemy_skill_points.initial = 2;
    let result = run(input);
    assert_eq!(
        actions(&result),
        vec![
            (EventId::Unit(UnitId(1)), "skill", 50.0),
            (EventId::Unit(UnitId(0)), "hit", 100.0),
            (EventId::Unit(UnitId(2)), "ult", 100.0),
            (EventId::Unit(UnitId(2)), "wait", 150.0),
            (EventId::Unit(UnitId(0)), "hit", 200.0),
        ]
    );
    assert_eq!(result.outcome, Outcome::Victory);
    close(state(&result, UnitId(0)).hp, 20.0);
    close(state(&result, UnitId(0)).energy, 10.0);
    assert_eq!(result.ally_skill_points, 2);
    assert_eq!(result.enemy_skill_points, 0);
}

#[test]
fn final_elimination_within_one_action_wins_before_its_penalty_budget_check() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.actions = vec![action(
        "two_hits",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 10.0,
            hits: 2,
            can_crit: false,
            target: Target::EnemyLowestHp,
        }],
    )];
    let mut enemy = unit(UnitId(1), 1.0);
    enemy.stats.max_hp = 10.0;
    enemy.initial_hp = 10.0;
    enemy.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 1000.0,
    });
    let mut input = scenario(vec![ally], vec![vec![enemy]]);
    input.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    input.max_av = 101.0;
    let result = run(input);
    // Hit 1 revives at 5 HP; hit 2 kills. The action settles before budget checking.
    assert_eq!(result.outcome, Outcome::Victory);
    assert_eq!(result.actions, 1);
    close(result.elapsed_av, 100.0);
    close(result.penalty_av, 1.0); // Current cycle had only one AV left.
    close(state(&result, UnitId(1)).hp, 0.0);
}

#[test]
fn immediate_ultimate_chains_obey_both_limit_and_mid_chain_cancellation() {
    let mut ally = unit(UnitId(0), 100.0);
    ally.initial_energy = 100.0;
    let mut ultimate = action(
        "refill",
        vec![Effect::Energy {
            amount: 100.0,
            target: Target::SelfUnit,
        }],
    );
    ultimate.kind = ActionKind::Ultimate;
    ultimate.energy_cost = 100.0;
    ally.actions = vec![ultimate, idle()];
    let mut input = scenario(vec![ally], vec![vec![unit(UnitId(1), 100.0)]]);
    input.max_actions = 10;
    let validated = input;
    let limited = simulate(&validated, 42, true).unwrap();
    assert_eq!(limited.outcome, Outcome::Incomplete);
    assert_eq!(limited.termination, Termination::ActionLimit);
    assert_eq!(limited.actions, 10);
    close(limited.elapsed_av, 0.0);
    let mut calls = 0;
    let cancelled = simulate_cancellable(&validated, 42, true, &mut || {
        calls += 1;
        calls == 3
    })
    .unwrap();
    assert_eq!(cancelled.outcome, Outcome::Incomplete);
    assert_eq!(cancelled.termination, Termination::Cancelled);
    assert_eq!(cancelled.actions, 2);
    close(cancelled.elapsed_av, 0.0);
}

#[test]
fn by_turn_shifts_the_active_axis_on_reschedule_and_other_axes_immediately() {
    for fraction in [0.25, -0.25] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.), unit(UnitId(1), 50.)],
            vec![vec![unit(UnitId(2), 1.)]],
        );
        s.max_av = 101.;
        // 由队友监听当前回合，施放者与回合持有者不同。
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(0).into()),
            ..Trigger::new(
                UnitId(1),
                BattleEvent::TurnStart,
                vec![
                    Effect::AdvanceByTurn {
                        target: Target::AllAllies,
                        fraction,
                    },
                    Effect::WithTargets {
                        selection: TargetSelection::new(TargetSide::Friendly),
                        effects: vec![Effect::Conditional {
                            condition: Condition::IsTurnOwner {
                                target: Target::ContextTarget,
                            },
                            then_effects: vec![Effect::Energy {
                                target: Target::ContextTarget,
                                amount: 5.,
                            }],
                            else_effects: vec![],
                        }],
                    },
                ],
            )
        });
        let r = run(s);
        let owner = state(&r, UnitId(0));
        let other = state(&r, UnitId(1));
        close(
            owner.remaining_distance,
            (1. - fraction) * 10000. - (r.elapsed_av - 100.) * 100.,
        );
        close(
            other.remaining_distance,
            (1. - fraction) * 10000. - r.elapsed_av * 50.,
        );
        close(owner.energy, 5.);
        close(other.energy, 0.);
    }
}

#[test]
fn by_turn_delays_the_current_owner_when_a_status_is_applied() {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 250.;
    let delay = timed_status(
        &mut s,
        "delay",
        StatusKind::Debuff,
        1,
        &[battle_core::modifiers::Property::DelayOnApplication],
        None,
        Target::EventSource,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        uses: 1,
        ..Trigger::new(UnitId(1), BattleEvent::TurnStart, vec![delay])
    });
    let result = run(s);
    assert_eq!(result.actions, 1);
    close(state(&result, UnitId(0)).remaining_distance, 5000.);
}
