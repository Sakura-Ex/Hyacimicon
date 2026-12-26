//! 每次攻击都足以清空一条血。能量计数器独立记录各类事件。
use super::*;

fn phase(max_hp: f64) -> EnemyPhase {
    EnemyPhase {
        max_hp,
        toughness: None,
        actions: None,
        clear_modifiers: false,
    }
}
fn fixture() -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action(
        "strike",
        vec![
            damage(1500., Target::AbilityTarget),
            damage(1500., Target::AbilityTarget),
        ],
    )];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 10.)]]);
    s.mechanics
        .enemy_phases
        .insert(UnitId(1), vec![phase(700.), phase(900.)]);
    for (event, amount) in [
        (BattleEvent::EnemyPhaseChanged, 1.),
        (BattleEvent::Death, 4.),
        (BattleEvent::EnemyDefeated, 8.),
        (BattleEvent::Kill, 16.),
        (BattleEvent::Revive, 32.),
    ] {
        let mut t = hook(UnitId(0), event, vec![reward(amount)]);
        t.subject = Some(if event == BattleEvent::Kill {
            UnitId(0).into()
        } else {
            UnitId(1).into()
        });
        s.mechanics.triggers.push(t);
    }
    s.max_actions = 1;
    s
}

#[test]
fn only_the_last_health_bar_grants_death_defeat_and_kill_rewards() {
    let mut s = fixture();
    for (count, stage, hp, energy) in [(1, 2, 700., 1.), (2, 3, 900., 2.), (3, 3, 0., 30.)] {
        s.max_actions = count;
        let r = simulate(&s, 42).unwrap();
        let boss = state(&r, UnitId(1));
        assert_eq!(r.units.len(), 2);
        assert_eq!(boss.phase, stage);
        assert_eq!(boss.alive, count < 3);
        close(boss.hp, hp);
        close(state(&r, UnitId(0)).energy, energy);
        assert_eq!(
            r.outcome,
            if count < 3 {
                Outcome::Incomplete
            } else {
                Outcome::Victory
            }
        );
        assert_eq!(r.waves_cleared, usize::from(count == 3));
        if count < 3 {
            close(boss.remaining_distance, 10000. - 1000. * f64::from(count));
        }
    }
}

#[test]
fn revival_is_consumed_only_on_the_final_bar() {
    let mut s = fixture();
    s.allies[0].actions[0].effects.truncate(1);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    for (n, charges, hp, energy) in [(2, 1, 900., 2.), (3, 0, 450., 38.), (4, 0, 0., 66.)] {
        s.max_actions = n;
        let r = simulate(&s, 42).unwrap();
        let boss = state(&r, UnitId(1));
        assert_eq!(boss.revivals_left, charges);
        close(boss.hp, hp);
        close(state(&r, UnitId(0)).energy, energy);
    }
}

#[test]
fn reserve_enemies_cannot_take_a_living_boss_slot() {
    let mut s = fixture();
    s.mechanics.queue_capacity = Some(1);
    s.waves[0].push(unit(UnitId(2), 1.));
    let r = simulate(&s, 42).unwrap();
    let q = r.queue.unwrap();
    assert_eq!(q.active_slots, [Some(UnitId(1))]);
    assert_eq!(q.remaining_ids, [UnitId(2)]);
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.outcome, Outcome::Victory);
    assert_eq!(r.actions, 4);
}

#[test]
fn a_new_phase_changes_skills_without_restarting_the_attackers_clock() {
    let mut s = fixture();
    s.waves[0][0].stats.speed = 80.;
    s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].actions =
        Some(vec![action("new", vec![damage(123., Target::AllEnemies)])]);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 125.);
    close(state(&r, UnitId(0)).hp, 877.);
    close(state(&r, UnitId(1)).hp, 700.);
}

#[test]
fn two_bosses_can_change_phase_while_a_third_enemy_is_still_alive() {
    let mut s = fixture();
    s.waves[0].extend([unit(UnitId(2), 1.), unit(UnitId(3), 1.)]);
    s.waves[0][2].stats.max_hp = 5000.;
    s.waves[0][2].initial_hp = 5000.;
    s.mechanics
        .enemy_phases
        .insert(UnitId(2), vec![phase(350.)]);
    s.allies[0].actions[0].effects = vec![
        damage(1500., Target::AllEnemies),
        damage(100., Target::AllEnemies),
    ];
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::EnemyPhaseChanged,
        vec![reward(10.)],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 21.);
    close(state(&r, UnitId(1)).hp, 700.);
    close(state(&r, UnitId(2)).hp, 350.);
    close(state(&r, UnitId(3)).hp, 3400.);
    assert_eq!(state(&r, UnitId(3)).phase, 1);
}

#[test]
fn phase_can_keep_or_remove_existing_modifiers() {
    for clear in [false, true] {
        let mut s = fixture();
        let debuff = timed_status(
            &mut s,
            "mark",
            StatusKind::Debuff,
            3,
            &[],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.allies[0].actions[0].effects.insert(0, debuff);
        s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].clear_modifiers = clear;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            state(&r, UnitId(1))
                .modifiers
                .iter()
                .any(|m| m.id == "cw/status/mark"),
            !clear
        );
    }
}

#[test]
fn new_phase_restores_its_own_toughness_and_the_next_hit_uses_it() {
    let mut s = fixture();
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 7.);
    s.mechanics.max_toughness.insert(UnitId(1), 30.);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![battle_core::elements::Element::Thunder]);
    s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].toughness = Some(45.);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).toughness, 45.);
    s.max_actions = 2;
    s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].max_hp = 5000.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 5000. - 2. * 1500. * 0.9);
}

#[test]
fn phase_specifications_are_validated_even_when_unreachable() {
    for (owner, hp, toughness) in [
        (UnitId(0), 100., None),
        (UnitId(12), 100., None),
        (UnitId(1), 0., None),
        (UnitId(1), f64::NAN, None),
        (UnitId(1), 1., Some(-1.)),
    ] {
        let mut s = fixture();
        let mut p = phase(hp);
        p.toughness = toughness;
        s.mechanics.enemy_phases.insert(owner, vec![p]);
        assert!(
            battle_core::engine::BattleSession::new(&s, 42).is_err(),
            "{owner} {hp} {toughness:?}"
        );
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_does_not_lose_the_phase_actions_or_identity() {
    let mut s = fixture();
    s.max_actions = 2;
    s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].actions = Some(vec![idle()]);
    let bytes = serde_json::to_vec(&s).unwrap();
    let saved = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
    let run = |input| serde_json::to_value(simulate(input, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&saved.battle));
}

#[test]
fn a_manual_decision_sees_one_live_boss_in_the_new_phase() {
    use battle_core::engine::{BattleSession, BattleStep};
    let mut s = fixture();
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut phases = vec![];
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        let op = d.legal.first().cloned();
        if op.is_some() {
            let mut enemies = d.observation.units.iter().filter(|u| !u.ally);
            let boss = enemies.next().unwrap();
            assert_eq!(boss.id, UnitId(1));
            assert!(boss.alive && enemies.next().is_none());
            phases.push(boss.phase);
        }
        session.submit(id, op).unwrap();
    }
    assert_eq!(phases, [1, 2]);
}

#[test]
fn only_a_final_death_can_request_a_death_rattle() {
    let mut s = fixture();
    s.waves[0][0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("last", vec![damage(111., Target::AbilityTarget)])
    });
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::DeathRattle,
        vec![Effect::RequestDeathRattle {
            action: "last".into(),
        }],
    ));
    s.max_actions = 5;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 889.);
    assert_eq!(r.outcome, Outcome::Victory);
}

#[test]
fn opening_damage_can_change_phase_before_the_first_ordinary_turn() {
    let mut s = fixture();
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![damage(1200., Target::AllEnemies)],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 2.);
    close(state(&r, UnitId(1)).hp, 900.);
    assert_eq!(r.actions, 1);
}

#[test]
fn replacing_a_skill_list_drops_old_ultimates_and_registers_new_ones() {
    for new_ult in [false, true] {
        let mut s = fixture();
        let ult = Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("burst", vec![damage(55., Target::AllEnemies)])
        };
        let mut next = vec![idle()];
        if new_ult {
            next.push(ult);
            s.waves[0][0].initial_energy = 100.;
        } else {
            s.waves[0][0].actions.push(ult);
        }
        s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].actions = Some(next);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, if new_ult { 945. } else { 1000. });
        assert_eq!(state(&r, UnitId(1)).phase, if new_ult { 2 } else { 3 });
    }
}

#[test]
fn killing_a_minion_and_breaking_a_bar_yield_one_kill_and_one_phase_event() {
    let mut s = fixture();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.allies[0].actions[0].effects = vec![damage(1500., Target::AllEnemies)];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 17.);
    assert!(!state(&r, UnitId(2)).alive);
    assert!(state(&r, UnitId(1)).alive);
}

#[test]
fn clearing_a_speed_modifier_updates_the_actor_without_resetting_its_distance() {
    use battle_core::modifiers::Property;
    let mut s = fixture();
    let boost = timed_status(
        &mut s,
        "faster",
        StatusKind::Buff,
        3,
        &[Property::Bonus(
            battle_core::mechanics::attributes::Attribute::Speed,
        )],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .triggers
        .push(hook(UnitId(0), BattleEvent::BattleStart, vec![boost]));
    for (clear, speed) in [(false, 11.), (true, 10.)] {
        s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].clear_modifiers = clear;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).speed, speed);
        close(state(&r, UnitId(1)).remaining_distance, 8900.);
    }
}

#[test]
fn reporter_photo_validation_uses_the_final_inherited_action_list() {
    let mut s = fixture();
    s.mechanics
        .reporter_photos
        .insert(UnitId(1), "photo".into());
    let photo = Action {
        kind: ActionKind::FollowUp,
        ..action("photo", vec![damage(20., Target::AbilityTarget)])
    };
    s.waves[0][0].actions.push(photo.clone());
    s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].actions = Some(vec![idle()]);
    assert!(battle_core::engine::BattleSession::new(&s, 42).is_err());
    s.waves[0][0].actions.pop();
    s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].actions = Some(vec![idle(), photo]);
    s.max_actions = 5;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 980.);
}

#[test]
fn pending_enemy_follow_up_cannot_execute_a_different_action_at_the_same_index() {
    let follow = |name, amount| Action {
        kind: ActionKind::FollowUp,
        ..action(name, vec![damage(amount, Target::AllEnemies)])
    };
    for replace in [false, true] {
        let mut s = fixture();
        s.waves[0][0].actions.push(follow("old", 50.));
        let mut queue = hook(
            UnitId(0),
            BattleEvent::ActionStart,
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("old".into()),
                target: Target::AllEnemies,
            }],
        );
        queue.uses = 1;
        s.mechanics.triggers.push(queue);
        if replace {
            s.mechanics.enemy_phases.get_mut(&UnitId(1)).unwrap()[0].actions =
                Some(vec![idle(), follow("new", 130.)]);
        }
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, if replace { 1000. } else { 950. });
        assert_eq!(state(&r, UnitId(1)).phase, if replace { 3 } else { 2 });
    }
}

#[test]
fn a_phase_listener_can_finish_the_next_bar_without_losing_the_second_transition() {
    let mut s = fixture();
    let mut hit = hook(
        UnitId(0),
        BattleEvent::EnemyPhaseChanged,
        vec![damage(750., Target::EventTarget)],
    );
    hit.uses = 1;
    s.mechanics.triggers.push(hit);
    let r = simulate(&s, 42).unwrap();
    let boss = state(&r, UnitId(1));
    assert_eq!(boss.phase, 3);
    close(boss.hp, 900.);
    close(state(&r, UnitId(0)).energy, 2.);
}

#[test]
fn forced_phase_change_follows_action_end_and_precedes_both_queued_attacks() {
    let mut s = fixture();
    let hero = &mut s.allies[0];
    hero.actions.extend([
        Action {
            kind: ActionKind::FollowUp,
            ..action("follow", vec![damage(11., Target::AllEnemies)])
        },
        Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("burst", vec![damage(22., Target::AllEnemies)])
        },
    ]);
    // 先登记两次独立行动。末尾的伤害用来检测转阶段是否抢在 ActionEnd 之前。
    let mut end = hook(
        UnitId(0),
        BattleEvent::ActionEnd,
        vec![
            reward(100.),
            Effect::Request {
                kind: RequestKind::Ultimate,
                action: Some("burst".into()),
                target: Target::SelfUnit,
            },
            Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("follow".into()),
                target: Target::SelfUnit,
            },
            damage(99., Target::AllEnemies),
        ],
    );
    end.action = Some("strike".into());
    s.mechanics.triggers.push(end);
    for n in 1..=3 {
        s.max_actions = n;
        let r = simulate(&s, 42).unwrap();
        let boss = state(&r, UnitId(1));
        assert_eq!(boss.phase, 2);
        close(r.elapsed_av, 100.);
        match n {
            1 => close(boss.hp, 700.),
            2 => assert!([689., 678.].contains(&boss.hp)),
            _ => close(boss.hp, 667.),
        }
    }
}
