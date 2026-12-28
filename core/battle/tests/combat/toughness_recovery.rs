//! Natural turn recovery of an enemy's ordinary toughness gauge.
use crate::common;

use battle_core::{engine::BattleSession, model::*};
#[cfg(feature = "diagnostics")]
use common::action;
use common::{damage, scenario, unit};

fn recovery_case(broken: bool) -> Scenario {
    let mut enemy = unit(UnitId(1), 80.0);
    enemy.stats.toughness_broken = broken;
    let mut input = scenario(vec![unit(UnitId(0), 200.0)], vec![vec![enemy]]);
    input.max_av = 155.0;
    input.mechanics.toughness_recovery.insert(UnitId(1));
    input.mechanics.max_toughness.insert(UnitId(1), 90.0);
    input
        .mechanics
        .toughness
        .insert(UnitId(1), if broken { 0.0 } else { 90.0 });
    input
}

#[test]
fn gauge_inputs_must_be_valid_for_every_opted_in_enemy() {
    let mut input = recovery_case(true);
    input.mechanics.max_toughness.clear();
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("max_toughness"));
    input.mechanics.max_toughness.insert(UnitId(1), 90.0);
    input.mechanics.toughness.insert(UnitId(1), 100.0);
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("between zero"));
    input.mechanics.toughness.insert(UnitId(1), 25.0);
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("broken state"));
    input.mechanics.toughness.insert(UnitId(1), 0.0);
    let mut second = input.waves[0][0].clone();
    second.id = UnitId(2);
    second.stats.toughness_broken = false;
    input.mechanics.toughness_recovery.insert(second.id);
    input.mechanics.max_toughness.insert(second.id, 90.0);
    input.mechanics.toughness.insert(second.id, 0.0);
    input.waves.push(vec![second]);
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("broken state"));
}

#[test]
fn the_normal_recovery_rule_does_not_run_on_an_extra_turn() {
    use battle_core::engine::simulate;

    let mut input = recovery_case(true);
    input.max_actions = 1;
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        }],
    });
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.termination, Termination::ActionLimit);
    assert_eq!(result.actions, 1);
    common::close(result.elapsed_av, 0.0);
    common::close(common::state(&result, UnitId(1)).toughness, 0.0);
}

#[test]
fn ordinary_opening_elimination_finishes_before_recovery_or_action() {
    use battle_core::engine::simulate;

    for recover in [false, true] {
        let mut input = recovery_case(true);
        input.allies[0].stats.speed = 50.0;
        input.allies[0].initial_hp = 50.0;
        if !recover {
            input.mechanics.toughness_recovery.clear();
        }
        input.mechanics.triggers.push(Trigger {
            owner: UnitId(1).into(),
            event: BattleEvent::TurnStart,
            subject: Some(UnitId(1).into()),
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![damage(100.0, Target::AllEnemies)],
        });
        let result = simulate(&input, 42).unwrap();
        assert_eq!(result.termination, Termination::AlliesDefeated);
        assert_eq!(result.actions, 0);
        common::close(result.elapsed_av, 125.0);
        common::close(common::state(&result, UnitId(1)).toughness, 0.0);
    }
}

#[cfg(feature = "diagnostics")]
fn give_enemy_a_burn(input: &mut Scenario) {
    use battle_core::{
        elements::{Element, ElementProfile},
        expression::Expression,
        modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
    };

    for id in [UnitId(0), UnitId(1)] {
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
            stack_mode: StackMode::ReplaceBySource,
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
                value: Expression::Constant { value: 10.0 },
            }],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::AddModifier {
            id: "burn".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::AllEnemies,
        }],
    });
}

#[test]
#[cfg(feature = "diagnostics")]
fn burn_sees_the_broken_state_then_recovery_restores_the_gauge_and_damage_factor() {
    use battle_core::diagnostics::simulate;

    let mut input = recovery_case(false);
    give_enemy_a_burn(&mut input);
    input.allies[0].actions = vec![action(
        "strike",
        vec![
            damage(100.0, Target::AbilityTarget),
            Effect::Toughness {
                amount: 90.0,
                target: Target::AbilityTarget,
            },
        ],
    )];
    let result = simulate(&input, 42, true).unwrap();
    let enemy = common::state(&result, UnitId(1));
    common::close(enemy.hp, 620.0);
    common::close(enemy.toughness, 0.0);
    let events: Vec<_> = result
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.kind.as_str(),
                "damage" | "break" | "toughness_recovered"
            )
        })
        .map(|event| (event.kind.as_str(), event.av, event.amount))
        .collect();
    assert_eq!(
        events,
        [
            ("damage", 50.0, Some(90.0)),
            ("break", 50.0, None),
            ("damage", 100.0, Some(100.0)),
            ("damage", 125.0, Some(100.0)),
            ("toughness_recovered", 125.0, Some(90.0)),
            ("damage", 150.0, Some(90.0)),
            ("break", 150.0, None),
        ]
    );
}

#[test]
#[cfg(feature = "diagnostics")]
fn lethal_opening_damage_leaves_nothing_to_recover() {
    use battle_core::diagnostics::simulate;

    let mut input = recovery_case(true);
    input.waves[0][0].initial_hp = 50.0;
    give_enemy_a_burn(&mut input);
    let result = simulate(&input, 42, true).unwrap();
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    assert!(result
        .events
        .iter()
        .all(|event| event.kind != "toughness_recovered"));
}

use battle_core::{engine::simulate, expression::Expression as E};
use common::{close, state};

const ENEMY: UnitId = UnitId(1);

fn reset(value: ToughnessReset) -> Effect {
    Effect::ResetToughness {
        value,
        forbid_when_empty: false,
        skip_team_lock: false,
        target: Target::SelfUnit,
    }
}
fn opening(broken: bool, effects: Vec<Effect>) -> Scenario {
    let mut s = recovery_case(broken);
    s.max_av = 1.;
    s.mechanics
        .register_trigger(Trigger::new(ENEMY, BattleEvent::BattleStart, effects));
    for (event, amount) in [
        (BattleEvent::BreakEnded, 1.),
        (BattleEvent::ToughnessRecovered, 10.),
        (BattleEvent::ToughnessBarDepleted, 2.),
        (BattleEvent::Break, 30.),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(ENEMY.into()),
            ..Trigger::new(
                UnitId(0),
                event,
                vec![Effect::Energy {
                    amount,
                    target: Target::EventTarget,
                }],
            )
        });
    }
    s
}

#[test]
fn exiting_and_resetting_are_independent_and_orderable() {
    let exit = Effect::ExitBreakState {
        target: Target::SelfUnit,
    };
    let full = reset(ToughnessReset::Full);
    for (effects, gauge, broken, energy) in [
        (vec![exit.clone(), exit.clone()], 0., false, 1.),
        (vec![full.clone()], 90., true, 10.),
        (vec![exit.clone(), full.clone()], 90., false, 11.),
        (vec![full, exit], 90., false, 11.),
    ] {
        let r = simulate(&opening(true, effects), 7).unwrap();
        let u = state(&r, ENEMY);
        close(u.toughness, gauge);
        assert_eq!(u.toughness_broken, broken);
        close(u.energy, energy);
    }
}

#[test]
fn a_recovery_listener_can_reduce_the_restored_gauge_without_triggering_an_attack() {
    let mut s = opening(true, vec![]);
    s.max_av = 130.;
    s.mechanics.register_trigger(Trigger::new(
        ENEMY,
        BattleEvent::ToughnessRecovered,
        vec![Effect::ReduceToughnessRatio {
            ratio: E::Constant { value: 0.25 },
            target: Target::SelfUnit,
        }],
    ));
    let r = simulate(&s, 7).unwrap();
    let u = state(&r, ENEMY);
    close(u.toughness, 67.5);
    close(u.energy, 11.);
    assert!(!u.toughness_broken);
}

#[test]
fn depletion_of_an_intermediate_bar_is_not_a_weakness_break() {
    for (hits, bars, gauge, energy) in [(1, 2, 90., 2.), (2, 1, 90., 4.), (3, 0, 0., 34.)] {
        let mut s = opening(
            false,
            vec![
                Effect::Toughness {
                    amount: 120.,
                    target: Target::SelfUnit
                };
                hits
            ],
        );
        s.mechanics.toughness_bars.insert(ENEMY, 3);
        let r = simulate(&s, 7).unwrap();
        let u = state(&r, ENEMY);
        assert_eq!(u.toughness_bars, bars);
        assert_eq!(u.toughness_broken, bars == 0);
        close(u.toughness, gauge);
        close(u.energy, energy);
    }
}

#[test]
fn empty_guard_fixed_additive_and_capped_resets() {
    let guard = Effect::ResetToughness {
        target: Target::SelfUnit,
        value: ToughnessReset::Full,
        forbid_when_empty: true,
        skip_team_lock: false,
    };
    for (add, expected) in [(5., 35.), (100., 90.)] {
        let s = opening(
            true,
            vec![
                guard.clone(),
                reset(ToughnessReset::Set(E::Constant { value: 30. })),
                reset(ToughnessReset::Add(E::Constant { value: add })),
            ],
        );
        let r = simulate(&s, 1).unwrap();
        close(state(&r, ENEMY).toughness, expected);
        close(state(&r, ENEMY).energy, 20.);
    }
}

#[test]
fn forced_break_respects_lock_and_skips_intermediate_bars() {
    use battle_core::modifiers::Property;
    for ignore_lock in [false, true] {
        let mut s = opening(false, vec![]);
        s.mechanics.toughness_bars.insert(ENEMY, 3);
        let lock = common::timed_status(
            &mut s,
            "lock",
            StatusKind::Buff,
            1,
            &[Property::TeamToughnessLock],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let trigger = Effect::TriggerBreak {
            target: Target::SelfUnit,
            ignore_lock,
        };
        s.mechanics.register_trigger(Trigger::new(
            ENEMY,
            BattleEvent::BattleStart,
            vec![lock, trigger.clone(), trigger, reset(ToughnessReset::Full)],
        ));
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, ENEMY);
        assert_eq!(u.toughness_broken, ignore_lock);
        close(u.toughness, if ignore_lock { 0. } else { 90. });
        close(u.energy, if ignore_lock { 30. } else { 0. });
    }
}

#[test]
fn death_rattle_can_exit_without_refilling_or_reviving() {
    let mut s = recovery_case(true);
    s.max_actions = 1;
    s.allies[0].actions = vec![common::action(
        "finish",
        vec![damage(5000., Target::AllEnemies)],
    )];
    s.mechanics.register_trigger(Trigger::new(
        ENEMY,
        BattleEvent::DeathRattle,
        vec![Effect::ExitBreakState {
            target: Target::SelfUnit,
        }],
    ));
    for (event, amount) in [
        (BattleEvent::BreakEnded, 1.),
        (BattleEvent::ToughnessRecovered, 10.),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            event,
            vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
        ));
    }
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(0)).energy, 1.);
    let u = state(&r, ENEMY);
    assert!(!u.toughness_broken);
    close(u.toughness, 0.);
    close(u.hp, 0.);
}

#[test]
fn phase_change_restores_bars_and_notifies_both_transitions() {
    let mut s = opening(true, vec![]);
    s.max_av = 60.;
    s.max_actions = 1;
    s.allies[0].actions = vec![common::action(
        "finish",
        vec![damage(5000., Target::AllEnemies)],
    )];
    s.mechanics.toughness_bars.insert(ENEMY, 3);
    s.mechanics.enemy_phases.insert(
        ENEMY,
        vec![EnemyPhase {
            max_hp: 500.,
            toughness: Some(50.),
            actions: None,
            clear_modifiers: false,
        }],
    );
    let r = simulate(&s, 7).unwrap();
    let u = state(&r, ENEMY);
    close(u.energy, 11.);
    close(u.toughness, 50.);
    assert_eq!(u.toughness_bars, 3);
}

#[test]
fn break_ended_can_immediately_reapply_break_before_natural_refill() {
    let mut s = opening(true, vec![]);
    s.max_av = 130.;
    s.mechanics.register_trigger(Trigger::new(
        ENEMY,
        BattleEvent::BreakEnded,
        vec![Effect::TriggerBreak {
            target: Target::SelfUnit,
            ignore_lock: false,
        }],
    ));
    let r = simulate(&s, 7).unwrap();
    let u = state(&r, ENEMY);
    close(u.energy, 31.);
    close(u.toughness, 0.);
    assert!(u.toughness_broken);
}

#[test]
fn shared_hp_recovery_stops_on_owner_revival_during_break_ended() {
    // 同样剩余 500 生命，普通损血继续回填，耗尽后复活则保留退出时的空条。
    let owner = UnitId(1);
    let part = UnitId(2);
    for (ratio, charges, bars, gauge, recoveries) in [(0.5, 1, 3, 90., 1.), (1., 0, 0, 0., 0.)] {
        let mut s = super::super_break::shared_hp_part(1000., 200.);
        s.mechanics.toughness_bars.insert(part, 3);
        s.mechanics.toughness_recovery.insert(part);
        s.mechanics.register_trigger(Trigger {
            subject: Some(part.into()),
            uses: 1,
            ..Trigger::new(
                owner,
                BattleEvent::BreakEnded,
                vec![Effect::ConsumeHp {
                    cost: HpCost::Max { ratio },
                    minimum_hp: 0.,
                    target: Target::SelfUnit,
                }],
            )
        });
        s.mechanics.register_trigger(Trigger {
            subject: Some(part.into()),
            ..Trigger::new(
                part,
                BattleEvent::ToughnessRecovered,
                vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            )
        });
        let r = simulate(&s, 0).unwrap();
        assert_eq!(state(&r, owner).revivals_left, charges);
        close(state(&r, owner).hp, 500.);
        let part = state(&r, part);
        close(part.hp, 500.);
        assert!(!part.toughness_broken);
        assert_eq!(
            (part.toughness_bars, part.toughness, part.energy),
            (bars, gauge, recoveries)
        );
    }
}

#[test]
fn count_and_value_are_independent_and_context_target_is_bound() {
    let mut s = opening(
        false,
        vec![
            Effect::Toughness {
                amount: 95.,
                target: Target::SelfUnit,
            },
            reset(ToughnessReset::Set(E::TargetToughnessBars {
                target: Target::ContextTarget,
            })),
            Effect::ResetToughnessBars {
                target: Target::SelfUnit,
            },
        ],
    );
    s.mechanics.toughness_bars.insert(ENEMY, 4);
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, ENEMY);
    close(u.toughness, 3.);
    assert_eq!(u.toughness_bars, 4);
    close(u.energy, 12.);
}

#[test]
fn reset_can_bypass_team_lock_without_removing_it() {
    let mut s = opening(false, vec![]);
    let lock = common::timed_status(
        &mut s,
        "lock",
        StatusKind::Buff,
        1,
        &[battle_core::modifiers::Property::TeamToughnessLock],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger::new(
        ENEMY,
        BattleEvent::BattleStart,
        vec![
            lock,
            Effect::ResetToughness {
                target: Target::SelfUnit,
                value: ToughnessReset::Set(E::Constant { value: 40. }),
                forbid_when_empty: false,
                skip_team_lock: true,
            },
            Effect::Toughness {
                amount: 30.,
                target: Target::SelfUnit,
            },
        ],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, ENEMY).toughness, 40.);
    close(state(&r, ENEMY).energy, 10.);
}

#[test]
fn invalid_bar_counts_and_reset_inputs_are_rejected() {
    let mut s = recovery_case(false);
    s.mechanics.toughness_bars.insert(ENEMY, 0);
    assert!(simulate(&s, 1).unwrap_err().contains("toughness bars"));
    for effect in [
        reset(ToughnessReset::Add(E::Constant { value: -1. })),
        Effect::ReduceToughnessRatio {
            target: Target::SelfUnit,
            ratio: E::Constant { value: 1.1 },
        },
    ] {
        assert!(simulate(&opening(false, vec![effect]), 1).is_err());
    }
}
