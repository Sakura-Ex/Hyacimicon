use crate::common::*;
use crate::support::feixiao::*;
use crate::support::lineup::{enemy_loss, next_decision, observed, play, play_steps};
use battle_core::{
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;

#[test]
fn basic_counts_half_and_skill_adds_a_separate_chase_on_the_selected_target() {
    let mut s = install(raw(Front, 2), build(BASE, 0.), 0);
    let basic = play(&s, &[(0, Basic, Some(SECOND_ENEMY))]);
    close(charge(&basic), 0.5);
    close(enemy_loss(&basic, 1), 10.);
    assert_eq!(basic.ally_skill_points, 4);
    s.max_actions = 2;
    let skill = play(&s, &[(0, Skill, Some(SECOND_ENEMY))]);
    close(charge(&skill), 1.);
    close(enemy_loss(&skill, 0), 0.);
    close(enemy_loss(&skill, 1), 20. + 11. * 1.6);
    assert_eq!(skill.ally_skill_points, 2);
}

#[test]
fn only_the_first_team_attack_per_own_turn_calls_a_chase() {
    let mut s = raw(Front, 2);
    s.allies[1].stats.speed = 250.;
    s.allies[1].actions = vec![action("strike", vec![damage(1., Target::AbilityTarget)])];
    s.max_actions = 6;
    let s = install(s, build(BASE, 0.), 0);
    let hit = (1, Basic, Some(SECOND_ENEMY));
    let r = play(&s, &[hit, hit, (0, Basic, Some(FIRST_ENEMY)), hit]);
    close(charge(&r), 3.);
    close(enemy_loss(&r, 1), 3. + 2. * 11. * 1.6);
    close(enemy_loss(&r, 0), 16.);
}

#[test]
fn a_second_eidolon_follow_up_earns_one_total_point() {
    let mut b = build(BASE, 0.);
    b.eidolons = 2;
    let mut s = install(raw(Front, 1), b, 0);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(FIRST_ENEMY))]);
    close(charge(&r), 1.5);
}

#[test]
fn flying_aureus_has_a_six_point_gate_and_a_twelve_point_cap() {
    for (start, ready) in [(5.5, false), (6., true), (12., true)] {
        let s = install(raw(Front, 1), build(BASE, start), 0);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next_decision(&mut session);
        close(observed(&d, FEIXIAO).ultimate_resource.unwrap(), start);
        assert_eq!(
            d.legal
                .iter()
                .any(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate),
            ready
        );
        let r = play(&s, &[(0, Basic, Some(FIRST_ENEMY))]);
        close(charge(&r), (start + 0.5).min(12.));
    }
}

#[test]
fn one_target_six_manual_choices_one_finisher_and_one_payment() {
    let s = install(raw(Front, 2), build(BASE, 12.), 0);
    let mut root = launch(&s);
    next_decision(&mut root);
    let child = root.fork().unwrap();
    let blade = combo(&s, child, 6, true);
    let axe = combo(&s, root, 6, false);
    close(enemy_loss(&blade, 0), 70.);
    close(enemy_loss(&axe, 0), 52.);
    for r in [&blade, &axe] {
        close(enemy_loss(r, 1), 0.);
        close(charge(r), 6.);
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn automatic_combo_can_reduce_non_wind_toughness_and_never_switches_target() {
    let mut b = build(BASE, 6.);
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(FIRST_ENEMY, 100.);
    s.mechanics.max_toughness.insert(FIRST_ENEMY, 100.);
    s.mechanics
        .natural_weaknesses
        .insert(FIRST_ENEMY, vec![Element::Fire]);
    let s = install(s, b, 0);
    let automatic = simulate(&s, 42).unwrap();
    close(state(&automatic, FIRST_ENEMY).toughness, 40.);
    let manual = combo(&s, launch(&s), 6, false);
    close(enemy_loss(&automatic, 0), enemy_loss(&manual, 0));
    let mut s = install(raw(Front, 2), build(BASE, 6.), 0);
    s.waves[0][0].initial_hp = 1.;
    let r = combo(&s, launch(&s), 1, true);
    assert!(!state(&r, FIRST_ENEMY).alive);
    close(enemy_loss(&r, 1), 0.);
    close(charge(&r), 0.);
}

#[test]
fn opening_trace_counts_a_missed_follow_up_but_not_an_already_used_one() {
    let mut b = build(BASE, 0.);
    b.traces.b1 = true;
    let s = install(raw(Front, 1), b.clone(), 0);
    let r = play(&s, &[(0, Basic, Some(FIRST_ENEMY))]);
    close(charge(&r), 4.);
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 150.;
    s.allies[1].actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
    s.max_actions = 3;
    let s = install(s, b, 0);
    let r = play(&s, &[(1, Basic, None), (0, Basic, Some(FIRST_ENEMY))]);
    close(charge(&r), 4.5);
}

#[test]
fn a_half_point_at_cap_returns_after_payment_and_does_not_count_the_ultimate() {
    let mut s = install(raw(Front, 1), build(BASE, 12.), 0);
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    loop {
        let d = next_decision(&mut session);
        if d.point == battle_core::decision::DecisionPoint::Insert {
            session.submit(d.id, None).unwrap();
            continue;
        }
        let basic = d
            .legal
            .into_iter()
            .find(|op| s.allies[0].actions[op.action].kind == Basic)
            .unwrap();
        session.submit_targeted(d.id, basic, FIRST_ENEMY).unwrap();
        break;
    }
    let d = next_decision(&mut session);
    close(observed(&d, FEIXIAO).ultimate_resource.unwrap(), 12.);
    let ult = d
        .legal
        .into_iter()
        .find(|op| s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap();
    session.submit_targeted(d.id, ult, FIRST_ENEMY).unwrap();
    for _ in 0..6 {
        let d = next_decision(&mut session);
        session.submit(d.id, Some(d.legal[0].clone())).unwrap();
    }
    let r = play_steps(&s, session, &[]);
    close(charge(&r), 6.5);
}

#[test]
fn technique_counts_one_attack_per_wave_and_caps_dragged_bonus() {
    for (dragged, ratio) in [(1., 2.), (3., 4.), (12., 10.)] {
        let mut b = build(BASE, 0.);
        b.technique = true;
        let mut s = raw(Front, 2);
        s.mechanics
            .dynamic_values
            .entry(FEIXIAO)
            .or_default()
            .insert("feixiao/dragged".into(), dragged);
        let s = install(s, b, 0);
        let r = play(&s, &[(0, Basic, Some(FIRST_ENEMY))]);
        close(enemy_loss(&r, 1), ratio * 10. * 2.);
        close(enemy_loss(&r, 0) - enemy_loss(&r, 1), 10.);
        close(charge(&r), 2.);
    }
}

#[test]
fn skill_attack_trace_and_fourth_eidolon_apply_at_different_times() {
    for (rank, speed) in [(3, 100.), (4, 108.)] {
        let mut b = build(BASE, 0.);
        b.traces.b3 = true;
        b.eidolons = rank;
        let mut s = raw(Front, 1);
        s.mechanics.base_attack.insert(FEIXIAO, 10.);
        s.mechanics.base_speed.insert(FEIXIAO, 100.);
        let mut s = install(s, b, 0);
        let first = play(&s, &[(0, Skill, Some(FIRST_ENEMY))]);
        close(enemy_loss(&first, 0), 20. * 1.48);
        close(state(&first, FEIXIAO).speed, 100.);
        s.max_actions = 2;
        let both = play(&s, &[(0, Skill, Some(FIRST_ENEMY))]);
        close(enemy_loss(&both, 0), (20. + 11. * 1.6) * 1.48);
        let unit = state(&both, FEIXIAO);
        close(unit.speed, speed);
        let buff = unit.modifiers.iter().find(|m| m.id == "feixiao/speed");
        assert_eq!(buff.is_some(), rank == 4);
        if let Some(m) = buff {
            assert_eq!(m.remaining_ticks, Some(2));
        }
    }
}

#[test]
fn first_eidolon_stacks_once_per_choice_and_caps_before_the_finisher() {
    let mut b = build(BASE, 6.);
    b.eidolons = 1;
    let s = install(raw(Front, 2), b, 0);
    let r = combo(&s, launch(&s), 6, true);
    for key in ["feixiao/remaining", "feixiao/ultimate_stacks"] {
        assert!(!s.mechanics.dynamic_values[&FEIXIAO].contains_key(&key.into()));
        close(state(&r, FEIXIAO).dynamic_values[&key.into()], 0.);
    }
    close(
        enemy_loss(&r, 0),
        9. * (1. + 1.1 + 1.2 + 1.3 + 1.4 + 1.5) + 16. * 1.5,
    );
}

#[test]
fn a_skill_kill_retargets_the_chase_to_the_next_wave() {
    let mut s = raw(Front, 2);
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 1.;
    s.max_actions = 2;
    let s = install(s, build(BASE, 0.), 0);
    let r = play(&s, &[(0, Skill, Some(FIRST_ENEMY))]);
    close(enemy_loss(&r, 1), 11. * 1.6);
    close(charge(&r), 1.);
}

#[test]
fn an_ultimate_killing_the_first_phase_does_not_hit_the_next_one_or_its_neighbor() {
    let mut s = raw(Front, 2);
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.enemy_phases.insert(
        FIRST_ENEMY,
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    let s = install(s, build(BASE, 6.), 0);
    let r = combo(&s, launch(&s), 1, true);
    assert_eq!(state(&r, FIRST_ENEMY).phase, 2);
    close(state(&r, FIRST_ENEMY).hp, 1000.);
    close(enemy_loss(&r, 1), 0.);
}

#[test]
fn automatic_rechecks_break_after_the_first_hit() {
    let mut b = build(BASE, 6.);
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(FIRST_ENEMY, 10.);
    s.mechanics.max_toughness.insert(FIRST_ENEMY, 10.);
    s.mechanics
        .natural_weaknesses
        .insert(FIRST_ENEMY, vec![Element::Fire]);
    let s = install(s, b, 0);
    let automatic = simulate(&s, 42).unwrap();
    let axe_only = combo(&s, launch(&s), 6, false);
    close(state(&automatic, FIRST_ENEMY).toughness, 0.);
    close(
        enemy_loss(&automatic, 0) - enemy_loss(&axe_only, 0),
        5. * 3.,
    );
}
