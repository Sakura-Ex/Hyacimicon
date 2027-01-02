//! 额外回合可以插在选招中，收尾引起的场面变化要在下一次行动前生效。
mod conditions;
mod field;
#[cfg(feature = "diagnostics")]
mod input_binding;
mod returned_values;
use crate::common::*;
use battle_core::{
    batch::{run_batch, BatchRequest},
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

fn hook(owner: UnitId, event: BattleEvent, effect: Effect) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![effect],
        expires_on: None,
        duration: 0,
    }
}

fn extra(action: Option<&str>) -> Effect {
    Effect::Request {
        kind: RequestKind::ExtraTurn,
        action: action.map(String::from),
        target: Target::SelfUnit,
    }
}

fn energy(amount: f64) -> Effect {
    Effect::Energy {
        target: Target::SelfUnit,
        amount,
    }
}

fn duel() -> Scenario {
    scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]])
}

fn stepped(s: &Scenario) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let (id, op) = (d.id, d.legal.first().cloned());
        session.submit(id, op).unwrap();
    }
    session.into_result().unwrap()
}

#[test]
fn closing_damage_cancels_the_interrupted_natural_choice() {
    let mut s = duel();
    let mut ally = unit(UnitId(1), 80.);
    ally.actions = vec![action("win", vec![damage(1000., Target::AllEnemies)])];
    s.allies.push(ally);
    crate::common::number_enemies(&mut s);
    s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::TurnStart, extra(None)),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnEnd,
            damage(1000., Target::SelfUnit),
        ),
    ]);
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 2));
        close(state(&r, UnitId(0)).hp, 0.);
        close(r.elapsed_av, 125.);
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
    assert_eq!(batch.wins, 2);
}

fn add_death_rattle(s: &mut Scenario) {
    let mut enemy = unit(UnitId(2), 1.);
    enemy.initial_hp = 500.;
    enemy.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("photo", vec![damage(100., Target::AbilityTarget)])
    });
    s.waves[0].push(enemy);
    s.mechanics.triggers.push(hook(
        UnitId(2),
        BattleEvent::DeathRattle,
        Effect::RequestDeathRattle {
            action: "photo".into(),
        },
    ));
}

#[test]
fn death_rattle_from_closing_damage_spends_the_last_action() {
    let mut s = duel();
    s.max_actions = 2;
    s.allies[0]
        .actions
        .insert(0, action("win", vec![damage(1000., Target::AllEnemies)]));
    add_death_rattle(&mut s);
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::BattleStart, extra(Some("wait"))),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnEnd,
            damage(500., Target::AllEnemies),
        ),
    ]);
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(
            (r.outcome, r.termination, r.actions),
            (Outcome::Incomplete, Termination::ActionLimit, 2)
        );
        close(r.elapsed_av, 0.);
        close(state(&r, UnitId(0)).hp, 900.);
        close(state(&r, UnitId(1)).hp, 500.);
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
    assert_eq!((batch.incomplete, batch.wins), (2, 0));
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    assert_eq!((r.outcome, r.actions), (Outcome::Victory, 3));
}

fn change_phase(preselected: Option<&str>, replacement: Option<Vec<Action>>) -> Scenario {
    let mut s = duel();
    s.allies[0].actions = vec![action("win", vec![damage(1000., Target::AllEnemies)])];
    s.waves[0][0].actions = vec![action("hit", vec![damage(1000., Target::AllEnemies)])];
    s.mechanics.inactive_turns.insert(UnitId(1));
    s.mechanics.enemy_phases.insert(
        UnitId(1),
        vec![EnemyPhase {
            max_hp: 1000.,
            actions: replacement,
            ..Default::default()
        }],
    );
    s.mechanics.triggers.extend([
        hook(UnitId(1), BattleEvent::BattleStart, extra(preselected)),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnStart,
            damage(1000., Target::AllEnemies),
        ),
        hook(UnitId(0), BattleEvent::ExtraTurnEnd, energy(10.)),
    ]);
    s
}

#[test]
fn phase_change_retains_a_choice_when_the_action_table_is_inherited() {
    for action in [Some("hit"), None] {
        let s = change_phase(action, None);
        let r = simulate(&s, 42).unwrap();
        assert_eq!((r.outcome, r.actions), (Outcome::Defeat, 1));
        close(r.elapsed_av, 0.);
    }
}

#[test]
fn replacing_the_action_table_invalidates_the_old_slot_but_still_closes() {
    let replacement = action("hit", vec![damage(600., Target::AllEnemies)]);
    let mut s = change_phase(Some("hit"), Some(vec![replacement]));
    for shorter in [false, true] {
        if shorter {
            s.waves[0][0].actions.insert(0, idle());
        }
        let r = simulate(&s, 42).unwrap();
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
        close(state(&r, UnitId(0)).hp, 1000.);
        close(state(&r, UnitId(0)).energy, 10.);
    }
}

fn one_skill() -> Scenario {
    let mut s = duel();
    s.ally_skill_points.initial = 1;
    s.allies[0].actions = vec![Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action("strike", vec![damage(100., Target::AllEnemies)])
    }];
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::ExtraTurnEnd,
        damage(1000., Target::AllEnemies),
    ));
    s
}

#[test]
fn payment_failure_after_turn_start_still_dispatches_turn_end() {
    for action in [Some("strike"), None] {
        let mut s = one_skill();
        s.max_av = 50.;
        s.mechanics.triggers.extend([
            hook(UnitId(0), BattleEvent::BattleStart, extra(action)),
            hook(
                UnitId(0),
                BattleEvent::ExtraTurnStart,
                Effect::SkillPoints {
                    amount: Expression::Constant { value: -1. },
                },
            ),
        ]);
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!(
                (r.outcome, r.actions, r.ally_skill_points),
                (Outcome::Victory, 0, 0)
            );
            close(r.elapsed_av, 0.);
        }
    }
}

#[test]
fn empty_extra_turn_closes_before_the_cycle_expires() {
    for max_av in [100., 101.] {
        let mut s = one_skill();
        s.max_av = max_av;
        s.mechanics.unit_before_cycle = true;
        s.mechanics
            .triggers
            .push(hook(UnitId(0), BattleEvent::TurnEnd, extra(None)));
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
            close(r.elapsed_av, 100.);
        }
    }
}

#[test]
fn the_last_allowed_action_can_finish_its_extra_turn() {
    let mut s = one_skill();
    s.max_actions = 1;
    s.mechanics
        .triggers
        .push(hook(UnitId(0), BattleEvent::BattleStart, extra(None)));
    let r = simulate(&s, 42).unwrap();
    assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
}

fn ready_after_extra_turn() -> Scenario {
    let mut s = duel();
    s.allies[0].actions.extend([
        Action {
            energy_gain: 100.,
            ..action("prepare", vec![])
        },
        Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("ult", vec![damage(100., Target::AllEnemies)])
        },
    ]);
    s
}

fn decline_ready_ultimate(session: &mut BattleSession<'_>) {
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missed the ultimate window");
        };
        let ready = d.point == DecisionPoint::Insert && !d.legal.is_empty();
        let choice = (d.point != DecisionPoint::Insert).then(|| d.legal[0].clone());
        let id = d.id;
        session.submit(id, choice).unwrap();
        if ready {
            break;
        }
    }
}

#[test]
fn closing_reinforcement_does_not_repeat_an_answered_insert_window() {
    let mut s = ready_after_extra_turn();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.mechanics.queue_capacity = Some(1);
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::BattleStart, extra(Some("prepare"))),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnEnd,
            damage(1000., Target::AllEnemies),
        ),
    ]);
    let mut session = BattleSession::new(&s, 42).unwrap();
    decline_ready_ultimate(&mut session);
    let BattleStep::Decision(next) = session.advance().unwrap() else {
        panic!("missing turn")
    };
    assert_eq!(next.point, DecisionPoint::NormalTurn);
    close(next.observation.now, 100.);
    assert!(next
        .observation
        .units
        .iter()
        .any(|u| u.id == UnitId(2) && u.alive));
    assert!(next.legal.iter().any(|op| op.action == 2));
}

#[test]
fn a_final_av_extra_turn_allows_one_insert_before_end_and_can_decline_it() {
    let mut s = ready_after_extra_turn();
    s.mechanics.unit_before_cycle = true;
    s.max_av = 100.;
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::TurnEnd, extra(Some("prepare"))),
        hook(UnitId(0), BattleEvent::ExtraTurnEnd, energy(10.)),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnEnd,
            damage(50., Target::AllEnemies),
        ),
    ]);
    // 只有先消耗 100 点再触发回合收尾才会剩下 10 点。
    let r = simulate(&s, 42).unwrap();
    assert_eq!(
        (r.actions, r.termination),
        (3, Termination::AvBudgetExhausted)
    );
    close(state(&r, UnitId(0)).energy, 10.);
    close(state(&r, UnitId(1)).hp, 850.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    decline_ready_ultimate(&mut session);
    let mut polls = 0;
    let BattleStep::Finished(r) = session
        .advance_cancellable(&mut || {
            polls += 1;
            true
        })
        .unwrap()
    else {
        panic!("only closing events remain");
    };
    assert_eq!(
        (r.actions, r.termination),
        (2, Termination::AvBudgetExhausted)
    );
    close(state(r, UnitId(0)).energy, 100.);
    close(state(r, UnitId(1)).hp, 950.);
    assert_eq!(polls, 0);
}

#[test]
fn opening_damage_can_spend_the_budget_before_the_extra_turn_selects() {
    let mut s = duel();
    s.max_actions = 1;
    add_death_rattle(&mut s);
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::BattleStart, extra(None)),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnStart,
            damage(500., Target::AllEnemies),
        ),
        hook(UnitId(0), BattleEvent::ExtraTurnEnd, energy(10.)),
    ]);
    let r = simulate(&s, 42).unwrap();
    assert_eq!((r.actions, r.termination), (1, Termination::ActionLimit));
    close(state(&r, UnitId(0)).hp, 900.);
    close(state(&r, UnitId(0)).energy, 10.);
}

#[test]
fn the_cycle_priority_also_applies_to_requests_created_by_closing_events() {
    for first in [false, true] {
        let mut s = duel();
        s.max_av = 50.;
        s.mechanics.unit_before_cycle = first;
        s.allies[0]
            .actions
            .push(action("win", vec![damage(1000., Target::AllEnemies)]));
        s.mechanics.currency_wars_revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 50.,
        });
        s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
        s.mechanics.triggers.extend([
            hook(UnitId(0), BattleEvent::BattleStart, extra(Some("wait"))),
            hook(
                UnitId(0),
                BattleEvent::ExtraTurnEnd,
                damage(1000., Target::SelfUnit),
            ),
            hook(UnitId(0), BattleEvent::ExtraTurnEnd, extra(Some("win"))),
        ]);
        let result = simulate(&s, 42).unwrap();
        close(result.penalty_av, 50.);
        let expected = if first {
            (Outcome::Victory, 2)
        } else {
            (Outcome::Defeat, 1)
        };
        assert_eq!((result.outcome, result.actions), expected);
    }
}

#[test]
fn a_new_cycle_opens_a_new_insert_window_after_a_decline() {
    let mut s = ready_after_extra_turn();
    s.max_av = 200.;
    s.mechanics.cycles = vec![100., 100.];
    s.mechanics.unit_before_cycle = true;
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::TurnEnd, extra(Some("prepare"))),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnEnd,
            damage(50., Target::AllEnemies),
        ),
    ]);
    let mut session = BattleSession::new(&s, 42).unwrap();
    decline_ready_ultimate(&mut session);
    let BattleStep::Decision(next) = session.advance().unwrap() else {
        panic!("missing new cycle")
    };
    assert_eq!(next.point, DecisionPoint::Insert);
    assert_eq!(next.observation.cycle, 2);
    assert_eq!(next.legal.len(), 1);
    close(next.observation.now, 100.);
}

#[test]
fn a_request_from_the_final_cycle_end_cannot_start_another_turn() {
    let mut s = duel();
    s.max_av = 50.;
    s.mechanics.unit_before_cycle = true;
    s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
    s.mechanics
        .triggers
        .push(hook(UnitId(0), BattleEvent::CycleEnd, extra(None)));
    let result = simulate(&s, 42).unwrap();
    assert_eq!(
        (result.actions, result.termination),
        (0, Termination::AvBudgetExhausted)
    );
}

#[test]
fn an_extra_turn_at_zero_av_can_insert_an_ultimate_without_a_turn_end_listener() {
    let mut s = ready_after_extra_turn();
    s.max_av = 100.;
    s.mechanics.unit_before_cycle = true;
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::TurnEnd,
        extra(Some("prepare")),
    ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(
        (r.actions, r.termination),
        (3, Termination::AvBudgetExhausted)
    );
    close(state(&r, UnitId(1)).hp, 900.);
}

#[test]
fn a_preselected_extra_turn_can_retarget_without_double_payment() {
    let mut s = duel();
    s.waves[0][0].initial_hp = 900.;
    s.waves[0].push(unit(UnitId(2), 1.));
    s.max_actions = 1;
    s.ally_skill_points.initial = 2;
    s.allies[0].actions = vec![Action {
        sp_cost: 1,
        ..action(
            "two_hits",
            vec![
                damage(100., Target::AbilityTarget),
                Effect::SelectNextEnemy {
                    target: Target::EnemyLowestHp,
                },
                damage(100., Target::AbilityTarget),
            ],
        )
    }];
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::BattleStart, extra(Some("two_hits"))),
        hook(UnitId(0), BattleEvent::ExtraTurnEnd, energy(10.)),
    ]);

    let automatic = simulate(&s, 42).unwrap();
    close(state(&automatic, UnitId(1)).hp, 700.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missed the second hit");
        };
        if d.point == DecisionPoint::SegmentTarget {
            assert_eq!(d.observation.segment_index, Some(2));
            break (d.id, d.legal[0].clone());
        }
        assert_eq!(d.point, DecisionPoint::Insert);
        let id = d.id;
        session.submit(id, None).unwrap();
    };
    let mut fork = session.fork().unwrap();
    fork.submit(id, Some(op.clone())).unwrap();
    let BattleStep::Finished(default) = fork.advance().unwrap() else {
        panic!("default target did not finish");
    };
    close(state(default, UnitId(1)).hp, 700.);
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    let BattleStep::Finished(manual) = session.advance().unwrap() else {
        panic!("extra turn did not finish");
    };
    close(state(manual, UnitId(1)).hp, 800.);
    close(state(manual, UnitId(2)).hp, 900.);
    for r in [&automatic, default, manual] {
        assert_eq!((r.actions, r.ally_skill_points), (1, 1));
        close(state(r, UnitId(0)).energy, 10.);
    }
}

fn reinforcement_chain(event: BattleEvent) -> Scenario {
    let mut s = duel();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.mechanics.queue_capacity = Some(1);
    s.mechanics.triggers.extend([
        hook(UnitId(0), event, damage(1000., Target::AllEnemies)),
        hook(
            UnitId(0),
            BattleEvent::EnemyReinforced,
            damage(1000., Target::AllEnemies),
        ),
    ]);
    s
}

#[test]
fn closing_reinforcements_settle_even_when_the_action_limit_is_reached() {
    let mut s = reinforcement_chain(BattleEvent::ExtraTurnEnd);
    s.max_actions = 1;
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        extra(Some("wait")),
    ));
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
        assert!(r.queue.unwrap().remaining_ids.is_empty());
    }
}

#[test]
fn closing_reinforcements_settle_before_the_countdown_ends() {
    let mut s = reinforcement_chain(BattleEvent::TurnEnd);
    s.max_av = 100.;
    s.mechanics.unit_before_cycle = true;
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
        close(r.elapsed_av, 100.);
    }
}

#[test]
fn an_extra_turn_interrupting_selection_allows_an_ultimate_before_end() {
    for max_av in [100., 200.] {
        let mut s = ready_after_extra_turn();
        s.waves[0][0].initial_hp = 100.;
        s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
        s.max_av = max_av;
        s.mechanics.unit_before_cycle = true;
        s.mechanics.triggers.extend([
            hook(UnitId(0), BattleEvent::TurnStart, extra(Some("prepare"))),
            hook(
                UnitId(0),
                BattleEvent::ExtraTurnEnd,
                damage(1000., Target::SelfUnit),
            ),
        ]);
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!((r.outcome, r.actions), (Outcome::Victory, 2));
            close(r.elapsed_av, 100.);
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        decline_ready_ultimate(&mut session);
        let BattleStep::Finished(r) = session.advance().unwrap() else {
            panic!("an answered insert must close before restoring the natural choice");
        };
        assert_eq!((r.outcome, r.actions), (Outcome::Defeat, 1));
        close(state(r, UnitId(0)).energy, 100.);
    }
}

#[test]
fn a_waiting_priority_turn_preserves_the_ending_turns_ultimate_window() {
    for max_av in [100., 200.] {
        let mut s = ready_after_extra_turn();
        s.max_av = max_av;
        s.mechanics.unit_before_cycle = true;
        s.waves[0][0].initial_hp = 100.;
        s.allies[0].actions[1].effects.push(extra(Some("next")));
        s.allies[0].actions.push(action("next", vec![]));
        s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
        s.mechanics.set_insert_action_priority(
            UnitId(0),
            RequestKind::ExtraTurn,
            "next",
            InsertActionPriority::Chain,
        );
        s.mechanics.triggers.extend([
            hook(UnitId(0), BattleEvent::TurnStart, extra(Some("prepare"))),
            hook(
                UnitId(0),
                BattleEvent::ExtraTurnEnd,
                damage(1000., Target::SelfUnit),
            ),
        ]);
        // 第二个优先回合要等第一个收尾。此时仍能登记排在它之前的终结技。
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!((r.outcome, r.actions), (Outcome::Victory, 2));
            close(r.elapsed_av, 100.);
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        decline_ready_ultimate(&mut session);
        let BattleStep::Finished(r) = session.advance().unwrap() else {
            panic!("the queued extra turn must wait for the closing event");
        };
        assert_eq!((r.outcome, r.actions), (Outcome::Defeat, 1));

        // 改回同档后，先排队的额外回合占据队首。终结技不能越过它抢在收尾前出手。
        s.mechanics.insert_action_priorities.clear();
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!((r.outcome, r.actions), (Outcome::Defeat, 1));
        }
    }
}

#[test]
fn an_unavailable_insert_cannot_defer_a_turn_at_the_deadline() {
    let mut s = reinforcement_chain(BattleEvent::TurnEnd);
    s.max_actions = 1;
    s.max_av = 100.;
    s.mechanics.unit_before_cycle = true;
    s.allies[0].actions[0].energy_gain = 100.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("ult", vec![damage(100., Target::AllEnemies)])
    });
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
        close(state(&r, UnitId(0)).energy, 100.);
    }
}

#[test]
fn an_action_limit_before_the_deadline_preserves_the_natural_turn_snapshot() {
    let mut s = reinforcement_chain(BattleEvent::TurnEnd);
    s.max_actions = 1;
    s.max_av = 200.;
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!((r.termination, r.actions), (Termination::ActionLimit, 1));
        close(r.elapsed_av, 100.);
        close(state(&r, UnitId(1)).hp, 1000.);
        assert_eq!(r.queue.unwrap().remaining_ids, [UnitId(2)]);
    }
}

fn revival_deadline(first: bool, extra_turn: bool) -> Scenario {
    let mut s = duel();
    s.max_av = if extra_turn { 50. } else { 150. };
    s.mechanics.unit_before_cycle = first;
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 50.,
    });
    s.allies[0].actions = vec![action("hit", vec![damage(1000., Target::AllEnemies)])];
    if extra_turn {
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::BattleStart,
            extra(Some("hit")),
        ));
    }
    s
}

#[test]
fn an_insert_at_the_revival_deadline_respects_the_same_cycle_priority_at_the_action_limit() {
    for first in [false, true] {
        for extra_turn in [false, true] {
            let mut s = revival_deadline(first, extra_turn);
            s.allies[0].actions[0]
                .effects
                .push(Effect::request_insert_effects("finish"));
            s.allies[0].actions.push(Action::insert_effects(
                "finish",
                vec![Effect::SetHpFraction {
                    fraction: 0.,
                    target: Target::AllEnemies,
                }],
            ));
            for limit in [1, 2] {
                s.max_actions = limit;
                for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
                    assert_eq!(result.actions, 1);
                    if first {
                        assert_eq!(
                            result.outcome,
                            Outcome::Victory,
                            "limit {limit}, extra {extra_turn}"
                        );
                    } else {
                        assert_eq!(
                            result.termination,
                            Termination::AvBudgetExhausted,
                            "limit {limit}, extra {extra_turn}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_continued_turn_respects_the_cycle_priority_after_revival() {
    for extra_turn in [false, true] {
        for first in [false, true] {
            let mut s = revival_deadline(first, extra_turn);
            s.allies[0].actions[0].effects.push(Effect::ContinueTurn);
            let end = if extra_turn {
                BattleEvent::ExtraTurnEnd
            } else {
                BattleEvent::TurnEnd
            };
            s.mechanics.triggers.push(hook(UnitId(0), end, energy(7.)));
            for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
                close(result.penalty_av, 50.);
                if first {
                    assert_eq!((result.outcome, result.actions), (Outcome::Victory, 2));
                } else {
                    assert_eq!(
                        (result.termination, result.actions),
                        (Termination::AvBudgetExhausted, 1)
                    );
                    close(state(&result, UnitId(0)).energy, 7.);
                }
            }
        }
    }
}

#[test]
fn a_turn_start_revival_can_expire_before_the_first_choice() {
    for extra_turn in [false, true] {
        for first in [false, true] {
            let mut s = revival_deadline(first, extra_turn);
            let (start, end) = if extra_turn {
                (BattleEvent::ExtraTurnStart, BattleEvent::ExtraTurnEnd)
            } else {
                (BattleEvent::TurnStart, BattleEvent::TurnEnd)
            };
            s.mechanics.triggers.extend([
                hook(UnitId(0), start, damage(1000., Target::AllEnemies)),
                hook(UnitId(0), end, energy(7.)),
            ]);
            for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
                close(result.penalty_av, 50.);
                if first {
                    assert_eq!((result.outcome, result.actions), (Outcome::Victory, 1));
                } else {
                    assert_eq!(
                        (result.termination, result.actions),
                        (Termination::AvBudgetExhausted, 0)
                    );
                    close(state(&result, UnitId(0)).energy, 7.);
                }
            }
        }
    }
}

#[test]
fn an_interrupted_normal_choice_cannot_spend_a_second_action_after_timeout() {
    let mut s = revival_deadline(false, false);
    s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::TurnStart, extra(Some("hit"))),
        hook(UnitId(0), BattleEvent::ExtraTurnEnd, energy(3.)),
        hook(UnitId(0), BattleEvent::TurnEnd, energy(7.)),
    ]);
    for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(
            (result.termination, result.actions),
            (Termination::AvBudgetExhausted, 1)
        );
        close(state(&result, UnitId(0)).energy, 10.);
    }
}

#[test]
fn an_interrupted_extra_turn_closes_if_continuation_has_no_action_left() {
    let mut s = duel();
    s.max_actions = 1;
    s.allies[0].actions[0].effects.push(Effect::ContinueTurn);
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::BattleStart, extra(None)),
        hook(UnitId(0), BattleEvent::ExtraTurnEnd, energy(7.)),
    ]);
    for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(
            (result.termination, result.actions),
            (Termination::ActionLimit, 1)
        );
        close(state(&result, UnitId(0)).energy, 7.);
    }
}

#[test]
fn a_segment_already_in_progress_can_finish_after_the_countdown_expires() {
    let mut s = revival_deadline(false, false);
    s.allies[0].actions[0].effects.extend([
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1000., Target::AbilityTarget),
    ]);
    for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!((result.outcome, result.actions), (Outcome::Victory, 1));
        close(result.penalty_av, 50.);
    }
}

#[test]
fn a_ready_ultimate_from_turn_end_has_one_window_when_units_go_first() {
    let mut s = duel();
    s.max_av = 100.;
    s.mechanics.unit_before_cycle = true;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("win", vec![damage(1000., Target::AllEnemies)])
    });
    s.mechanics
        .triggers
        .push(hook(UnitId(0), BattleEvent::TurnEnd, energy(100.)));
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 2));
    }
    let mut session = BattleSession::new(&s, 42).unwrap();
    decline_ready_ultimate(&mut session);
    let BattleStep::Finished(r) = session.advance().unwrap() else {
        panic!("repeated window")
    };
    assert_eq!(
        (r.termination, r.actions),
        (Termination::AvBudgetExhausted, 1)
    );
}

fn form_at_deadline(turns: u8) -> Scenario {
    let mut s = revival_deadline(false, true);
    s.mechanics.triggers.clear();
    s.allies[0].actions = vec![
        idle(),
        Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("enter", vec![])
        },
    ];
    s.allies[0].initial_energy = 100.;
    s.mechanics.transformations.insert(
        UnitId(0),
        Transformation {
            entity_id: UnitId(2),
            entity_actions: vec![
                action("strike", vec![damage(1000., Target::AllEnemies)]),
                Action {
                    kind: ActionKind::FollowUp,
                    ..action("exit", vec![damage(1000., Target::AllEnemies)])
                },
            ],
            enter_effects: vec![],
            returned_values: vec![],
            turns,
            speed: 100.,
            speed_increment: 0.,
            speed_cap: 100.,
            speed_bonus_ratio: 0.,
            weakness: battle_core::elements::Element::Physical,
            actions: vec![("strike".into(), vec![])],
            required: Default::default(),
            finisher: "exit".into(),
            end_effects: vec![],
            renew_after_finisher: None,
            remaining_resource: "remaining".into(),
        },
    );
    s.mechanics.triggers.extend([
        hook(
            UnitId(2),
            BattleEvent::ExtraTurnStart,
            damage(1000., Target::AllEnemies),
        ),
        hook(
            UnitId(2),
            BattleEvent::ExtraTurnEnd,
            damage(10., Target::AllEnemies),
        ),
    ]);
    s
}

fn single_turn_form() -> Scenario {
    let mut s = form_at_deadline(1);
    s.mechanics.triggers.clear();
    s.waves[0][0].revival = None;
    s
}

#[test]
fn a_form_uses_its_own_limits_before_the_first_effect() {
    let mut s = single_turn_form();
    let owner = UnitId(0);
    let entity = UnitId(2);
    for (id, initial) in [(owner, 9.), (entity, 0.)] {
        s.mechanics
            .dynamic_values
            .entry(id)
            .or_default()
            .insert("charge".into(), initial);
    }
    s.mechanics
        .resource_limits
        .entry(entity)
        .or_default()
        .insert(
            "charge".into(),
            ResourceLimit {
                domain: ResourceDomain::Integer,
                minimum: 0.,
                maximum: ResourceMaximum::Fixed(4.),
            },
        );
    let rule = s.mechanics.transformations.get_mut(&owner).unwrap();
    rule.enter_effects.push(Effect::SetDynamicValue {
        key: "seen".into(),
        target: Target::SelfUnit,
        value: Resource::Target {
            target: Target::SelfUnit,
            kind: UnitResource::Variable {
                key: "charge".into(),
            },
        }
        .read(ResourceField::Amount),
    });
    for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(state(&result, entity).dynamic_values[&"seen".into()], 4.);
        assert_eq!(state(&result, owner).dynamic_values[&"charge".into()], 9.);
    }
}

#[test]
fn return_applies_the_new_ceiling_before_the_balance_in_both_orders() {
    for keys in [["charge", "cap"], ["cap", "charge"]] {
        let mut s = single_turn_form();
        let owner = UnitId(0);
        s.mechanics
            .dynamic_values
            .insert(owner, [("cap".into(), 3.), ("charge".into(), 3.)].into());
        s.mechanics
            .resource_limits
            .entry(owner)
            .or_default()
            .insert(
                "charge".into(),
                ResourceLimit {
                    domain: ResourceDomain::Integer,
                    minimum: 0.,
                    maximum: ResourceMaximum::Variable("cap".into()),
                },
            );
        let rule = s.mechanics.transformations.get_mut(&owner).unwrap();
        rule.returned_values = keys.into_iter().map(Into::into).collect();
        for (key, value) in [("charge", 9.), ("cap", 10.)] {
            rule.enter_effects.push(Effect::ChangeResource {
                resource: Resource::Target {
                    target: Target::SelfUnit,
                    kind: UnitResource::Variable { key: key.into() },
                },
                operation: ResourceOperation::Set,
                amount: Expression::Constant { value },
                on_result: vec![],
            });
        }
        for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
            let values = &state(&result, owner).dynamic_values;
            assert_eq!((values[&"charge".into()], values[&"cap".into()]), (9., 10.));
        }
    }
}

#[test]
fn resource_effect_cannot_write_the_form_clock() {
    let mut s = single_turn_form();
    let rule = s.mechanics.transformations.get_mut(&UnitId(0)).unwrap();
    rule.enter_effects.push(Effect::ChangeResource {
        resource: Resource::Target {
            target: Target::SelfUnit,
            kind: UnitResource::Variable {
                key: "remaining".into(),
            },
        },
        operation: ResourceOperation::Set,
        amount: Expression::Constant { value: 4. },
        on_result: vec![],
    });
    assert!(simulate(&s, 42).unwrap_err().contains("form countdown"));
}

#[test]
fn returning_form_clamps_only_the_owners_balance_and_keeps_the_entity_snapshot() {
    for (earned, expected) in [(12., 8.), (3., 3.), (-1., 0.)] {
        let mut s = single_turn_form();
        s.allies[0].actions[1].energy_cost = 0.;
        let mut resource = ResourceDefinition::paid(0., 8., 6.);
        resource.cost = None;
        resource.dynamic_key = Some("charge".into());
        s.mechanics.resources.insert(UnitId(0), resource);
        s.mechanics
            .dynamic_values
            .entry(UnitId(0))
            .or_default()
            .insert("charge".into(), 6.);
        let rule = s.mechanics.transformations.get_mut(&UnitId(0)).unwrap();
        rule.returned_values = vec!["charge".into(), "score".into(), "remaining".into()];
        for (key, value) in [("charge", earned), ("score", 12.), ("temporary", 4.)] {
            rule.enter_effects.push(Effect::SetDynamicValue {
                key: key.into(),
                value: Expression::Constant { value },
                target: Target::SelfUnit,
            });
        }
        for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
            let owner = state(&result, UnitId(0));
            assert_eq!(owner.ultimate_resource, Some(expected));
            assert_eq!(owner.dynamic_values[&"charge".into()], expected);
            assert_eq!(owner.dynamic_values[&"score".into()], 12.);
            assert_eq!(owner.dynamic_values[&"remaining".into()], 0.);
            assert!(!owner.dynamic_values.contains_key(&"temporary".into()));
            let form = state(&result, UnitId(2));
            assert_eq!(form.dynamic_values[&"charge".into()], earned);
            assert_eq!(form.dynamic_values[&"temporary".into()], 4.);
        }
    }
}

fn form_timer(key: &str) -> Effect {
    Effect::SetTimer {
        key: key.into(),
        speed: 100.,
        remaining_av: Expression::Constant { value: 30. },
    }
}

#[test]
fn returning_form_cannot_overwrite_the_owners_active_timer() {
    let mut s = single_turn_form();
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        form_timer("clock"),
    ));
    let rule = s.mechanics.transformations.get_mut(&UnitId(0)).unwrap();
    rule.returned_values = vec!["clock".into()];
    rule.enter_effects.push(Effect::SetDynamicValue {
        key: "clock".into(),
        value: Expression::Constant { value: 9. },
        target: Target::SelfUnit,
    });
    assert!(simulate(&s, 42).unwrap_err().contains("use SetTimer"));
}

#[test]
fn setting_or_cancelling_a_timer_cannot_claim_the_live_form_clock() {
    for value in [0., 30.] {
        let mut s = single_turn_form();
        let form = s.mechanics.transformations.get_mut(&UnitId(0)).unwrap();
        form.enter_effects.push(Effect::SetTimer {
            key: form.remaining_resource.clone(),
            speed: 100.,
            remaining_av: Expression::Constant { value },
        });
        assert_eq!(
            simulate(&s, 42).unwrap_err(),
            "cannot use SetTimer to change active form countdown"
        );
    }
}

#[test]
fn form_turn_cannot_decrement_an_active_timer() {
    let mut s = single_turn_form();
    let rule = s.mechanics.transformations.get_mut(&UnitId(0)).unwrap();
    rule.enter_effects.push(form_timer("remaining"));
    assert!(simulate(&s, 42).unwrap_err().contains("use SetTimer"));
}

#[test]
fn form_renewal_cannot_reset_a_timer_started_by_the_finisher() {
    let mut s = single_turn_form();
    let rule = s.mechanics.transformations.get_mut(&UnitId(0)).unwrap();
    rule.entity_actions[1].effects = vec![form_timer("remaining")];
    rule.renew_after_finisher = Some(Condition::NoReadyEnemy);
    assert!(simulate(&s, 42).unwrap_err().contains("use SetTimer"));
}

#[test]
fn a_form_turn_expiring_during_its_opening_still_dispatches_its_end() {
    for turns in [1, 2] {
        let s = form_at_deadline(turns);
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!(
                (r.termination, r.actions),
                (Termination::AvBudgetExhausted, 1)
            );
            close(r.penalty_av, 50.);
            close(state(&r, UnitId(1)).hp, 990.);
        }
    }
}

#[test]
fn an_expired_form_turn_never_resumes_its_choice_in_the_next_cycle() {
    for turns in [1, 2] {
        let mut s = form_at_deadline(turns);
        s.max_av = 51.;
        s.mechanics.cycles = vec![50., 1.];
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!(r.cycle, 2);
            if turns == 1 {
                // 本来最后一击应当在首轮执行，第二轮有额度才能补上。
                assert_eq!((r.outcome, r.actions), (Outcome::Victory, 2));
            } else {
                assert_eq!(
                    (r.termination, r.actions),
                    (Termination::AvBudgetExhausted, 1)
                );
                close(state(&r, UnitId(1)).hp, 990.);
            }
        }
    }
}

fn freshly_ready_after_decline(event: BattleEvent) -> Scenario {
    let mut s = duel();
    s.max_av = 100.;
    s.mechanics.unit_before_cycle = true;
    s.allies[0].actions[0].energy_gain = 100.;
    let ult = Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("win", vec![damage(1000., Target::AllEnemies)])
    };
    s.allies[0].actions.push(ult.clone());
    let mut support = unit(UnitId(1), 1.);
    support.actions.push(ult);
    s.allies.push(support);
    crate::common::number_enemies(&mut s);
    if event == BattleEvent::ExtraTurnEnd {
        s.allies[0].actions[0].energy_gain = 0.;
        s.allies[0].actions.push(Action {
            energy_gain: 100.,
            ..action("prepare", vec![])
        });
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::TurnEnd,
            extra(Some("prepare")),
        ));
    }
    s.mechanics
        .triggers
        .push(hook(UnitId(1), event, energy(100.)));
    s
}

#[test]
fn declining_one_ultimate_keeps_a_new_automatic_ultimate_at_the_deadline() {
    for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
        let mut s = freshly_ready_after_decline(event);
        s.mechanics.automatic_allies.insert(UnitId(1));
        let mut session = BattleSession::new(&s, 42).unwrap();
        decline_ready_ultimate(&mut session);
        let BattleStep::Finished(r) = session.advance().unwrap() else {
            panic!("asked again for the declined ultimate")
        };
        assert_eq!(r.outcome, Outcome::Victory);
        close(state(r, UnitId(0)).energy, 100.);
        close(state(r, UnitId(1)).energy, 0.);
    }
}

#[test]
fn only_a_newly_ready_manual_ultimate_reopens_the_answered_window() {
    for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
        let s = freshly_ready_after_decline(event);
        let mut session = BattleSession::new(&s, 42).unwrap();
        decline_ready_ultimate(&mut session);
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missed the new ultimate")
        };
        assert_eq!(d.point, DecisionPoint::Insert);
        assert_eq!(d.legal.len(), 1);
        assert_eq!(d.legal[0].actor, 1);
        let id = d.id;
        session.submit(id, None).unwrap();
        let BattleStep::Finished(r) = session.advance().unwrap() else {
            panic!("asked twice")
        };
        assert_eq!(r.termination, Termination::AvBudgetExhausted);
    }
}

#[test]
fn a_resuming_automatic_actor_cannot_use_a_manual_teammates_ultimate() {
    let mut s = duel();
    s.max_av = 101.;
    s.ally_skill_points.initial = 1;
    s.mechanics.automatic_allies.insert(UnitId(0));
    s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
    s.allies[0].actions = vec![Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action("skill", vec![damage(10., Target::AllEnemies)])
    }];
    let mut support = unit(UnitId(1), 1.);
    support.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        sp_gain: 1,
        ..action("refund", vec![])
    });
    s.allies.push(support);
    crate::common::number_enemies(&mut s);
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::TurnStart, extra(Some("skill"))),
        hook(UnitId(1), BattleEvent::ExtraTurnEnd, energy(100.)),
    ]);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("manual ultimate was skipped")
        };
        assert_eq!(d.point, DecisionPoint::Insert);
        if let Some(op) = d.legal.first() {
            assert_eq!(op.actor, 1);
            break (d.id, op.clone());
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    };
    let mut accepted = session.fork().unwrap();
    for (game, choice, actions, energy) in [
        (&mut session, None, 1, 100.),
        (&mut accepted, Some(op), 3, 0.),
    ] {
        game.submit(id, choice).unwrap();
        while let BattleStep::Decision(d) = game.advance().unwrap() {
            assert_eq!(d.point, DecisionPoint::Insert);
            let id = d.id;
            game.submit(id, None).unwrap();
        }
        let BattleStep::Finished(r) = game.advance().unwrap() else {
            panic!("expected finish")
        };
        assert_eq!(r.actions, actions);
        close(state(r, UnitId(1)).energy, energy);
    }
}

#[test]
fn replacing_a_phase_allows_a_new_ultimate_in_the_same_slot() {
    let mut s = duel();
    s.max_av = 100.;
    s.mechanics.unit_before_cycle = true;
    let ult = |id| Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action(id, vec![damage(100., Target::AllEnemies)])
    };
    s.waves[0][0].actions.push(ult("old"));
    s.mechanics.enemy_phases.insert(
        UnitId(1),
        vec![EnemyPhase {
            max_hp: 1000.,
            actions: Some(vec![idle(), ult("new")]),
            ..Default::default()
        }],
    );
    s.mechanics.triggers.extend([
        hook(UnitId(1), BattleEvent::ActionEnd, energy(100.)),
        hook(
            UnitId(0),
            BattleEvent::TurnEnd,
            damage(1000., Target::AllEnemies),
        ),
    ]);
    let mut session = BattleSession::new(&s, 42).unwrap();
    decline_ready_ultimate(&mut session);
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("missing replacement ultimate")
    };
    assert_eq!(d.point, DecisionPoint::Insert);
    assert_eq!(d.legal.len(), 1);
    let (id, op) = (d.id, d.legal[0].clone());
    session.submit(id, Some(op)).unwrap();
    let BattleStep::Finished(r) = session.advance().unwrap() else {
        panic!("expected finish")
    };
    close(state(r, UnitId(0)).hp, 900.);
}

#[test]
fn a_modifier_on_the_enemy_can_clear_its_absent_casters_own_status() {
    use battle_core::modifiers::{ModifierDefinition, StackMode};
    for remove in [false, true] {
        let mut s = single_turn_form();
        let owner = UnitId(0);
        let form = s.mechanics.transformations.get_mut(&owner).unwrap();
        form.entity_actions[0].effects = vec![damage(10., Target::AllEnemies)];
        form.entity_actions[1].effects = vec![damage(10., Target::AllEnemies)];
        for key in ["watch", "temporary"] {
            s.mechanics.modifier_definitions.insert(
                key.into(),
                ModifierDefinition {
                    properties: vec![],
                    max_stacks: 1,
                    stack_mode: StackMode::ReplaceBySource,
                    lifetime: None,
                },
            );
        }
        let add = |key: &str, target| Effect::AddModifier {
            id: key.into(),
            stacks: Expression::Constant { value: 1. },
            target,
        };
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![add("watch", Target::AllEnemies)],
        ));
        let mut effects = vec![add("temporary", Target::SelfUnit)];
        if remove {
            effects.push(Effect::RemoveModifier {
                id: "temporary".into(),
                from_any_source: false,
                target: Target::SelfUnit,
            });
        }
        s.mechanics.modifier_triggers.insert(
            "watch".into(),
            vec![ModifierTrigger {
                event: BattleEvent::AfterBeingAttacked,
                effects,
            }],
        );
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, owner).absent);
        assert_eq!(
            state(&r, owner)
                .modifiers
                .iter()
                .any(|m| m.id == "temporary"),
            !remove
        );
    }
}

#[test]
fn form_exit_notifies_the_returning_owner_after_writing_back_values() {
    let mut s = single_turn_form();
    let owner = UnitId(0);
    s.mechanics
        .dynamic_values
        .entry(owner)
        .or_default()
        .insert("stored".into(), 1.);
    let form = s.mechanics.transformations.get_mut(&owner).unwrap();
    form.returned_values = vec!["stored".into()];
    form.enter_effects.push(Effect::SetDynamicValue {
        target: Target::SelfUnit,
        key: "stored".into(),
        value: Expression::Constant { value: 7. },
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        action: Some("exit".into()),
        ..Trigger::new(
            owner,
            BattleEvent::FormExit,
            vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: Expression::Variable {
                    key: "stored".into(),
                },
            }],
        )
    });
    for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
        let returned = state(&result, owner);
        assert!(!returned.absent);
        close(returned.dynamic_values[&"stored".into()], 7.);
        close(returned.energy, 7.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn wave_cancels_registered_ultimate_but_phase_preserves_it() {
    for phase in [false, true] {
        let mut allies = vec![unit(UnitId(0), 100.), unit(UnitId(1), 90.)];
        for (a, name) in allies.iter_mut().zip(["first", "second"]) {
            a.initial_energy = 100.;
            let mut ult = action(name, vec![damage(1200., Target::AllEnemies)]);
            ult.kind = ActionKind::Ultimate;
            ult.energy_cost = 100.;
            a.actions.push(ult);
        }
        let mut s = scenario(allies, vec![vec![unit(UnitId(2), 1.)]]);
        if phase {
            s.mechanics.enemy_phases.insert(
                UnitId(2),
                vec![EnemyPhase {
                    max_hp: 5000.,
                    ..Default::default()
                }],
            );
        } else {
            s.waves.push(vec![unit(UnitId(3), 1.)]);
        }
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        for actor in [0, 1] {
            let BattleStep::Decision(d) = session.advance().unwrap() else {
                panic!()
            };
            let d = d.clone();
            assert_eq!(d.point, DecisionPoint::Insert);
            assert_eq!(d.legal.len(), 2 - actor);
            assert!(session
                .interval_events()
                .unwrap()
                .iter()
                .all(|e| e.kind != "action"));
            let op = d.legal.iter().find(|o| o.actor == actor).unwrap().clone();
            session.submit(d.id, Some(op)).unwrap();
        }
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!()
        };
        let d = d.clone();
        let second = d
            .observation
            .units
            .iter()
            .find(|u| u.id == UnitId(1))
            .unwrap();
        let actions: Vec<_> = session
            .interval_events()
            .unwrap()
            .iter()
            .filter(|e| e.kind == "action")
            .filter_map(|e| e.action.as_deref())
            .collect();
        if phase {
            assert_eq!(actions, ["first", "second"]);
            close(second.energy, 0.);
        } else {
            assert_eq!(actions, ["first"]);
            close(second.energy, 100.);
            assert_eq!(d.point, DecisionPoint::Insert);
            assert!(d.legal.iter().any(|o| o.actor == 1));
        }
    }
}
