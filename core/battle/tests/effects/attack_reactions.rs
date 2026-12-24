//! Receiver callbacks and counters through the normal action queue.
mod front;

use crate::common;

use battle_core::{
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use common::{action, damage, scenario, state, unit};

fn energy(amount: f64, target: Target) -> Effect {
    Effect::Energy { amount, target }
}

fn hook(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn counter_request() -> Effect {
    Effect::RequestCounter {
        action: "counter".into(),
    }
}

fn defender() -> Unit {
    let mut unit = unit("defender", 1.0);
    unit.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("counter", vec![damage(100.0, Target::AbilityTarget)])
    });
    unit
}

fn enemy_with_attack(effects: Vec<Effect>) -> Unit {
    let mut unit = unit("attacker", 200.0);
    unit.actions = vec![action("attack", effects)];
    unit
}

#[test]
fn two_segments_notify_each_actual_recipient_once_per_segment() {
    let hit = damage(10.0, Target::AllEnemies);
    let enemy = enemy_with_attack(vec![
        hit.clone(),
        hit.clone(),
        Effect::AttackFinish,
        Effect::AttackFinish,
        hit,
        Effect::AttackFinish,
    ]);
    let mut input = scenario(
        vec![unit("duplicate", 1.0), unit("duplicate", 2.0)],
        vec![vec![enemy, unit("bystander", 3.0)]],
    );
    // Both duplicate IDs receive the AoE. An unrelated owner's listener must
    // not fire when those recipient events are dispatched.
    input.max_actions = 1;
    for id in ["duplicate", "bystander"] {
        input.mechanics.triggers.push(hook(
            id,
            BattleEvent::AfterBeingAttacked,
            vec![energy(15.0, Target::SelfUnit)],
        ));
    }
    // A hit produced by a finish listener without its own completion must
    // not seed either the following empty group or the next real attack.
    input.mechanics.triggers.push(hook(
        "attacker",
        BattleEvent::AfterAttack,
        vec![damage(2.0, Target::AbilityTarget)],
    ));
    let result = simulate(&input, 7).unwrap();
    assert_eq!(
        result.units.iter().map(|u| u.energy).collect::<Vec<_>>(),
        [30.0, 30.0, 0.0, 0.0]
    );
}

#[test]
fn same_id_recipient_listeners_keep_separate_use_and_expiry_counts() {
    for (uses, expires_on, duration) in
        [(1, None, 0), (0, Some(BattleEvent::AfterBeingAttacked), 2)]
    {
        let enemy = enemy_with_attack(vec![damage(10.0, Target::AllEnemies), Effect::AttackFinish]);
        let mut input = scenario(
            vec![unit("duplicate", 1.0), unit("duplicate", 2.0)],
            vec![vec![enemy]],
        );
        input.max_actions = 2;
        input.mechanics.triggers.push(Trigger {
            uses,
            expires_on,
            duration,
            ..hook(
                "duplicate",
                BattleEvent::AfterBeingAttacked,
                vec![energy(5.0, Target::SelfUnit)],
            )
        });
        let result = simulate(&input, 7).unwrap();
        assert_eq!(result.units[0].energy, 5.0);
        assert_eq!(result.units[1].energy, 5.0);
    }
}

#[test]
fn source_timed_receiver_modifier_uses_the_applying_instance() {
    for hit_applier in [false, true] {
        let mut applier = unit("duplicate", 300.0);
        let mut other = unit("duplicate", 2.0);
        if hit_applier {
            applier.initial_hp = 950.0;
        } else {
            other.initial_hp = 950.0;
        }
        let enemy = enemy_with_attack(vec![
            damage(10.0, Target::AbilityTarget),
            Effect::AttackFinish,
        ]);
        let mut input = scenario(vec![applier, other], vec![vec![enemy]]);
        input.max_actions = 2;
        input.mechanics.modifier_definitions.insert(
            "source_timed".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: Some(Lifetime {
                    event: BattleEvent::AfterBeingAttacked,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                properties: vec![],
            },
        );
        // 仅先行动的实例施加状态，两个同名单位都能收到全局事件。
        input.allies[0].actions = vec![action(
            "apply",
            vec![Effect::AddModifier {
                id: "source_timed".into(),
                stacks: Expression::Constant { value: 1.0 },
                target: Target::EnemyLowestHp,
            }],
        )];
        let result = simulate(&input, 7).unwrap();
        let modifiers = &state(&result, "attacker").modifiers;
        if hit_applier {
            assert!(modifiers.is_empty());
        } else {
            assert_eq!(modifiers.len(), 1);
            assert_eq!(modifiers[0].remaining_ticks, Some(1));
        }
    }
}

#[test]
fn a_later_ultimate_precedes_the_counter_without_changing_its_attacker() {
    let mut defender = defender();
    defender.initial_energy = 95.0;
    defender.max_energy = 120.0;
    defender.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 120.0,
        ..action("ultimate", vec![energy(3.0, Target::SelfUnit)])
    });
    let attacker = enemy_with_attack(vec![
        damage(10.0, Target::AbilityTarget),
        energy(10.0, Target::AbilityTarget),
        Effect::AttackFinish,
    ]);
    let mut low = unit("low", 1.0);
    low.initial_hp = 500.0;
    let mut input = scenario(vec![defender], vec![vec![low, attacker]]);
    input.max_actions = 3;
    input.mechanics.triggers.push(hook(
        "defender",
        BattleEvent::AfterBeingAttacked,
        vec![
            energy(15.0, Target::SelfUnit),
            counter_request(),
            counter_request(),
        ],
    ));
    let mut session = BattleSession::new(&input, 7).unwrap();
    let mut selected_ultimate = false;
    let mut saw_ultimate_before_counter = false;
    while let BattleStep::Decision(decision) = session.advance().unwrap() {
        let choice = decision.legal.first().cloned();
        if selected_ultimate && decision.point == DecisionPoint::Insert {
            let units = &decision.observation.units;
            let attacker = units.iter().find(|u| u.id == "attacker").unwrap();
            assert_eq!(attacker.hp, 1000.0);
            assert_eq!(units[0].energy, 3.0);
            saw_ultimate_before_counter = true;
        }
        if decision.point == DecisionPoint::Insert && choice.is_some() {
            assert!(!selected_ultimate);
            assert_eq!(decision.observation.units[0].energy, 120.0);
            assert_eq!(decision.observation.units[0].hp, 990.0);
            selected_ultimate = true;
        }
        let id = decision.id;
        session.submit(id, choice).unwrap();
    }
    let result = session.into_result().unwrap();
    assert!(selected_ultimate);
    assert!(saw_ultimate_before_counter);
    assert_eq!(result.actions, 3);
    assert_eq!(state(&result, "attacker").hp, 900.0);
    assert_eq!(state(&result, "low").hp, 500.0);
    assert_eq!(state(&result, "defender").energy, 3.0);
}

#[test]
fn a_counter_queued_before_the_lock_is_discarded_at_execution() {
    for locked in [false, true] {
        let mut effects = vec![damage(10.0, Target::AbilityTarget), Effect::AttackFinish];
        if locked {
            effects.extend([
                Effect::SuspendEnemyActions { duration_av: 25. },
                Effect::SuspendCycleCountdown { duration_av: 25. },
            ]);
        }
        let mut input = scenario(vec![enemy_with_attack(effects)], vec![vec![defender()]]);
        input.max_av = 60.0;
        input.mechanics.triggers.push(hook(
            "defender",
            BattleEvent::AfterBeingAttacked,
            vec![counter_request()],
        ));
        let result = simulate(&input, 7).unwrap();
        assert_eq!(
            state(&result, "attacker").hp,
            if locked { 1000.0 } else { 900.0 }
        );
        assert_eq!(result.actions, if locked { 1 } else { 2 });
        assert_eq!(result.elapsed_av, if locked { 85.0 } else { 60.0 });
    }
}

#[test]
fn a_counter_does_not_follow_an_id_to_a_replacement() {
    let first = enemy_with_attack(vec![
        damage(10.0, Target::AbilityTarget),
        Effect::AttackFinish,
        damage(1001.0, Target::SelfUnit),
    ]);
    let mut replacement = unit("attacker", 1.0);
    replacement.initial_hp = 750.0;
    let mut input = scenario(vec![defender()], vec![vec![first, replacement]]);
    input.max_av = 60.0;
    input.mechanics.queue_capacity = Some(1);
    input.mechanics.triggers.push(hook(
        "defender",
        BattleEvent::AfterBeingAttacked,
        vec![counter_request()],
    ));
    let result = simulate(&input, 7).unwrap();
    assert_eq!(result.actions, 1);
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    assert_eq!(result.units.last().unwrap().hp, 750.0);
}

#[test]
fn a_nested_unrelated_event_cannot_read_the_incoming_attacker() {
    let attacker = enemy_with_attack(vec![
        damage(10.0, Target::AbilityTarget),
        Effect::AttackFinish,
    ]);
    let mut input = scenario(vec![defender()], vec![vec![attacker]]);
    input.mechanics.triggers.push(hook(
        "defender",
        BattleEvent::AfterBeingAttacked,
        vec![damage(1.0, Target::SelfUnit)],
    ));
    let mut nested = hook("defender", BattleEvent::Hit, vec![counter_request()]);
    nested.subject = Some("defender".into());
    input.mechanics.triggers.push(nested);
    assert_eq!(
        simulate(&input, 7).unwrap_err(),
        "request_counter requires the recipient's after_being_attacked event"
    );
}

fn guarded_duel(base_reduction: f64, guard_reduction: f64) -> Scenario {
    let mut defender = defender();
    defender.stats.damage_reduction = base_reduction;
    defender.actions[1].effects.insert(
        0,
        Effect::RemoveModifier {
            id: "blocking".into(),
            from_any_source: false,
            target: Target::SelfUnit,
        },
    );
    let attacker = enemy_with_attack(vec![
        damage(100.0, Target::AbilityTarget),
        Effect::AttackFinish,
    ]);
    let mut input = scenario(vec![defender], vec![vec![attacker]]);
    input.max_actions = 3;
    input.mechanics.modifier_definitions.insert(
        "blocking".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageReduction,
                value: Expression::Constant {
                    value: guard_reduction,
                },
            }],
        },
    );
    input.mechanics.triggers.push(hook(
        "defender",
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "blocking".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::SelfUnit,
        }],
    ));
    input.mechanics.triggers.push(hook(
        "defender",
        BattleEvent::AfterBeingAttacked,
        vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: "blocking".into(),
                target: Target::SelfUnit,
            },
            then_effects: vec![counter_request()],
            else_effects: vec![],
        }],
    ));
    input
}

#[test]
fn guard_reduces_the_hit_then_its_counter_removes_only_the_active_reduction() {
    for (base, expected_hp) in [(0.0, 820.0), (0.25, 865.0), (-0.25, 775.0)] {
        let input = guarded_duel(base, 0.2);
        let result = simulate(&input, 7).unwrap();
        assert_eq!(result.actions, 3);
        assert_eq!(state(&result, "attacker").hp, 900.0);
        let defender = state(&result, "defender");
        common::close(defender.hp, expected_hp);
        assert!(defender.modifiers.is_empty());
    }
}

#[test]
fn currency_wars_reduction_tracks_guard_removal_in_observations_and_damage() {
    let mut input = guarded_duel(0.0, 0.2);
    input.mechanics.currency_wars.push(CurrencyWarsPanel {
        reductions: vec![0.2],
        lucky_hit_rate: 0.0,
        ..Default::default()
    });
    let mut session = BattleSession::new(&input, 7).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected opening decision")
    };
    common::close(d.observation.units[0].damage_reduction, 0.36);
    let result = simulate(&input, 7).unwrap();
    let hero = state(&result, "defender");
    common::close(hero.damage_reduction, 0.2);
    common::close(hero.hp, 856.0);
}

#[test]
fn stacked_reductions_keep_a_small_nonzero_damage_factor() {
    let mut input = guarded_duel(0.0, 0.99);
    input.max_actions = 1;
    input.waves[0][0].actions[0].effects[0] = damage(1e22, Target::AbilityTarget);
    input
        .mechanics
        .modifier_definitions
        .get_mut("blocking")
        .unwrap()
        .max_stacks = 10;
    let Effect::AddModifier { stacks, .. } = &mut input.mechanics.triggers[0].effects[0] else {
        panic!("expected a guard setup effect");
    };
    *stacks = Expression::Constant { value: 10.0 };
    let result = simulate(&input, 7).unwrap();
    common::close(state(&result, "defender").hp, 900.0);
}

#[test]
fn guard_reduction_bounds_are_checked_when_the_modifier_is_applied() {
    for (change, valid) in [(-0.75, false), (-0.5, true), (0.5, true), (0.75, false)] {
        let mut input = guarded_duel(0.0, 0.5);
        input
            .mechanics
            .modifier_definitions
            .get_mut("blocking")
            .unwrap()
            .properties[0]
            .value = Expression::Add {
            left: Box::new(Expression::Constant { value: 0.5 }),
            right: Box::new(Expression::Constant { value: change }),
        };
        let session = BattleSession::new(&input, 7);
        if valid {
            assert!(session.is_ok());
        } else {
            assert_eq!(
                session.err().as_deref(),
                Some("damage reduction per stack in modifier \"blocking\" must be in [0, 1]")
            );
        }
    }
}
