//! Lethal actions settle before automatic retaliation, refill and battle results.

use crate::common;

#[cfg(feature = "diagnostics")]
use battle_core::diagnostics;
use battle_core::{
    decision::DecisionPoint,
    elements::{Element, ElementProfile},
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
};
use common::{action, close, damage, scenario, state, unit};

fn listener(owner: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 1,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn rattle(owner: UnitId) -> Trigger {
    listener(
        owner,
        BattleEvent::DeathRattle,
        vec![Effect::RequestDeathRattle {
            action: "photo".into(),
        }],
    )
}

fn reporter(photo_damage: f64) -> Unit {
    let mut reporter = unit(UnitId(1), 1.0);
    reporter.initial_energy = 20.0;
    reporter.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("photo", vec![damage(photo_damage, Target::AbilityTarget)])
    });
    reporter
}

fn hero(effects: Vec<Effect>) -> Unit {
    let mut hero = unit(UnitId(0), 200.0);
    hero.actions = vec![action("strike", effects)];
    hero
}

fn shield(amount: f64) -> Effect {
    Effect::Shield {
        scale: Scale::Attack,
        ratio: 0.0,
        flat: amount,
        max_total: amount,
        duration_turns: 2,
        target: Target::SelfUnit,
    }
}

fn duel(photo_damage: f64) -> Scenario {
    let mut input = scenario(
        vec![hero(vec![damage(1000.0, Target::AbilityTarget)])],
        vec![vec![reporter(photo_damage)]],
    );
    input.mechanics.triggers.push(rattle(UnitId(1)));
    input
}

#[test]
fn death_rattle_requires_one_resource_free_follow_up_among_namesakes() {
    let mut s = duel(20.);
    s.waves[0][0].actions[0].id = "photo".into();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 980.);

    let free = s.waves[0][0].actions[1].clone();
    s.waves[0][0].actions[1].energy_cost = 1.;
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("resource-free follow-up"), "{error}");
    s.waves[0][0].actions.push(free);
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("ambiguous death rattle"), "{error}");
}

#[test]
#[cfg(feature = "diagnostics")]
fn photo_follows_action_end_and_runs_before_refill_extra_turn_and_cycle_end() {
    let mut input = duel(200.0);
    input.max_av = 50.0;
    input.mechanics.unit_before_cycle = true;
    input.mechanics.queue_capacity = Some(1);
    input.waves[0].push(unit(UnitId(3), 1.0));
    let mut bystander = unit(UnitId(1), 1.0);
    bystander.initial_hp = 500.0;
    input.allies.push(bystander);
    crate::common::number_enemies(&mut input);
    input.mechanics.triggers[0] = rattle(UnitId(2));
    input.allies[0].actions[0].effects.push(shield(50.0));
    input.mechanics.triggers.push(listener(
        UnitId(0),
        BattleEvent::ActionEnd,
        vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::AllyLowestHp,
        }],
    ));

    let result = diagnostics::simulate(&input, 7, true).unwrap();
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    assert_eq!(result.actions, 3);
    close(state(&result, UnitId(0)).hp, 850.0);
    close(state(&result, UnitId(1)).hp, 500.0);
    close(state(&result, UnitId(3)).hp, 1000.0);
    close(state(&result, UnitId(2)).energy, 20.0);

    let event = |kind: &str, actor: EventId, action: Option<&str>| {
        result
            .events
            .iter()
            .find(|e| e.kind == kind && e.actor == actor && e.action.as_deref() == action)
            .unwrap_or_else(|| panic!("missing {kind} for {actor:?} with action {action:?}"))
    };
    let lethal_end = event("action_end", UnitId(0).into(), Some("strike"));
    let photo = event("damage", UnitId(2).into(), Some("photo"));
    let photo_end = event("action_end", UnitId(2).into(), Some("photo"));
    let refill = event("queue_spawn", UnitId(3).into(), None);
    let extra_turn = event("extra_turn_start", UnitId(1).into(), None);
    let cycle_end = event("cycle_end", EventId::Axis("$countdown".into()), None);
    assert_eq!(photo.target.clone(), Some(EventId::Unit(UnitId(0))));
    assert!(lethal_end.index < photo.index && photo.index < photo_end.index);
    assert!(photo_end.index < refill.index && refill.index < extra_turn.index);
    assert!(extra_turn.index < cycle_end.index);
    for record in [lethal_end, photo, photo_end, refill, extra_turn, cycle_end] {
        close(record.av, 50.0);
    }
}

#[test]
#[cfg(feature = "diagnostics")]
fn photo_follows_lethal_actions_and_only_natural_turns_trigger_turn_end() {
    for (entry, lethal_action, av) in [
        (DecisionPoint::NormalTurn, "strike", 50.0),
        (DecisionPoint::ExtraTurn, "strike", 0.0),
        (DecisionPoint::Insert, "ultimate", 0.0),
    ] {
        let mut input = duel(200.0);
        input.max_av = if entry == DecisionPoint::NormalTurn {
            50.0
        } else {
            1.0
        };
        input.mechanics.unit_before_cycle = true;
        input.waves[0].push(unit(UnitId(2), 1.0));
        input.mechanics.triggers.push(Trigger {
            subject: Some(EventId::Unit(UnitId(0))),
            ..listener(UnitId(0), BattleEvent::TurnEnd, vec![shield(50.0)])
        });
        match entry {
            DecisionPoint::SegmentTarget => panic!("unexpected segment target during death rattle"),
            DecisionPoint::NormalTurn => {}
            DecisionPoint::ExtraTurn => input.mechanics.triggers.push(listener(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::ExtraTurn,
                    action: None,
                    target: Target::SelfUnit,
                }],
            )),
            DecisionPoint::Insert => {
                input.allies[0].initial_energy = 20.0;
                input.allies[0].actions.push(Action {
                    kind: ActionKind::Ultimate,
                    energy_cost: 20.0,
                    ..action("ultimate", vec![damage(1000.0, Target::AbilityTarget)])
                });
            }
        }

        let result = diagnostics::simulate(&input, 7, true).unwrap();
        assert_eq!(
            result.termination,
            Termination::AvBudgetExhausted,
            "{entry:?}"
        );
        assert_eq!(result.actions, 2, "{entry:?}");
        close(state(&result, UnitId(0)).hp, 800.0);
        close(
            state(&result, UnitId(0)).shield,
            if entry == DecisionPoint::NormalTurn {
                50.0
            } else {
                0.0
            },
        );
        close(state(&result, UnitId(2)).hp, 1000.0);
        let action_end = result
            .events
            .iter()
            .find(|e| {
                e.kind == "action_end"
                    && e.actor == EventId::Unit(UnitId(0))
                    && e.action.as_deref() == Some(lethal_action)
            })
            .unwrap();
        let photo = result
            .events
            .iter()
            .find(|e| {
                e.kind == "damage"
                    && e.actor == EventId::Unit(UnitId(1))
                    && e.action.as_deref() == Some("photo")
            })
            .unwrap();
        let turn_end_effect = result
            .events
            .iter()
            .find(|e| e.kind == "shield" && e.actor == EventId::Unit(UnitId(0)));
        assert_eq!(photo.target.clone(), Some(EventId::Unit(UnitId(0))));
        assert!(action_end.index < photo.index);
        assert_eq!(
            turn_end_effect.is_some(),
            entry == DecisionPoint::NormalTurn
        );
        if let Some(end) = turn_end_effect {
            assert!(photo.index < end.index);
            close(end.av, av);
        }
        for event in [action_end, photo] {
            close(event.av, av);
        }
    }
}

fn submit_first_normal_action(session: &mut BattleSession<'_>) {
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected the hero's first turn");
        };
        if d.point == DecisionPoint::NormalTurn {
            let id = d.id;
            let operation = d.legal.first().unwrap().clone();
            assert_eq!(d.observation.units[operation.actor].id, UnitId(0));
            session.submit(id, Some(operation)).unwrap();
            return;
        }
        assert_eq!(d.point, DecisionPoint::Insert);
        let id = d.id;
        session.submit(id, None).unwrap();
    }
}

#[test]
fn a_last_enemy_can_force_a_draw_in_the_lethal_actions_av_without_a_decision() {
    let input = duel(1000.0);
    let mut session = BattleSession::new(&input, 7).unwrap();
    submit_first_normal_action(&mut session);
    let BattleStep::Finished(result) = session.advance().unwrap() else {
        panic!("the final photo is automatic and may change the result");
    };
    assert_eq!(result.outcome, Outcome::Draw);
    assert_eq!(result.termination, Termination::BothDefeated);
    assert_eq!(result.actions, 2);
    close(result.elapsed_av, 50.0);
    assert!(!state(result, UnitId(0)).alive);
    assert!(!state(result, UnitId(1)).alive);
}

#[test]
fn pending_photo_obeys_cancellation_and_the_action_limit_before_elimination() {
    for (cancel, termination) in [
        (true, Termination::Cancelled),
        (false, Termination::ActionLimit),
    ] {
        let mut input = duel(1000.0);
        if !cancel {
            input.max_actions = 1;
        }
        let mut session = BattleSession::new(&input, 7).unwrap();
        submit_first_normal_action(&mut session);
        let BattleStep::Finished(result) = session.advance_cancellable(&mut || cancel).unwrap()
        else {
            panic!("pending photo must stop before a new decision or action");
        };
        assert_eq!(result.outcome, Outcome::Incomplete);
        assert_eq!(result.termination, termination);
        assert_eq!(result.actions, 1);
        close(result.elapsed_av, 50.0);
        close(state(result, UnitId(0)).hp, 1000.0);
        assert!(!state(result, UnitId(1)).alive);
    }
}

fn opening_rattle_case(entry: DecisionPoint) -> Scenario {
    let mut input = duel(100.0);
    input.waves[0].push(unit(UnitId(2), 1.0));
    input.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..listener(
            UnitId(0),
            BattleEvent::TurnStart,
            vec![damage(1000.0, Target::EnemyLowestHp)],
        )
    });
    match entry {
        DecisionPoint::SegmentTarget => panic!("unexpected segment target during death rattle"),
        DecisionPoint::NormalTurn => {}
        DecisionPoint::ExtraTurn => input.mechanics.triggers.push(listener(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: Target::SelfUnit,
            }],
        )),
        DecisionPoint::Insert => {
            input.allies[0].initial_energy = 20.0;
            input.allies[0].actions.push(Action {
                kind: ActionKind::Ultimate,
                energy_cost: 20.0,
                ..action("ultimate", vec![damage(1000.0, Target::AbilityTarget)])
            });
        }
    }
    input
}

#[test]
fn action_limit_stops_after_the_opening_photo_or_the_inserted_attack() {
    for entry in [
        DecisionPoint::NormalTurn,
        DecisionPoint::ExtraTurn,
        DecisionPoint::Insert,
    ] {
        let mut input = opening_rattle_case(entry);
        input.max_actions = 1;

        let mut session = BattleSession::new(&input, 7).unwrap();
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected the first insert opportunity");
        };
        assert_eq!(d.point, DecisionPoint::Insert);
        let id = d.id;
        let choice = d.legal.first().cloned();
        session.submit(id, choice).unwrap();
        if entry == DecisionPoint::ExtraTurn {
            let BattleStep::Decision(d) = session.advance().unwrap() else {
                panic!("expected extra turn")
            };
            assert_eq!(d.point, DecisionPoint::ExtraTurn);
            let id = d.id;
            let choice = d.legal.first().cloned();
            session.submit(id, choice).unwrap();
        }
        let BattleStep::Finished(result) = session.advance().unwrap() else {
            panic!("the {entry:?} case exposed a choice after consuming the action cap");
        };
        assert_eq!(result.outcome, Outcome::Incomplete);
        assert_eq!(result.termination, Termination::ActionLimit);
        assert_eq!(result.actions, 1);
        close(
            state(result, UnitId(0)).hp,
            if entry == DecisionPoint::NormalTurn {
                900.0
            } else {
                1000.0
            },
        );
        close(state(result, UnitId(2)).hp, 1000.0);
        assert!(!state(result, UnitId(1)).alive);
    }
}

#[test]
#[cfg(feature = "diagnostics")]
fn only_a_natural_turn_can_trigger_the_opening_photo_before_its_action() {
    for (entry, next_action, av) in [
        (DecisionPoint::NormalTurn, "strike", 50.0),
        (DecisionPoint::ExtraTurn, "strike", 0.0),
        (DecisionPoint::Insert, "ultimate", 0.0),
    ] {
        let mut input = opening_rattle_case(entry);
        input.mechanics.queue_capacity = Some(1);
        input.max_av = av + 1.0;
        input.waves[0][1].stats.max_hp = 2000.0;
        input.waves[0][1].initial_hp = 2000.0;

        let result = diagnostics::simulate(&input, 7, true).unwrap();
        assert_eq!(
            result.termination,
            Termination::AvBudgetExhausted,
            "{entry:?}"
        );
        assert_eq!(result.actions, 2, "{entry:?}");
        close(state(&result, UnitId(0)).hp, 900.0);
        close(
            state(&result, UnitId(2)).hp,
            if entry == DecisionPoint::NormalTurn {
                1000.0
            } else {
                2000.0
            },
        );
        let events = &result.events;
        let photo_end = events
            .iter()
            .find(|e| e.kind == "action_end" && e.action.as_deref() == Some("photo"))
            .unwrap();
        let refill = events
            .iter()
            .find(|e| e.kind == "queue_spawn" && e.actor == EventId::Unit(UnitId(2)))
            .unwrap();
        let follow_on = events
            .iter()
            .find(|e| e.kind == "action" && e.action.as_deref() == Some(next_action))
            .unwrap();
        assert!(
            photo_end.index < refill.index
                && if entry == DecisionPoint::NormalTurn {
                    refill.index < follow_on.index
                } else {
                    follow_on.index < photo_end.index
                },
            "{entry:?}"
        );
        for event in [photo_end, refill, follow_on] {
            close(event.av, av);
        }
    }
}

#[test]
#[cfg(feature = "diagnostics")]
fn last_enemy_photo_finishes_before_turn_end_and_the_next_waves_action() {
    for entry in [
        DecisionPoint::NormalTurn,
        DecisionPoint::ExtraTurn,
        DecisionPoint::Insert,
    ] {
        let mut input = opening_rattle_case(entry);
        let reserve = input.waves[0].pop().unwrap();
        input.waves.push(vec![reserve]);
        let auto = diagnostics::simulate(&input, 7, true).unwrap();
        let mut session = BattleSession::with_trace(&input, 7, true).unwrap();
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            let (id, choice) = (d.id, d.legal.first().cloned());
            session.submit(id, choice).unwrap();
        }
        let stepped = session.into_result().unwrap();
        assert_eq!(
            serde_json::to_vec(&auto).unwrap(),
            serde_json::to_vec(&stepped).unwrap(),
            "{entry:?}"
        );
        assert_eq!(auto.outcome, Outcome::Victory);
        close(state(&auto, UnitId(0)).hp, 900.0);
        let end = if entry == DecisionPoint::NormalTurn {
            "normal_turn_end"
        } else {
            "extra_turn_end"
        };
        let photo = auto
            .events
            .iter()
            .position(|e| e.kind == "action_end" && e.action.as_deref() == Some("photo"))
            .unwrap();
        let finish = auto.events.iter().position(|e| e.kind == end).unwrap();
        let next = auto
            .events
            .iter()
            .rposition(|e| e.kind == "normal_turn_start")
            .unwrap();
        assert!(photo < finish && finish < next, "{entry:?}");
    }
}

#[test]
fn immediate_revival_suppresses_only_that_deaths_photo() {
    let mut input = duel(100.0);
    input.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 0.0,
    });
    input.max_av = 60.0;
    let result = simulate(&input, 7).unwrap();
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    assert_eq!(result.actions, 1);
    close(state(&result, UnitId(0)).hp, 1000.0);
    assert!(state(&result, UnitId(1)).alive);
    assert_eq!(state(&result, UnitId(1)).revivals_left, 0);

    input.allies[0].actions[0]
        .effects
        .push(damage(1000.0, Target::AbilityTarget));
    let result = simulate(&input, 7).unwrap();
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    assert_eq!(result.actions, 2);
    close(state(&result, UnitId(0)).hp, 900.0);
    assert_eq!(state(&result, UnitId(1)).revivals_left, 0);
}

#[test]
fn photo_does_not_rebind_from_a_dead_source_to_a_living_unit_with_the_same_template() {
    let mut input = duel(200.0);
    input.allies[0].actions[0]
        .effects
        .push(damage(1000.0, Target::SelfUnit));
    input.allies.push(unit(UnitId(1), 1.0));
    crate::common::number_enemies(&mut input);
    input.mechanics.triggers[0] = rattle(UnitId(2));
    let result = simulate(&input, 7).unwrap();
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    assert_eq!(result.actions, 1);
    assert!(!result.units[0].alive);
    close(result.units[1].hp, 1000.0);
}

#[test]
#[cfg(feature = "diagnostics")]
fn simultaneous_same_template_deaths_keep_their_own_photos_and_run_fifo() {
    let mut input = duel(30.0);
    input.waves[0].push(Unit {
        id: UnitId(2),
        ..reporter(70.0)
    });
    input.mechanics.triggers.push(rattle(UnitId(2)));
    input.allies[0].actions[0].effects = vec![damage(1000.0, Target::AllEnemies)];
    let result = diagnostics::simulate(&input, 7, true).unwrap();
    assert_eq!(result.actions, 3);
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    close(state(&result, UnitId(0)).hp, 900.0);
    let photos: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == "damage" && e.action.as_deref() == Some("photo"))
        .map(|e| (e.amount.unwrap(), e.av))
        .collect();
    assert_eq!(photos, [(30.0, 50.0), (70.0, 50.0)]);
}

#[test]
fn a_refilled_same_template_reporter_gets_its_own_listener_use() {
    let mut input = duel(30.0);
    input.mechanics.queue_capacity = Some(1);
    input.waves[0].push(Unit {
        id: UnitId(2),
        ..reporter(70.0)
    });
    input.mechanics.triggers.push(rattle(UnitId(2)));
    let result = simulate(&input, 7).unwrap();
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    assert_eq!(result.actions, 4);
    close(state(&result, UnitId(0)).hp, 900.0);
    close(result.elapsed_av, 100.0);
}

fn burn_rattle_case() -> Scenario {
    let mut input = duel(200.0);
    input.allies[0].stats.speed = 1.0;
    input.allies[0].stats.attack = 1000.0;
    input.waves[0][0].stats.speed = 100.0;
    let mut bystander = unit(UnitId(1), 1.0);
    bystander.initial_hp = 500.0;
    input.allies.push(bystander);
    crate::common::number_enemies(&mut input);
    input.mechanics.triggers[0] = rattle(UnitId(2));
    input.mechanics.triggers[0] = rattle(UnitId(2));
    input.max_av = 150.0;
    for id in [UnitId(0), UnitId(2)] {
        input.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.0)].into(),
                resistance: [(Element::Fire, 0.0)].into(),
            },
        );
    }
    input.mechanics.modifier_definitions.insert(
        "burn".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
            properties: vec![battle_core::modifiers::PropertyChange {
                property: battle_core::modifiers::Property::Dot(
                    battle_core::elements::Element::Fire,
                ),
                value: Expression::Constant { value: 2.0 },
            }],
        },
    );
    input.mechanics.triggers.push(listener(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "burn".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::AllEnemies,
        }],
    ));
    input.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(2).into()),
        ..listener(
            UnitId(0),
            BattleEvent::NormalTurnStartEnd,
            vec![shield(50.0)],
        )
    });
    input
}

#[test]
fn lethal_burn_waits_for_the_whole_natural_start_and_binds_the_burn_source() {
    let input = burn_rattle_case();
    let result = simulate(&input, 7).unwrap();
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    assert_eq!(result.actions, 1);
    close(result.elapsed_av, 100.0);
    close(state(&result, UnitId(0)).hp, 850.0);
    close(state(&result, UnitId(0)).shield, 0.0);
    close(state(&result, UnitId(1)).hp, 500.0);
}

#[test]
fn a_defeated_turn_owner_finishes_zero_av_bookkeeping_after_the_last_photo() {
    let mut input = burn_rattle_case();
    input.max_av = 100.0;
    input.max_actions = 1;
    input.mechanics.unit_before_cycle = true;
    input.waves[0].push(unit(UnitId(3), 1.0));
    input.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(2).into()),
        ..listener(
            UnitId(0),
            BattleEvent::TurnEnd,
            vec![Effect::Energy {
                amount: 7.0,
                target: Target::SelfUnit,
            }],
        )
    });

    let result = simulate(&input, 7).unwrap();
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    assert_eq!(result.actions, 1);
    close(result.elapsed_av, 100.0);
    close(state(&result, UnitId(0)).hp, 850.0);
    close(state(&result, UnitId(0)).energy, 7.0);
}

#[test]
fn lethal_target_damage_excludes_other_targets_and_previous_groups() {
    let all = Target::AllEnemies;
    for joint in [false, true] {
        let attacks = vec![
            Effect::AttackInstance {
                effects: vec![damage(20., all)],
            },
            Effect::AttackInstance {
                effects: vec![damage(30., all), damage(50., all)],
            },
        ];
        let mut effects = vec![Effect::AttackInstance {
            effects: vec![damage(5., all)],
        }];
        if joint {
            effects.push(Effect::JointAttack { effects: attacks });
        } else {
            effects.extend(attacks);
        }
        let mut s = scenario(
            vec![hero(effects)],
            vec![vec![reporter(0.), unit(UnitId(2), 1.)]],
        );
        s.waves[0][0].initial_hp = 95.;
        s.max_av = 51.;
        s.mechanics.register_trigger(listener(
            UnitId(1),
            BattleEvent::DeathRattle,
            vec![
                Effect::Conditional {
                    condition: Condition::EventFlag {
                        flag: EventFlag::JointAttack,
                    },
                    then_effects: vec![Effect::SetDynamicValue {
                        key: "joint".into(),
                        target: Target::EventTarget,
                        value: Expression::Constant { value: 1. },
                    }],
                    else_effects: vec![],
                },
                Effect::SetDynamicValue {
                    key: "total".into(),
                    target: Target::EventTarget,
                    value: Expression::Event {
                        field: EventValue::TargetAttackDamage,
                    },
                },
            ],
        ));
        let r = simulate(&s, 1).unwrap();
        close(
            state(&r, UnitId(1)).dynamic_values[&"total".into()],
            if joint { 100. } else { 80. },
        );
        assert_eq!(
            state(&r, UnitId(1))
                .dynamic_values
                .contains_key(&"joint".into()),
            joint
        );
    }
}
