//! 开始与结束监听返回后，按当前战场决定能否继续原回合。
use super::*;

fn recovery(effect: Effect) -> Scenario {
    let mut s = duel();
    s.max_av = 130.;
    s.allies[0].stats.speed = 1.;
    s.waves[0][0].stats.speed = 100.;
    let enemy = UnitId(1);
    s.mechanics.toughness_recovery.insert(enemy);
    s.mechanics.max_toughness.insert(enemy, 90.);
    s.mechanics.toughness.insert(enemy, 0.);
    s.mechanics.triggers.extend([
        hook(enemy, BattleEvent::ToughnessRecovered, effect),
        hook(enemy, BattleEvent::TurnEnd, energy(7.)),
    ]);
    s
}

#[test]
fn recovery_suspension_closes_the_turn_before_selection() {
    let s = recovery(Effect::SuspendEnemyActions { duration_av: 50. });
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(
            (r.termination, r.actions),
            (Termination::AvBudgetExhausted, 0)
        );
        close(state(&r, UnitId(1)).toughness, 90.);
        close(state(&r, UnitId(1)).energy, 7.);
        close(r.elapsed_av, 130.);
    }
}

#[test]
fn recovery_penalty_checks_priority_before_opening_a_choice() {
    for first in [false, true] {
        let mut s = recovery(damage(1000., Target::AllEnemies));
        s.mechanics.unit_before_cycle = first;
        s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 30.,
        });
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!(r.termination, Termination::AvBudgetExhausted);
            assert_eq!(r.actions, u32::from(first));
            close(r.penalty_av, 30.);
            close(state(&r, UnitId(1)).energy, 7.);
        }
    }
}

#[test]
fn form_opening_victory_precedes_both_selection_and_finisher() {
    for turns in [1, 2] {
        let mut s = form_at_deadline(turns);
        s.waves[0][0].revival = None;
        s.mechanics
            .transformations
            .get_mut(&UnitId(0))
            .unwrap()
            .end_effects
            .push(damage(1000., Target::SelfUnit));
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
        }
    }
}

#[test]
fn a_new_life_does_not_inherit_a_continuation() {
    for inserted in [false, true] {
        let mut s = duel();
        s.max_av = if inserted { 50. } else { 150. };
        s.max_actions = 2;
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 0.,
        });
        s.allies[0].actions = vec![action(
            "again",
            vec![Effect::ContinueTurn, damage(1000., Target::SelfUnit)],
        )];
        let end = if inserted {
            s.mechanics
                .triggers
                .push(hook(UnitId(0), BattleEvent::BattleStart, extra(None)));
            BattleEvent::ExtraTurnEnd
        } else {
            BattleEvent::TurnEnd
        };
        s.mechanics.triggers.push(hook(UnitId(0), end, energy(7.)));
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!(
                (r.termination, r.actions),
                (Termination::AvBudgetExhausted, 1)
            );
            close(state(&r, UnitId(0)).hp, 1000.);
            close(state(&r, UnitId(0)).energy, 7.);
        }
    }
}

#[test]
fn an_ultimate_cannot_return_the_interrupted_choice_to_a_revived_actor() {
    let mut s = duel();
    s.max_av = 150.;
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 0.,
    });
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("reset", vec![damage(1000., Target::SelfUnit)])
    });
    s.mechanics.triggers.extend([
        hook(
            UnitId(0),
            BattleEvent::TurnStart,
            Effect::Request {
                kind: RequestKind::FreeUltimate,
                action: Some("reset".into()),
                target: Target::SelfUnit,
            },
        ),
        hook(UnitId(0), BattleEvent::TurnEnd, energy(7.)),
    ]);
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(r.actions, 1);
        assert_eq!(state(&r, UnitId(0)).revivals_left, 0);
        close(state(&r, UnitId(0)).energy, 7.);
    }
}

#[test]
fn only_cycle_start_reopens_registration_after_an_idle_countdown() {
    for first in [false, true] {
        let mut s = ready_after_extra_turn();
        s.max_av = 60.;
        s.mechanics.cycles = vec![30., 30.];
        s.mechanics.unit_before_cycle = first;
        s.allies[0].initial_energy = 100.;
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        for cycle in 1..=2 {
            let BattleStep::Decision(d) = player.advance().unwrap() else {
                panic!("missing cycle start");
            };
            assert_eq!(
                (d.point, d.observation.cycle),
                (DecisionPoint::Insert, cycle)
            );
            close(d.observation.now, 30. * (cycle - 1) as f64);
            assert_eq!(d.legal.len(), 1);
            let id = d.id;
            player.submit(id, None).unwrap();
        }
        let BattleStep::Finished(r) = player.advance().unwrap() else {
            panic!("reopened the final decline");
        };
        assert_eq!(
            (r.termination, r.actions),
            (Termination::AvBudgetExhausted, 0)
        );
    }
}

#[test]
fn a_lost_scheduled_source_cannot_reopen_registration() {
    let mut s = ready_after_extra_turn();
    s.max_av = 60.;
    s.allies[0].initial_energy = 100.;
    s.allies.push(unit(UnitId(1), 1.));
    number_enemies(&mut s);
    s.mechanics.scheduled_events.push(ScheduledEvent {
        id: "signal".into(),
        speed: 200.,
        enemy: false,
        effects: vec![damage(100., Target::AllEnemies)],
    });
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![
            Effect::ScheduleEvent {
                id: "signal".into(),
                delay: Some(1.),
            },
            Effect::ForceDefeatSelf,
        ],
    ));
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    decline_ready_ultimate(&mut player);
    let BattleStep::Finished(r) = player.advance().unwrap() else {
        panic!("lost source reopened registration")
    };
    assert_eq!(r.actions, 0);
    close(state(r, UnitId(2)).hp, 1000.);
    close(r.elapsed_av, 60.);
}

#[test]
fn registering_a_new_ultimate_keeps_the_previous_decline() {
    for max_av in [100., 150.] {
        let mut s = freshly_ready_after_decline(BattleEvent::TurnEnd);
        s.max_av = max_av;
        s.mechanics
            .action_input_permissions
            .entry(UnitId(1))
            .or_default()
            .insert("win".into(), InputPermission::Exclusive);
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        decline_ready_ultimate(&mut player);
        let BattleStep::Decision(d) = player.advance().unwrap() else {
            panic!("missing new ultimate");
        };
        assert_eq!(
            (d.point, d.legal.len(), d.legal[0].actor),
            (DecisionPoint::Insert, 1, 1)
        );
        let (id, op) = (d.id, d.legal[0].clone());
        player.submit(id, Some(op)).unwrap();
        let BattleStep::Finished(r) = player.advance().unwrap() else {
            panic!("reopened the declined ultimate")
        };
        assert_eq!(r.outcome, Outcome::Victory);
        close(state(r, UnitId(0)).energy, 100.);
    }
}

#[test]
fn outer_continuation_cannot_bypass_a_queued_turn_during_closing() {
    for resume in [false, true] {
        let mut s = ready_after_extra_turn();
        s.waves[0][0].initial_hp = 100.;
        s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
        s.allies[0].actions[0].effects.push(extra(Some("prepare")));
        if resume {
            s.allies[0].actions[0].effects.push(Effect::ContinueTurn);
        }
        s.allies[0].actions[1].effects.push(Effect::Request {
            kind: RequestKind::ExtraTurn,
            target: Target::EnemyLowestHp,
            action: None,
        });
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::ExtraTurnEnd,
            damage(1000., Target::SelfUnit),
        ));
        for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
            assert_eq!(
                (r.outcome, r.actions),
                (Outcome::Defeat, 2),
                "resume={resume}"
            );
        }
    }
}

#[test]
fn an_opening_recharge_can_fund_the_same_extra_turn() {
    let mut s = ready_after_extra_turn();
    s.max_av = 40.;
    s.allies[0].actions = vec![
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action("strike", vec![damage(1000., Target::AllEnemies)])
        },
        Action {
            sp_gain: 1,
            effects: vec![],
            ..s.allies[0].actions[2].clone()
        },
    ];
    s.mechanics.triggers.extend([
        hook(UnitId(0), BattleEvent::BattleStart, extra(None)),
        hook(UnitId(0), BattleEvent::ExtraTurnStart, energy(100.)),
        hook(
            UnitId(0),
            BattleEvent::ExtraTurnEnd,
            damage(1000., Target::SelfUnit),
        ),
    ]);
    for r in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(
            (r.outcome, r.actions, r.ally_skill_points),
            (Outcome::Victory, 2, 0)
        );
    }
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    decline_ready_ultimate(&mut player);
    let BattleStep::Finished(r) = player.advance().unwrap() else {
        panic!("repeated a declined recharge")
    };
    assert_eq!((r.outcome, r.actions), (Outcome::Defeat, 0));
}
