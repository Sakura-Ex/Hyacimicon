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
    let s = scenario(vec![unit("hero", 100.)], vec![]);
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
    let mut s = scenario(vec![unit("hero", 100.)], vec![vec![unit("first", 1.)]]);
    s.mechanics.queue_capacity = Some(0);
    assert!(BattleSession::new(&s, 42).is_err());
    s.mechanics.queue_capacity = Some(usize::MAX);
    assert!(BattleSession::new(&s, 42).is_err());
    s.mechanics.queue_capacity = Some(2);
    let queue = simulate(&s, 42).unwrap().queue.unwrap();
    assert_eq!(queue.active_slots, [Some("first".into()), None]);
    s.waves.push(vec![unit("second", 1.)]);
    assert!(BattleSession::new(&s, 42).is_err());
}

#[test]
fn later_enemies_honor_inactive_turns_in_waves_and_queue() {
    for queue in [false, true] {
        let mut hero = unit("hero", 100.);
        hero.actions = vec![action("sweep", vec![damage(1500., Target::AllEnemies)])];
        let first = unit("first", 1.);
        let mut reserve = unit("reserve", 200.);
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
        s.mechanics.inactive_turns.insert("reserve".into());
        let result = simulate(&s, 42).unwrap();
        assert_eq!((result.outcome, result.actions), (Outcome::Victory, 2));
        close(result.elapsed_av, 200.);
    }
}

#[test]
fn emergency_requeue_cannot_evade_the_runtime_budget() {
    let request = Effect::Request {
        kind: RequestKind::EmergencyHeal,
        action: Some("rescue".into()),
        target: Target::SelfUnit,
    };
    let mut hero = unit("hero", 100.);
    hero.actions = vec![
        action("start", vec![request.clone()]),
        Action {
            kind: ActionKind::FollowUp,
            ..action("rescue", vec![request])
        },
    ];
    let mut s = scenario(vec![hero], vec![vec![unit("enemy", 1.)]]);
    s.max_actions = 2;
    // 即使保护失效，也让这条回归能自行结束。
    let mut remaining = 20_000;
    let error = simulate_cancellable(&s, 42, &mut || {
        remaining -= 1;
        remaining == 0
    })
    .unwrap_err();
    assert!(error.contains("request budget"), "{error}");
    assert!(remaining > 0);
    s.allies[0].actions[1].effects = vec![Effect::Energy {
        amount: 3.,
        target: Target::SelfUnit,
    }];
    let result = simulate(&s, 42).unwrap();
    assert_eq!(result.actions, 2);
    close(state(&result, "hero").energy, 3.);
}

#[test]
fn unaffordable_turns_end_in_both_manual_and_automatic_sessions() {
    let mut hero = unit("hero", 100.);
    hero.actions = vec![Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action("skill", vec![damage(100., Target::AbilityTarget)])
    }];
    let mut s = scenario(vec![hero], vec![vec![unit("enemy", 1.)]]);
    s.ally_skill_points.initial = 1;
    s.max_av = 320.;
    s.mechanics.inactive_turns.insert("enemy".into());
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
        close(state(&result, "enemy").hp, 900.);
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
    let mut hero = unit("hero", 100.);
    hero.actions = vec![action("strike", vec![damage(1500., Target::AbilityTarget)])];
    let mut s = scenario(vec![hero], vec![vec![unit("boss", 1.)]]);
    s.mechanics
        .resources
        .insert("boss".into(), ResourceDefinition::paid(2., 2., 2.));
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
        .insert("boss".into(), vec![phase.clone()]);
    let result = simulate(&s, 42).unwrap();
    assert_eq!((result.actions, result.outcome), (2, Outcome::Defeat));
    assert_eq!(state(&result, "boss").phase, 2);
    phase.actions.as_mut().unwrap()[1].energy_cost = 1.;
    s.mechanics.enemy_phases.insert("boss".into(), vec![phase]);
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
        let mut hero = unit("hero", 100.);
        hero.actions = vec![action("hit", vec![effect])];
        let mut s = scenario(
            vec![hero],
            vec![vec![unit("first", 1.), unit("second", 1.)]],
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
                ["first", "second"]
            );
            battle.submit_targeted(id, op, "second").unwrap();
        }
        let result = battle.into_result().unwrap();
        close(state(&result, "first").hp, 1000.);
        close(state(&result, "second").hp, hp);
    }
}
