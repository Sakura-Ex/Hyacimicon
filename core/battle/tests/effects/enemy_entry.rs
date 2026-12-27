use crate::common::*;
use battle_core::{engine::simulate, model::*};
#[test]
fn repeated_enemy_entry_inherits_hp_and_keeps_previous_life() {
    let mut wolf = unit(UnitId(1), 150.);
    wolf.stats.max_hp = 1250.;
    wolf.initial_hp = 700.;
    wolf.actions = vec![action(
        "call",
        vec![Effect::SummonEnemy {
            nearest_end: true,
            inherit_hp: true,
            delay_ratio: 0.8,
        }],
    )];
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("clear", vec![damage(800., Target::EnemyLowestHp)])];
    let mut s = scenario(vec![hero], vec![vec![wolf, unit(UnitId(2), 10.)]]);
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.max_actions = 1;
    let r = simulate(&s, 7).unwrap();
    let first = state(&r, UnitId(2));
    close(first.hp, 700.);
    close(first.max_hp, 1250.);
    close(first.remaining_distance, 8000.);
    s.allies[0].actions = vec![action("clear", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 3;
    let r = simulate(&s, 7).unwrap();
    assert_eq!(r.units.len(), 3);
    close(state(&r, UnitId(2)).hp, 690.);

    s.allies[0].actions = vec![action(
        "clear",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 1,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(800., Target::ContextTarget)],
        }],
    )];
    let r = simulate(&s, 7).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(3)).hp, 700.);
    s.mechanics.queue_capacity = Some(1);
    let r = simulate(&s, 7).unwrap();
    assert_eq!(r.units.len(), 2);
}

fn call() -> Effect {
    Effect::SummonEnemy {
        nearest_end: false,
        inherit_hp: false,
        delay_ratio: 0.25,
    }
}
fn reserve_scene() -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action(
        "clear",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 1,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(1200., Target::ContextTarget)],
        }],
    )];
    let mut wolf = unit(UnitId(1), 120.);
    wolf.actions = vec![action("call", vec![call()])];
    let mut child = unit(UnitId(2), 100.);
    child.actions = vec![action("first", vec![damage(10., Target::AllEnemies)])];
    let mut s = scenario(vec![hero], vec![vec![wolf, child]]);
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.mechanics.queue_capacity = Some(2);
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            clear_modifiers: false,
            actions: Some(vec![action(
                "second",
                vec![damage(100., Target::AllEnemies)],
            )]),
        }],
    );
    s.max_av = 290.;
    s
}
#[test]
fn pending_phase_keeps_reserve_slot() {
    let mut s = reserve_scene();
    s.max_actions = 2;
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(UnitId(1), BattleEvent::AfterAttack, vec![call()])
    });
    let r = simulate(&s, 7).unwrap();
    assert_eq!(state(&r, UnitId(2)).phase, 2);
    assert_eq!(r.units.len(), 3);
}
#[test]
fn resummon_starts_with_first_phase_actions() {
    let r = simulate(&reserve_scene(), 7).unwrap();
    assert_eq!(state(&r, UnitId(3)).phase, 1);
    close(state(&r, UnitId(0)).hp, 890.);
}
#[test]
fn repeated_reserve_defeat_counts_once_for_challenge() {
    let mut s = reserve_scene();
    s.mechanics.enemy_phases.clear();
    s.max_av = 205.;
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [("reduction".into(), 30.)].into());
    s.mechanics.challenge_reduction = Some((UnitId(0), "reduction".into()));
    s.mechanics.challenge_weights = [(UnitId(1), 60), (UnitId(2), 40)].into();
    let r = simulate(&s, 7).unwrap();
    assert!(!state(&r, UnitId(3)).alive);
    assert_eq!(r.termination, Termination::AvBudgetExhausted);
}

#[test]
fn death_listener_can_reuse_only_a_finally_defeated_reserve() {
    for charges in [0, 1] {
        let mut s = reserve_scene();
        s.max_actions = 2;
        s.mechanics.enemy_phases.clear();
        s.waves[0][1].revival = (charges > 0).then_some(Revival {
            charges,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.triggers.push(Trigger {
            subject: Some(UnitId(2).into()),
            ..Trigger::new(UnitId(1), BattleEvent::Death, vec![call()])
        });
        let r = simulate(&s, 7).unwrap();
        assert_eq!(state(&r, UnitId(2)).alive, charges > 0);
        assert_eq!(r.units.len(), if charges > 0 { 3 } else { 4 });
        assert_eq!(r.units.iter().filter(|u| u.alive).count(), 3);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn interval_reports_each_enemy_life_once() {
    use battle_core::engine::{BattleSession, BattleStep};
    let s = reserve_scene();
    let mut session = BattleSession::new_player(&s, 7).unwrap();
    let mut entries = Vec::new();
    loop {
        let op = match session.advance().unwrap() {
            BattleStep::Decision(d) => Some((d.id, d.legal.first().cloned())),
            BattleStep::Finished(_) => None,
        };
        for event in session
            .interval_events()
            .unwrap()
            .iter()
            .filter(|e| e.kind == "enemy_enter")
        {
            assert_eq!(event.source_ally, Some(false));
            let id = event.source_unit.unwrap();
            assert_eq!(event.actor, EventId::Unit(id));
            entries.push(id);
        }
        let Some((id, choice)) = op else { break };
        session.submit(id, choice).unwrap();
    }
    assert_eq!(entries, [UnitId(1), UnitId(2), UnitId(3)]);
}

#[test]
fn resummoned_queue_slot_uses_public_id_after_opening_event() {
    let mut s = reserve_scene();
    let mut strike = action("opening", vec![damage(1., Target::AllEnemies)]);
    strike.kind = ActionKind::FollowUp;
    s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "opening".into(),
        stats: s.allies[0].stats.clone(),
        action: strike,
    });
    let r = simulate(&s, 7).unwrap();
    assert!(state(&r, UnitId(3)).alive);
    assert_eq!(
        r.queue.unwrap().active_slots,
        [Some(UnitId(1)), Some(UnitId(3))]
    );
}
