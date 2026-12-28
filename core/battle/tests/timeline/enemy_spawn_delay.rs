use crate::common;

use battle_core::{
    engine::{BattleSession, BattleStep},
    model::*,
};
use common::{action, close, damage, scenario, state, unit};

#[test]
fn enemy_birth_distance_is_set_before_wave_start_without_affecting_allies() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 100.0)]],
    );
    input.mechanics.enemy_spawn_delay_ratios = vec![0.3];
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::WaveStart,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![Effect::Advance {
            target: Target::AllEnemies,
            fraction: 0.5,
        }],
        expires_on: None,
        duration: 0,
    });

    let mut session = BattleSession::new(&input, 13).unwrap();
    let BattleStep::Decision(opening) = session.advance().unwrap() else {
        panic!("expected opening decision");
    };
    close(opening.observation.now, 0.0);
    close(opening.observation.units[0].remaining_distance, 10_000.0);
    close(opening.observation.units[1].remaining_distance, 8_000.0);
}

#[test]
fn invalid_spawn_delay_ratios_fail_before_opening() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 100.0)]],
    );
    for invalid in [-0.1, f64::NAN, f64::INFINITY, f64::MAX] {
        input.mechanics.enemy_spawn_delay_ratios = vec![0.3, invalid];
        assert_eq!(
            BattleSession::new(&input, 31).err().unwrap(),
            "enemy spawn delay ratios must be nonnegative and give finite distances",
        );
    }
}

#[test]
fn enemy_speed_checks_also_apply_without_spawn_delays() {
    for delay in [vec![], vec![0.]] {
        for speed in [0., -1., f64::NAN, f64::INFINITY, 1e-306] {
            let mut input = scenario(
                vec![unit(UnitId(0), 100.)],
                vec![vec![unit(UnitId(1), speed)]],
            );
            input.mechanics.enemy_spawn_delay_ratios = delay.clone();
            let rejected = |scene: &Scenario| {
                let err = BattleSession::new(scene, 31)
                    .err()
                    .expect("invalid active enemy speed");
                assert!(
                    err.contains("positive speed and finite waiting AV"),
                    "{err}"
                );
            };
            rejected(&input);
            if speed == 0. {
                input.mechanics.inactive_turns.insert(UnitId(1));
                assert!(BattleSession::new(&input, 31).is_ok());
                input.mechanics.inactive_turns.clear();
            }

            input.waves[0][0].stats.speed = 100.;
            input.mechanics.register_trigger(Trigger::new(
                UnitId(1),
                BattleEvent::BattleStart,
                vec![Effect::Speed {
                    value: speed,
                    target: Target::SelfUnit,
                }],
            ));
            rejected(&input);
        }
    }
}

#[test]
fn finite_spawn_distance_that_overflows_waiting_av_is_rejected_for_every_seed() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 100.0)], vec![unit(UnitId(2), 0.1)]],
    );
    input.mechanics.enemy_spawn_delay_ratios = vec![0.3, 1e304];
    assert_eq!(
        BattleSession::new(&input, 31).err().unwrap(),
        "enemy spawn delay requires positive speed and finite waiting AV for UnitId(2)",
    );
}

#[test]
fn opening_effects_cannot_make_a_configured_enemy_axis_nonfinite() {
    for effect in [
        Effect::Speed {
            value: 0.1,
            target: Target::AllEnemies,
        },
        Effect::Advance {
            fraction: -1e304,
            target: Target::AllEnemies,
        },
    ] {
        let mut input = scenario(
            vec![unit(UnitId(0), 100.0)],
            vec![vec![unit(UnitId(1), 100.0)]],
        );
        input.mechanics.enemy_spawn_delay_ratios = vec![1e304];
        input.mechanics.triggers.push(Trigger {
            owner: UnitId(0).into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            effects: vec![effect],
            expires_on: None,
            duration: 0,
        });
        assert_eq!(
            BattleSession::new(&input, 31).err().unwrap(),
            "enemy spawn delay requires positive speed and finite waiting AV for UnitId(1)",
        );
        input.mechanics.enemy_spawn_delay_ratios.clear();
        assert!(BattleSession::new(&input, 31).is_ok());
    }
}

#[test]
fn a_revived_enemy_does_not_take_a_new_birth_delay() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action("strike", vec![damage(1000.0, Target::AllEnemies)])];
    let mut enemy = unit(UnitId(1), 1.0);
    enemy.revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 0.0,
    });
    let mut input = scenario(vec![hero], vec![vec![enemy, unit(UnitId(2), 1.0)]]);
    input.max_av = 105.0;
    input.mechanics.queue_capacity = Some(1);
    input.mechanics.enemy_spawn_delay_ratios = vec![0.2];

    let result = battle_core::engine::simulate(&input, 3).unwrap();
    close(state(&result, UnitId(1)).remaining_distance, 11_895.0);
    assert_eq!(state(&result, UnitId(1)).revivals_left, 0);
    assert_eq!(result.queue.unwrap().active_slots, [Some(UnitId(1))]);
}

#[cfg(feature = "diagnostics")]
mod replay {
    use super::*;
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        simulate, ScenarioFile,
    };
    use serde_json::{json, Value};

    fn replay_file(queued: bool) -> ScenarioFile {
        let mut hero = unit(UnitId(0), 100.0);
        hero.actions = vec![action("strike", vec![damage(1000.0, Target::AllEnemies)])];
        let mut input = scenario(
            vec![hero],
            if queued {
                vec![vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)]]
            } else {
                vec![vec![unit(UnitId(1), 1.0)], vec![unit(UnitId(2), 1.0)]]
            },
        );
        input.max_av = 100.0;
        input.mechanics.unit_before_cycle = true;
        input.mechanics.queue_capacity = queued.then_some(1);
        input.mechanics.enemy_spawn_delay_ratios = vec![0.3, 0.62];
        ScenarioFile::from_slice(&serde_json::to_vec(&input).unwrap()).unwrap()
    }

    fn script(draws: Value) -> ReplayScript {
        serde_json::from_value(json!({
            "schema_version": 1,
            "random_outcomes": draws,
            "steps": [
                {"point":"insert","choice":{"kind":"skip"}},
                {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"strike"}}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn recorded_spawn_draws_apply_in_birth_order_on_refill_and_wave_transition() {
        let operations = script(json!([
            {"actor":1,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":0}},
            {"step":1,"actor":2,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":1}}
        ]));
        for queued in [false, true] {
            let input = replay_file(queued);
            let result = replay(&input, 13, &operations).unwrap();
            let report = serde_json::to_value(result).unwrap();
            let births: Vec<_> = report["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|event| event["kind"] == "enemy_spawn_delay")
                .map(|event| {
                    (
                        event["av"].as_f64().unwrap(),
                        event["amount"].as_f64().unwrap(),
                    )
                })
                .collect();
            assert_eq!(births.len(), 2);
            close(births[0].0, 0.0);
            close(births[0].1, 13_000.0);
            close(births[1].0, 100.0);
            close(births[1].1, 16_200.0);
            let units = report["units"].as_array().unwrap();
            assert_eq!(units.len(), 3);
            assert_eq!(units[1]["alive"], false);
            assert_eq!(units[2]["alive"], true);
        }
    }

    #[test]
    fn a_birth_triggered_by_opening_damage_uses_the_opening_record_interval() {
        let operations: ReplayScript = serde_json::from_value(json!({
            "schema_version": 1,
            "random_outcomes": [
                {"actor":1,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":0}},
                {"actor":2,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":1}}
            ],
            "steps": [{"point":"insert","choice":{"kind":"skip"}}]
        }))
        .unwrap();
        for queued in [false, true] {
            let mut input = replay_file(queued);
            input.battle.max_av = 50.0;
            input.battle.mechanics.triggers.push(Trigger {
                owner: EventId::Unit(UnitId(0)),
                event: BattleEvent::BattleStart,
                subject: None,
                action: None,
                uses: 1,
                effects: vec![damage(1000.0, Target::AllEnemies)],
                expires_on: None,
                duration: 0,
            });
            let result = replay(&input, 13, &operations).unwrap();
            let report = serde_json::to_value(result).unwrap();
            let opening = &report["steps"][0]["observation"]["units"];
            assert_eq!(opening[1]["alive"], false);
            assert_eq!(opening[2]["alive"], true);
            close(opening[2]["remaining_distance"].as_f64().unwrap(), 16_200.0);
        }
    }

    #[test]
    fn strict_replay_rejects_missing_and_out_of_range_birth_options() {
        let input = replay_file(true);
        let missing = script(json!([{
            "actor":1,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":0}
        }]));
        let error = replay(&input, 13, &missing).unwrap_err();
        assert!(
            error.contains("script step 1") && error.contains("missing random outcome 1"),
            "{error}"
        );

        let wrong_actor = script(json!([
            {"actor":1,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":0}},
            {"step":1,"actor":1,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":1}}
        ]));
        let error = replay(&input, 13, &wrong_actor).unwrap_err();
        assert!(
            error.contains("random outcome 1 mismatch") && error.contains("enemy_spawn_delay"),
            "{error}"
        );

        let invalid = script(json!([{
            "actor":1,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":2}
        }]));
        let error = replay(&input, 13, &invalid).unwrap_err();
        assert!(
            error.contains("illegal enemy spawn delay option 2"),
            "{error}"
        );
    }

    #[test]
    fn seeded_birth_draws_do_not_change_opening_target_and_critical_streams() {
        let mut hero = unit(UnitId(0), 100.0);
        hero.stats.crit_rate = 0.5;
        let mut input = scenario(
            vec![hero],
            vec![vec![unit(UnitId(1), 100.0), unit(UnitId(2), 100.0)]],
        );
        input.max_actions = 0;
        input.mechanics.triggers.push(Trigger {
            owner: EventId::Unit(UnitId(0)),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            effects: vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 1.0,
                hits: 12,
                can_crit: true,
                target: Target::EnemyRandomUniform,
            }],
            expires_on: None,
            duration: 0,
        });
        let base = simulate(&input, 13, true).unwrap();
        input.mechanics.enemy_spawn_delay_ratios = vec![0.3, 0.54, 0.62];
        let delayed = simulate(&input, 13, true).unwrap();
        let repeated = simulate(&input, 13, true).unwrap();
        let hits = |result: &BattleResult| {
            result
                .events
                .iter()
                .filter(|event| event.kind == "damage")
                .map(|event| (event.target.clone(), event.critical))
                .collect::<Vec<_>>()
        };
        assert_eq!(hits(&base), hits(&delayed));
        for id in [UnitId(1), UnitId(2)] {
            let distance = state(&delayed, id).remaining_distance;
            assert!([13_000.0, 15_400.0, 16_200.0]
                .iter()
                .any(|d| (distance - d).abs() < 1e-9));
            close(distance, state(&repeated, id).remaining_distance);
        }
    }
}
