//! 同种子下对照完整诊断轨迹，核对玩家会话跳过的窗口和保留的事件。
mod hit_order;

use battle_core::{
    diagnostics::ScenarioFile,
    engine::{BattleSession, BattleStep},
};

#[test]
fn player_actions_match_full_trace_including_enemy_turns() {
    for bytes in [
        include_bytes!("../../examples/team-waves.json").as_slice(),
        include_bytes!("../../examples/revival-budget.json"),
        include_bytes!("../../examples/linked-counter.json"),
    ] {
        let scene = ScenarioFile::from_slice(bytes).unwrap().battle;
        for seed in [0, 42, 127] {
            let mut raw = BattleSession::with_trace(&scene, seed, true).unwrap();
            let mut player = BattleSession::new_player(&scene, seed).unwrap();
            assert!(raw.interval_events().is_err());
            while let BattleStep::Decision(d) = raw.advance().unwrap() {
                let choice = (d.id, d.legal.first().cloned());
                raw.submit(choice.0, choice.1).unwrap();
            }
            let expected = raw.into_result().unwrap();
            let mut events = Vec::new();
            loop {
                let step = match player.advance().unwrap() {
                    BattleStep::Decision(d) => {
                        assert!(!d.legal.is_empty());
                        assert!(d.legal.iter().all(|op| d.observation.units[op.actor].ally));
                        Some((d.id, d.legal[0].clone()))
                    }
                    BattleStep::Finished(_) => None,
                };
                events.extend_from_slice(player.interval_events().unwrap());
                let Some((id, op)) = step else { break };
                player.submit(id, Some(op)).unwrap();
                assert!(player.interval_events().is_err());
            }
            let actual = player.into_result().unwrap();
            assert!(actual.events.is_empty());
            assert_eq!(expected.outcome, actual.outcome);
            assert_eq!(expected.elapsed_av, actual.elapsed_av);
            assert_eq!(
                serde_json::to_value(&expected.units).unwrap(),
                serde_json::to_value(&actual.units).unwrap()
            );
            let actions: Vec<_> = events
                .iter()
                .filter(|e| e.kind == "action")
                .map(|e| (e.actor.clone(), e.action.as_deref()))
                .collect();
            let reference: Vec<_> = expected
                .events
                .iter()
                .filter(|e| e.kind == "action")
                .map(|e| (e.actor.clone(), e.action.as_deref()))
                .collect();
            assert_eq!(actions, reference);
        }
    }
}

#[test]
fn prepared_players_keep_independent_events_on_fork_and_retry() {
    use battle_core::engine::PreparedBattle;
    let scene = ScenarioFile::from_slice(include_bytes!("../../examples/team-waves.json"))
        .unwrap()
        .battle;
    let prepared = PreparedBattle::new(&scene).unwrap();
    let mut player = prepared.start_player(42).unwrap();
    let mut manual = prepared.start_with_interval_events(42).unwrap();
    let BattleStep::Decision(d) = player.advance().unwrap() else {
        panic!()
    };
    assert_eq!(d.observation.units.len(), d.observation.unit_details.len());
    let (id, op) = (d.id, d.legal[0].clone());
    let before = serde_json::to_value(player.interval_events().unwrap()).unwrap();
    assert!(player.submit(id + 1, Some(op.clone())).is_err());
    assert!(player.optional_primary_targets(id + 1, &op).is_err());
    player.legal_operation_names(id, &op).unwrap();
    player.optional_primary_targets(id, &op).unwrap();
    let fork = player.fork().unwrap();
    player.submit(id, Some(op)).unwrap();
    player.advance().unwrap();
    assert_eq!(
        serde_json::to_value(fork.interval_events().unwrap()).unwrap(),
        before
    );
    manual.advance().unwrap();
    assert!(manual
        .interval_events()
        .unwrap()
        .iter()
        .any(|e| e.kind == "enemy_enter"));
}

#[test]
fn interval_axes_report_their_unit_or_summon_owner() {
    use battle_core::model::{EventId, UnitId};
    let scene = ScenarioFile::from_slice(include_bytes!("../../examples/opening-summon.json"))
        .unwrap()
        .battle;
    let mut player = BattleSession::new_player(&scene, 42).unwrap();
    let mut seen = [false; 2];
    loop {
        let step = match player.advance().unwrap() {
            BattleStep::Decision(d) => Some((d.id, d.legal[0].clone())),
            BattleStep::Finished(_) => None,
        };
        for e in player.interval_events().unwrap() {
            let axis = match &e.actor {
                EventId::Unit(UnitId(0)) => 0,
                EventId::Axis(name) if name == "summon" => 1,
                _ => continue,
            };
            if e.kind != "action" {
                seen[axis] = true;
            }
            assert_eq!(
                (e.source_unit, e.source_ally),
                (Some(UnitId(0)), Some(true)),
                "{:?}",
                e
            );
        }
        let Some((id, action)) = step else { break };
        player.submit(id, Some(action)).unwrap();
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn player_observation_replaces_skill_tables_after_phase_change() {
    use crate::common::*;
    use battle_core::model::*;
    let mut hero = unit(UnitId(0), 110.);
    hero.actions = vec![action("change", vec![damage(1500., Target::AllEnemies)])];
    let mut boss = unit(UnitId(1), 5.);
    boss.actions = vec![idle(), action("old", vec![damage(10., Target::AllEnemies)])];
    let mut scene = scenario(vec![hero], vec![vec![boss]]);
    scene.mechanics.enemy_phases.insert(
        UnitId(1),
        vec![EnemyPhase {
            max_hp: 500.,
            actions: Some(vec![action(
                "replacement",
                vec![damage(20., Target::AllEnemies)],
            )]),
            ..Default::default()
        }],
    );
    let mut session = BattleSession::new_player(&scene, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!()
    };
    assert_eq!(d.observation.unit_details[1].actions.len(), 2);
    let (id, op) = (d.id, d.legal[0].clone());
    session.submit(id, Some(op)).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!()
    };
    let actions = &d.observation.unit_details[1].actions;
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].id, "replacement");
}
