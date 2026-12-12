//! 合成场景验证枷锁灵柩的时间、次数与排队顺序。
mod common;
use battle_core::{
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use common::*;

fn opening(owner: &str, effects: Vec<Effect>) -> Trigger {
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
fn locked(stars: u8) -> Scenario {
    let mut s = scenario(vec![unit("hero", 1.0)], vec![vec![unit("enemy", 1.0)]]);
    s.max_av = 60.0;
    s.mechanics
        .triggers
        .push(opening("hero", vec![Effect::ShackleCoffin { stars }]));
    s
}

#[test]
fn time_buffer_precedes_the_cycle_while_allies_keep_moving() {
    let mut s = locked(1);
    s.allies[0].stats.speed = 1000.0;
    s.waves[0][0].stats.speed = 500.0;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut turns = vec![];
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let o = &d.observation;
        if d.point == DecisionPoint::NormalTurn {
            let actor = &o.units[d.legal[0].actor].id;
            turns.push((actor.clone(), o.now));
            if o.now == 10.0 {
                close(o.shackle_coffin.remaining_av, 15.0);
                close(o.cycle_remaining_av, 60.0);
                close(o.remaining_av, 60.0);
                let enemy = o.axis.iter().find(|a| a.id == "enemy").unwrap();
                close(enemy.remaining_distance, 10000.0);
                close(enemy.waiting_av, 35.0);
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
    assert_eq!(turns[0], ("hero".into(), 10.0));
    assert_eq!(turns[4], ("enemy".into(), 45.0));
    close(result.elapsed_av, 85.0);
    close(result.shackle_coffin.remaining_av, 0.0);
}

#[test]
fn repeated_casts_during_lock_do_not_refresh_or_spend_an_activation() {
    for (stars, uses, elapsed) in [(1, 2, 110.0), (2, 3, 135.0), (3, 1, 1059.0)] {
        let mut s = locked(stars);
        s.allies[0].stats.speed = 1000.0;
        s.allies[0].actions = vec![action("repeat", vec![Effect::ShackleCoffin { stars }])];
        let result = simulate(&s, 42).unwrap();
        assert_eq!(result.shackle_coffin.activations, uses);
        close(result.elapsed_av, elapsed);
    }
    assert!(simulate(&locked(4), 42).is_err());
}

#[test]
fn penalty_spends_only_the_current_budget_and_preserves_the_lock() {
    let mut s = locked(1);
    s.mechanics.cycles = vec![20.0, 40.0];
    s.allies[0].stats.speed = 1000.0;
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 50.0,
    });
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::TurnStart,
        ..opening("hero", vec![damage(1000.0, Target::AllEnemies)])
    });
    let result = simulate(&s, 42).unwrap();
    close(result.penalty_av, 20.0);
    close(result.elapsed_av, 65.0);
    assert_eq!(result.cycle, 2);
}

#[test]
fn queued_enemy_turn_waits_but_a_follow_up_can_react() {
    let mut s = locked(1);
    let enemy = &mut s.waves[0][0];
    enemy.actions = vec![
        action("strike", vec![damage(50.0, Target::AllEnemies)]),
        Action {
            kind: ActionKind::FollowUp,
            ..action("follow", vec![damage(10.0, Target::AllEnemies)])
        },
    ];
    s.mechanics.triggers.push(opening(
        "enemy",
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
    s.max_actions = 1;
    let first = simulate(&s, 42).unwrap();
    close(first.elapsed_av, 0.0);
    close(state(&first, "hero").hp, 990.0);
    s.max_actions = 2;
    let second = simulate(&s, 42).unwrap();
    close(second.elapsed_av, 25.0);
    close(state(&second, "hero").hp, 940.0);
}

#[test]
fn ultimate_locks_enemy_and_countdown_but_not_the_summon() {
    let mut s = locked(1);
    s.mechanics.triggers.clear();
    let hero = &mut s.allies[0];
    hero.initial_energy = 20.0;
    hero.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 20.0,
        ..action("punishment", vec![Effect::ShackleCoffin { stars: 1 }])
    });
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: "hero".into(),
        stats: unit("axis", 500.0).stats,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("follow", vec![damage(50.0, Target::AllEnemies)])
        },
    });
    s.waves[0][0].stats.speed = 1000.0;
    s.max_actions = 2;
    let result = simulate(&s, 42).unwrap();
    close(result.elapsed_av, 20.0);
    close(result.shackle_coffin.remaining_av, 5.0);
    close(result.cycle_remaining_av, 60.0);
    close(state(&result, "enemy").hp, 950.0);
    close(state(&result, "hero").energy, 0.0);
}

#[test]
fn an_enemy_ultimate_is_available_only_after_unlock() {
    let mut s = locked(1);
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
