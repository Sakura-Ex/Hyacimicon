//! Regression checks for a one-shot source outside the combatant roster.
use crate::common;

use battle_core::{
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use common::{action, close, damage, scenario, state, unit};

const TRAIN: &str = "62603";

fn with_train(allies: Vec<Unit>, waves: Vec<Vec<Unit>>) -> Scenario {
    let mut input = scenario(allies, waves);
    let mut strike = action(
        "train",
        [15.0, 15.0, 15.0, 15.0, 15.0, 25.0]
            .into_iter()
            .map(|amount| damage(amount, Target::AllEnemies))
            .collect(),
    );
    strike.kind = ActionKind::FollowUp;
    input.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: TRAIN.into(),
        stats: unit(UnitId(0), 999.0).stats,
        action: strike,
    });
    input
}

fn start_effect(owner: UnitId, effect: Effect) -> Trigger {
    Trigger {
        owner: owner.into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![effect],
    }
}

#[test]
fn opening_actions_reject_the_same_conflicting_centers_as_unit_actions() {
    let mut s = with_train(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    let effects = vec![
        common::area_energy(TargetPattern::Single, TargetSide::Friendly, 4.),
        common::area_energy(TargetPattern::Blast, TargetSide::Opposing, 4.),
    ];
    s.allies[0].actions = vec![action("mixed", effects.clone())];
    common::assert_conflicting_centers(&s, "mixed");

    s.allies[0].actions = vec![common::idle()];
    s.mechanics
        .opening_battle_event
        .as_mut()
        .unwrap()
        .action
        .effects = effects;
    common::assert_conflicting_centers(&s, "train");
}

#[test]
fn opening_event_is_one_action_outside_the_axis_and_direct_ally_factor() {
    let mut ally = unit(UnitId(0), 200.0);
    ally.actions = vec![action("basic", vec![damage(40.0, Target::EnemyLowestHp)])];
    let mut input = with_train(
        vec![ally],
        vec![vec![
            unit(UnitId(1), 100.0),
            unit(UnitId(2), 99.0),
            unit(UnitId(3), 98.0),
        ]],
    );
    input.max_actions = 1;
    input.mechanics.ally_damage_factor = 0.25;
    let gain = |amount| Effect::Energy {
        amount,
        target: Target::SelfUnit,
    };
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::Hit,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::HitAttackType {
                        attack_type: AttackType::Insert,
                    },
                    Condition::Not {
                        condition: Box::new(Condition::ActionKind {
                            kind: ActionKind::FollowUp,
                        }),
                    },
                ],
            },
            then_effects: vec![gain(1.0)],
            else_effects: vec![gain(2.0)],
        }],
    });
    let mut session = BattleSession::new(&input, 42).unwrap();
    let BattleStep::Decision(decision) = session.advance().unwrap() else {
        panic!("the opening insertion decision should precede the event action");
    };
    assert_eq!(decision.point, DecisionPoint::Insert);
    assert!(decision.legal.is_empty());
    assert_eq!(decision.observation.units.len(), 4);
    assert_eq!(decision.observation.axis.len(), 4);
    assert!(decision
        .observation
        .axis
        .iter()
        .all(|unit| unit.id != EventId::Axis(TRAIN.into())));
    let id = decision.id;
    session.submit(id, None).unwrap();
    let BattleStep::Finished(result) = session.advance().unwrap() else {
        panic!("one complete action should reach the action limit");
    };
    assert_eq!(result.actions, 1);
    assert_eq!(result.termination, Termination::ActionLimit);
    close(result.elapsed_av, 0.0);
    assert_eq!(result.units.len(), 4);
    for id in [UnitId(1), UnitId(2), UnitId(3)] {
        close(state(result, id).hp, 900.0);
    }
    close(state(result, UnitId(0)).energy, 18.0);

    input.max_actions = 2;
    let result = simulate(&input, 42).unwrap();
    close(state(&result, UnitId(1)).hp, 890.0);
    close(state(&result, UnitId(2)).hp, 900.0);
    close(state(&result, UnitId(0)).energy, 20.0);
    close(result.elapsed_av, 50.0);
}

#[test]
fn it_cannot_attack_the_second_wave_after_opening_effects_clear_the_first() {
    let mut second = unit(UnitId(2), 400.0);
    second.actions = vec![action("counter", vec![damage(40.0, Target::AllEnemies)])];
    let mut input = with_train(
        vec![unit(UnitId(0), 200.0)],
        vec![vec![unit(UnitId(1), 100.0)], vec![second]],
    );
    input.max_actions = 1;
    input
        .mechanics
        .triggers
        .push(start_effect(UnitId(0), damage(1000.0, Target::AllEnemies)));
    let mut session = BattleSession::new(&input, 42).unwrap();
    let BattleStep::Decision(decision) = session.advance().unwrap() else {
        panic!("the surviving second wave should reach an insertion decision");
    };
    assert_eq!(decision.point, DecisionPoint::Insert);
    let id = decision.id;
    session.submit(id, None).unwrap();
    let BattleStep::Decision(next) = session.advance().unwrap() else {
        panic!("the second wave should reach the next natural turn");
    };
    assert_eq!(next.point, DecisionPoint::NormalTurn);
    assert_eq!(next.observation.units[next.legal[0].actor].id, UnitId(2));
    let (id, choice) = (next.id, next.legal.first().cloned());
    session.submit(id, choice).unwrap();

    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.waves_cleared, 1);
    close(state(&result, UnitId(2)).hp, 1000.0);
    close(state(&result, UnitId(0)).hp, 960.0);
    close(result.elapsed_av, 25.0);
}

#[test]
fn finite_queue_refill_keeps_operation_actor_aligned_with_observed_units() {
    let mut first = unit(UnitId(1), 99.0);
    first.initial_hp = 20.0;
    let mut reserve = unit(UnitId(2), 400.0);
    reserve.actions = vec![action("counter", vec![damage(50.0, Target::AllEnemies)])];
    let mut input = with_train(vec![unit(UnitId(0), 200.0)], vec![vec![first, reserve]]);
    input.mechanics.queue_capacity = Some(1);
    input.max_actions = 2;
    let mut session = BattleSession::new(&input, 42).unwrap();
    while let BattleStep::Decision(decision) = session.advance().unwrap() {
        if decision.point == DecisionPoint::NormalTurn {
            assert_eq!(
                decision.observation.units[decision.legal[0].actor].id,
                UnitId(2)
            );
        }
        let (id, choice) = (decision.id, decision.legal.first().cloned());
        session.submit(id, choice).unwrap();
    }
    let result = session.into_result().unwrap();
    assert_eq!(result.actions, 2);
    close(state(&result, UnitId(2)).hp, 1000.0);
    close(state(&result, UnitId(0)).hp, 950.0);
}

#[test]
fn ineligible_opening_event_leaves_capacity_for_already_queued_actions() {
    use battle_core::expression::Expression;

    let mut ally = unit(UnitId(0), 200.0);
    let mut wait = action("queued", vec![]);
    wait.kind = ActionKind::FollowUp;
    ally.actions.push(wait);
    let mut input = with_train(
        vec![ally],
        vec![vec![unit(UnitId(1), 100.0)], vec![unit(UnitId(2), 99.0)]],
    );
    input.max_actions = 1;
    let mut startup = start_effect(
        UnitId(0),
        Effect::Repeat {
            count: Expression::Constant { value: 10_000.0 },
            effects: vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("queued".into()),
                target: Target::SelfUnit,
            }],
        },
    );
    startup.effects.push(damage(1000.0, Target::AllEnemies));
    input.mechanics.triggers.push(startup);
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.waves_cleared, 1);
    assert_eq!(result.actions, 1);
    close(state(&result, UnitId(2)).hp, 1000.0);
}

#[test]
fn event_survives_the_first_ally_but_cannot_keep_the_team_in_battle() {
    let mut enemy = unit(UnitId(2), 200.0);
    enemy.actions = vec![action("kill", vec![damage(1000.0, Target::AllEnemies)])];
    let mut input = with_train(
        vec![unit(UnitId(0), 98.0), unit(UnitId(1), 99.0)],
        vec![vec![enemy]],
    );
    input
        .mechanics
        .triggers
        .push(start_effect(UnitId(0), damage(1000.0, Target::SelfUnit)));
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.termination, Termination::AlliesDefeated);
    assert_eq!(result.actions, 2);
    assert_eq!(result.units.len(), 3);
    close(state(&result, UnitId(2)).hp, 900.0);
}

#[test]
fn opening_event_and_future_enemy_use_separate_namespaces() {
    let mut input = with_train(
        vec![unit(UnitId(0), 200.0)],
        vec![vec![unit(UnitId(1), 100.0)], vec![unit(UnitId(2), 99.0)]],
    );
    input.mechanics.opening_battle_event.as_mut().unwrap().id = "2".into();
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.units[1].id, UnitId(1));
    input.waves[1][0].id = UnitId(1);
    assert!(simulate(&input, 42).unwrap_err().contains("wave 2"));
}

#[test]
fn duplicate_opening_event_and_summon_ids_are_rejected() {
    let mut input = with_train(
        vec![unit(UnitId(0), 200.)],
        vec![vec![unit(UnitId(1), 100.)]],
    );
    input.mechanics.traditional_summons.push(TraditionalSummon {
        owner: UnitId(0),
        id: TRAIN.into(),
        speed: 100.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("echo", vec![])
        },
    });
    assert_eq!(
        simulate(&input, 42).unwrap_err(),
        format!("invalid or duplicate opening battle event ID: {TRAIN:?}")
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn opening_break_precedes_the_eighteen_insert_hits_of_one_event_action() {
    let mut input = with_train(
        vec![unit(UnitId(0), 200.0)],
        vec![vec![
            unit(UnitId(1), 100.0),
            unit(UnitId(2), 99.0),
            unit(UnitId(3), 98.0),
        ]],
    );
    input.max_actions = 1;
    for enemy in &mut input.waves[0] {
        enemy.stats.toughness_broken = false;
        input.mechanics.toughness.insert(enemy.id, 10.0);
    }
    input.mechanics.triggers.push(start_effect(
        UnitId(0),
        Effect::Toughness {
            amount: 10.0,
            target: Target::AllEnemies,
        },
    ));
    let result = battle_core::diagnostics::simulate(&input, 42, true).unwrap();
    let count = |kind: &str| {
        result
            .events
            .iter()
            .filter(|event| event.kind == kind)
            .count()
    };
    assert_eq!(count("break"), 3);
    assert_eq!(count("action"), 1);
    assert_eq!(count("action_end"), 1);
    let queued = result
        .events
        .iter()
        .find(|event| event.kind == "request_queued")
        .unwrap();
    assert_eq!(queued.actor, EventId::Axis(TRAIN.into()));
    assert!(result
        .events
        .iter()
        .filter(|event| event.kind == "break")
        .all(|event| event.index < queued.index));
    let damage: Vec<_> = result
        .events
        .iter()
        .filter(|event| event.kind == "damage")
        .collect();
    assert_eq!(damage.len(), 18);
    let end = result
        .events
        .iter()
        .find(|event| event.kind == "action_end")
        .unwrap();
    for (event, expected) in damage
        .chunks_exact(3)
        .zip([15.0, 15.0, 15.0, 15.0, 15.0, 25.0])
    {
        let targets = event
            .iter()
            .map(|hit| hit.target.clone().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            targets,
            [
                EventId::Unit(UnitId(1)),
                EventId::Unit(UnitId(2)),
                EventId::Unit(UnitId(3))
            ]
        );
        for hit in event {
            assert_eq!(hit.actor, EventId::Axis(TRAIN.into()));
            assert_eq!(hit.attack_type, Some(AttackType::Insert));
            assert!(queued.index < hit.index && hit.index < end.index);
            close(hit.av, 0.0);
            close(hit.amount.unwrap(), expected);
        }
    }
}

#[test]
fn opening_action_can_be_observed_by_name_but_its_slot_is_private() {
    let mut input = with_train(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    input.max_actions = 1;
    let reward = Effect::Energy {
        amount: 7.,
        target: Target::SelfUnit,
    };
    input.mechanics.triggers.push(Trigger {
        event: BattleEvent::ActionEnd,
        subject: Some(EventId::Axis(TRAIN.into())),
        ..start_effect(UnitId(0), reward)
    });
    let r = simulate(&input, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 7.);
    assert_eq!(r.units.len(), 2);
}

#[test]
fn opening_actor_never_becomes_a_public_unit_reference() {
    let mut input = with_train(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    let private = UnitId(2);
    let reward = Effect::Energy {
        amount: 7.,
        target: Target::SelfUnit,
    };
    for trigger in [
        start_effect(private, reward.clone()),
        Trigger {
            subject: Some(private.into()),
            ..start_effect(UnitId(0), reward.clone())
        },
    ] {
        input.mechanics.triggers = vec![trigger];
        assert!(
            matches!(BattleSession::new(&input, 42), Err(e) if e.contains("trigger participant"))
        );
    }
}

#[test]
fn battle_side_excludes_the_opening_event_and_an_unbound_source() {
    let hero = UnitId(0);
    let mut s = with_train(vec![unit(hero, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    let check = Effect::Conditional {
        condition: Condition::Any {
            conditions: vec![
                Condition::OnBattleSide {
                    target: Target::EventSource,
                    ally: true,
                },
                Condition::OnBattleSide {
                    target: Target::EventSource,
                    ally: false,
                },
            ],
        },
        then_effects: vec![],
        else_effects: vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    };
    s.mechanics.triggers.push(start_effect(hero, check.clone()));
    s.mechanics.triggers.push(Trigger {
        uses: 1,
        ..Trigger::new(hero, BattleEvent::Hit, vec![check])
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, hero).energy, 2.);
}
