//! 合成场景验证敌方行动轴暂停、倒计时与排队顺序。
use crate::common;
use battle_core::{
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use common::*;

fn opening(owner: UnitId, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects,
        expires_on: None,
        duration: 0,
    }
}
fn locked(duration_av: f64) -> Scenario {
    let mut s = scenario(vec![unit(UnitId(0), 1.0)], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_av = 60.0;
    s.mechanics.triggers.push(opening(
        UnitId(0),
        vec![
            Effect::SuspendEnemyActions { duration_av },
            Effect::SuspendCycleCountdown { duration_av },
        ],
    ));
    s
}

#[test]
fn time_buffer_precedes_the_cycle_while_allies_keep_moving() {
    let mut s = locked(25.);
    s.mechanics.currency_wars_revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 25.,
    });
    s.allies[0].stats.speed = 1000.0;
    s.waves[0][0].stats.speed = 500.0;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut turns = vec![];
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let o = &d.observation;
        if d.point == DecisionPoint::NormalTurn {
            let actor = &o.units[d.legal[0].actor].id;
            turns.push((*actor, o.now));
            if o.now == 10.0 {
                close(o.enemy_timeline_suspension.remaining_av, 15.0);
                close(o.cycle_remaining_av, 60.0);
                close(o.remaining_av, 60.0);
                let enemy = o
                    .axis
                    .iter()
                    .find(|a| a.id == EventId::Unit(UnitId(1)))
                    .unwrap();
                close(enemy.remaining_distance, 10000.0);
                close(enemy.waiting_av.unwrap(), 35.0);
                let clock = o
                    .axis
                    .iter()
                    .find(|a| a.id == EventId::Axis("$countdown".into()))
                    .unwrap();
                close(clock.remaining_distance, 60.);
                close(clock.waiting_av.unwrap(), 75.);
            }
            if o.now == 30.0 {
                close(o.cycle_remaining_av, 55.0);
            }
        }
        let id = d.id;
        let choice = d.legal.first().cloned();
        session.submit(id, choice).unwrap();
    }
    let result = session.into_result().unwrap();
    assert_eq!(turns[0], (UnitId(0), 10.0));
    assert_eq!(turns[4], (UnitId(1), 45.0));
    close(result.elapsed_av, 85.0);
    close(result.enemy_timeline_suspension.remaining_av, 0.0);
}

#[test]
fn enemy_actions_and_cycle_can_pause_independently() {
    for (enemy, cycle) in [(25., 0.), (0., 15.), (25., 15.), (15., 25.)] {
        let mut s = locked(1.);
        let effects = &mut s.mechanics.triggers[0].effects;
        effects.clear();
        if enemy > 0. {
            effects.push(Effect::SuspendEnemyActions { duration_av: enemy });
        }
        if cycle > 0. {
            effects.push(Effect::SuspendCycleCountdown { duration_av: cycle });
        }
        s.waves[0][0].stats.speed = 500.;
        let result = simulate(&s, 42).unwrap();
        close(result.elapsed_av, 60. + cycle);
        // 敌人每 20 AV 行动，轮次优先时截止点上的动作留到下一轮。
        let turns = ((60. + cycle - enemy) / 20.).ceil() - 1.;
        close(f64::from(result.actions), turns);
    }
}

#[test]
fn resuming_only_the_cycle_preserves_a_declined_insert() {
    let mut s = locked(15.);
    s.mechanics.triggers[0].effects = vec![Effect::SuspendCycleCountdown { duration_av: 15. }];
    s.allies[0].stats.speed = 200.;
    s.allies[0].initial_energy = 20.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 20.,
        ..action("ready", vec![damage(10., Target::AllEnemies)])
    });
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(first) = session.advance().unwrap() else {
        panic!()
    };
    assert_eq!(first.point, DecisionPoint::Insert);
    assert!(!first.legal.is_empty());
    close(first.observation.cycle_suspension.remaining_av, 15.);
    close(first.observation.enemy_timeline_suspension.remaining_av, 0.);
    assert!(first
        .observation
        .axis
        .iter()
        .all(|a| a.id != EventId::Axis("$countdown".into())));
    let id = first.id;
    session.submit(id, None).unwrap();
    let BattleStep::Decision(next) = session.advance().unwrap() else {
        panic!()
    };
    close(next.observation.now, 50.);
    assert_eq!(next.point, DecisionPoint::NormalTurn);
}

#[test]
fn arbitrary_duration_is_validated_and_overlapping_locks_do_not_refresh() {
    for duration in [0., -1., f64::INFINITY, f64::NAN] {
        assert!(simulate(&locked(duration), 42).is_err());
    }
    let mut s = locked(17.5);
    s.mechanics.triggers.push(opening(
        UnitId(0),
        vec![
            Effect::SuspendEnemyActions { duration_av: 100. },
            Effect::SuspendCycleCountdown { duration_av: 100. },
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 77.5);
    assert!(state(&r, UnitId(0)).dynamic_values.is_empty());
}
#[test]
fn penalty_spends_only_the_current_budget_and_preserves_the_lock() {
    let mut s = locked(25.);
    s.mechanics.cycles = vec![20.0, 40.0];
    s.allies[0].stats.speed = 1000.0;
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 50.0,
    });
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::TurnStart,
        ..opening(UnitId(0), vec![damage(1000.0, Target::AllEnemies)])
    });
    let result = simulate(&s, 42).unwrap();
    // 10 行动值时的回合开始监听耗尽第一轮。倒计时优先，首个动作在第二轮施放。
    assert_eq!(result.actions, 5);
    close(result.penalty_av, 20.0);
    close(result.elapsed_av, 65.0);
    assert_eq!(result.cycle, 2);

    // 同刻行动优先时仍可选招。轮次已经归零，余下暂停时间留给下一轮。
    s.mechanics.unit_before_cycle = true;
    let mut session = BattleSession::new(&s, 42).unwrap();
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing deadline decision")
        };
        let o = &d.observation;
        if o.cycle_remaining_av == 0. {
            close(o.now, 10.);
            close(o.enemy_timeline_suspension.remaining_av, 15.);
            let clock = o
                .axis
                .iter()
                .find(|a| a.id == EventId::Axis("$countdown".into()))
                .unwrap();
            close(clock.remaining_distance, 0.);
            close(clock.waiting_av.unwrap(), 0.);
            break;
        }
        let id = d.id;
        let choice = d.legal.first().cloned();
        session.submit(id, choice).unwrap();
    }
}

#[test]
fn queued_enemy_turn_waits_but_a_locked_follow_up_is_lost() {
    let mut s = locked(25.);
    let enemy = &mut s.waves[0][0];
    enemy.actions = vec![
        action("strike", vec![damage(50.0, Target::AllEnemies)]),
        Action {
            kind: ActionKind::FollowUp,
            ..action("follow", vec![damage(10.0, Target::AllEnemies)])
        },
    ];
    s.mechanics.triggers.push(opening(
        UnitId(1),
        vec![
            Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: Target::SelfUnit,
            },
            Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("follow".into()),
                target: Target::SelfUnit,
            },
        ],
    ));
    let result = simulate(&s, 42).unwrap();
    assert_eq!(result.actions, 1);
    close(result.elapsed_av, 85.0);
    close(state(&result, UnitId(0)).hp, 950.0);
    s.max_actions = 1;
    close(simulate(&s, 42).unwrap().elapsed_av, 25.0);
}

#[test]
fn ultimate_locks_enemy_and_countdown_but_not_the_summon() {
    let mut s = locked(25.);
    s.mechanics.triggers.clear();
    let hero = &mut s.allies[0];
    hero.initial_energy = 20.0;
    hero.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 20.0,
        ..action(
            "punishment",
            vec![
                Effect::SuspendEnemyActions { duration_av: 25. },
                Effect::SuspendCycleCountdown { duration_av: 25. },
            ],
        )
    });
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: UnitId(0),
        speed: 500.0,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("follow", vec![damage(50.0, Target::AllEnemies)])
        },
    });
    s.waves[0][0].stats.speed = 1000.0;
    s.max_actions = 2;
    let result = simulate(&s, 42).unwrap();
    close(result.elapsed_av, 20.0);
    close(result.enemy_timeline_suspension.remaining_av, 5.0);
    close(result.cycle_remaining_av, 60.0);
    close(state(&result, UnitId(1)).hp, 950.0);
    close(state(&result, UnitId(0)).energy, 0.0);
}

#[test]
fn an_enemy_ultimate_is_available_only_after_unlock() {
    let mut s = locked(25.);
    let enemy = &mut s.waves[0][0];
    enemy.initial_energy = 20.0;
    enemy.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 20.0,
        ..action("ult", vec![damage(1000.0, Target::AllEnemies)])
    });
    let result = simulate(&s, 42).unwrap();
    assert_eq!(result.outcome, Outcome::Defeat);
    close(result.elapsed_av, 25.0);
}
