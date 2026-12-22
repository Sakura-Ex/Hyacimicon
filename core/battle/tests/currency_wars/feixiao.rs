use super::{
    add_elements, build_at, enemy_loss, next_decision, observed, play, play_steps, quantum_scene,
};
use crate::common::*;
use battle_core::{
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const BASE: u32 = 1220;
const S2: u32 = 122002;
const MERIT: &str = "feixiao/merit";

fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(vec![(unit("fei", 100.), Front), (unit("ally", 1.), row)], n);
    add_elements(&mut s, &[Element::Wind]);
    s.ally_skill_points.initial = 3;
    s
}
fn install(mut s: Scenario, b: CharacterBuild, merit: u32) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(
        &[b],
        TeamBuild {
            feixiao_merit: merit,
            ..Default::default()
        },
    )
    .unwrap();
    s
}
fn build(id: u32, start: f64) -> CharacterBuild {
    build_at("fei", id, Some(start))
}
fn charge(r: &BattleResult) -> f64 {
    state(r, "fei").ultimate_resource.unwrap()
}

#[test]
fn basic_counts_half_and_skill_adds_a_separate_chase_on_the_selected_target() {
    let mut s = install(raw(Front, 2), build(BASE, 0.), 0);
    let basic = play(&s, &[(0, Basic, Some("f1"))]);
    close(charge(&basic), 0.5);
    close(enemy_loss(&basic, 1), 10.);
    assert_eq!(basic.ally_skill_points, 4);
    s.max_actions = 2;
    let skill = play(&s, &[(0, Skill, Some("f1"))]);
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
    let hit = (1, Basic, Some("f1"));
    let r = play(&s, &[hit, hit, (0, Basic, Some("f0")), hit]);
    close(charge(&r), 3.);
    close(enemy_loss(&r, 1), 3. + 2. * 11. * 1.6);
    close(enemy_loss(&r, 0), 16.);
}

#[test]
fn attack_groups_and_enemy_count_do_not_multiply_flying_aureus() {
    for (row, points) in [(Front, 0.5), (Back, 1.)] {
        let mut s = raw(row, 3);
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![action(
            "double",
            vec![
                damage(1., Target::AllEnemies),
                Effect::AttackFinish,
                damage(2., Target::AllEnemies),
                Effect::AttackFinish,
            ],
        )];
        let s = install(s, build(S2, 0.), 0);
        let r = simulate(&s, 42).unwrap();
        close(charge(&r), points);
    }
}

#[test]
fn a_second_eidolon_follow_up_earns_one_total_point() {
    let mut b = build(BASE, 0.);
    b.eidolons = 2;
    let mut s = install(raw(Front, 1), b, 0);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some("f0"))]);
    close(charge(&r), 1.5);
}

#[test]
fn flying_aureus_has_a_six_point_gate_and_a_twelve_point_cap() {
    for (start, ready) in [(5.5, false), (6., true), (12., true)] {
        let s = install(raw(Front, 1), build(BASE, start), 0);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next_decision(&mut session);
        close(observed(&d, "fei").ultimate_resource.unwrap(), start);
        assert_eq!(
            d.legal
                .iter()
                .any(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate),
            ready
        );
        let r = play(&s, &[(0, Basic, Some("f0"))]);
        close(charge(&r), (start + 0.5).min(12.));
    }
}

#[test]
fn inactive_back_row_neither_acts_nor_collects_merit() {
    let s = quantum_scene(
        vec![(unit("fei", 100.), Back), (unit("ally", 120.), Front)],
        1,
    );
    let s = install(s, build(S2, 0.), 30);
    assert!(!s.is_participant(0));
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "fei").dynamic_values.contains_key(MERIT));
}

#[test]
fn mixed_automatic_battles_replay_in_either_build_order() {
    for stars in 1..=3 {
        for rank in 0..=6 {
            let mut s = quantum_scene(
                vec![
                    (unit("fei", 104.), Front),
                    (unit("k", 98.), Front),
                    (unit("luo", 94.), Back),
                ],
                3,
            );
            s.max_actions = 26;
            let mut party = [
                CharacterBuild::new("fei", S2),
                CharacterBuild::new("k", 100502),
                CharacterBuild::new("luo", 120302),
            ];
            party[0].stars = stars;
            party[0].eidolons = rank;
            let mut other = s.clone();
            s.install_lineup(&party, TeamBuild::default()).unwrap();
            party.reverse();
            other.install_lineup(&party, TeamBuild::default()).unwrap();
            for seed in [1, 42] {
                let a = simulate(&s, seed).unwrap();
                let b = simulate(&other, seed).unwrap();
                assert!(state(&a, "fei").dynamic_values[MERIT] >= 1.);
                close(a.elapsed_av, b.elapsed_av);
                assert_eq!(a.ally_skill_points, b.ally_skill_points);
                for id in ["fei", "k", "luo", "f0", "f1", "f2"] {
                    close(state(&a, id).hp, state(&b, id).hp);
                    assert_eq!(state(&a, id).dynamic_values, state(&b, id).dynamic_values);
                }
            }
        }
    }
}

fn launch(s: &Scenario) -> BattleSession<'_> {
    let mut session = BattleSession::new(s, 42).unwrap();
    let d = next_decision(&mut session);
    assert_eq!(d.point, battle_core::decision::DecisionPoint::Insert);
    let op = d
        .legal
        .into_iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap();
    session.submit_targeted(d.id, op, "f0").unwrap();
    session
}

fn combo(s: &Scenario, mut session: BattleSession<'_>, count: usize, blade: bool) -> BattleResult {
    let rule = &s.mechanics.combo_sequences["fei"];
    let name = if blade { &rule.broken } else { &rule.intact };
    for i in 1..=count {
        let d = next_decision(&mut session);
        assert_eq!(d.point, battle_core::decision::DecisionPoint::SegmentTarget);
        assert_eq!(d.observation.segment_index, Some(i));
        assert_eq!(d.legal.len(), 2);
        assert!(d.legal.iter().all(|op| op.actor == 0));
        close(d.observation.now, 0.);
        let op = d
            .legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].id == *name)
            .unwrap()
            .clone();
        if i == 1 {
            assert!(session.submit_targeted(d.id, op.clone(), "f1").is_err());
        }
        session.submit(d.id, Some(op)).unwrap();
    }
    let r = play_steps(s, session, &[]);
    assert_eq!(r.actions, 1);
    close(r.elapsed_av, 0.);
    r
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
    s.mechanics.toughness.insert("f0".into(), 100.);
    s.mechanics.max_toughness.insert("f0".into(), 100.);
    s.mechanics
        .natural_weaknesses
        .insert("f0".into(), vec![Element::Fire]);
    let s = install(s, b, 0);
    let automatic = simulate(&s, 42).unwrap();
    close(state(&automatic, "f0").toughness, 40.);
    let manual = combo(&s, launch(&s), 6, false);
    close(enemy_loss(&automatic, 0), enemy_loss(&manual, 0));
    let mut s = install(raw(Front, 2), build(BASE, 6.), 0);
    s.waves[0][0].initial_hp = 1.;
    let r = combo(&s, launch(&s), 1, true);
    assert!(!state(&r, "f0").alive);
    close(enemy_loss(&r, 1), 0.);
    close(charge(&r), 0.);
}

#[test]
fn merit_thresholds_change_only_the_next_ultimate() {
    for (merit, count, all) in [
        (0, 6, false),
        (19, 6, false),
        (20, 9, false),
        (59, 9, false),
        (60, 9, true),
        (119, 9, true),
        (120, 15, true),
    ] {
        let s = install(raw(Front, 3), build(S2, 6.), merit);
        let r = combo(&s, launch(&s), count, true);
        close(state(&r, "fei").dynamic_values[MERIT], f64::from(merit + 1));
        close(charge(&r), 0.);
        assert!(enemy_loss(&r, 1) > 0.);
        assert_eq!(enemy_loss(&r, 2) > 0., all);
    }
}

#[test]
fn consecutive_ultimates_read_updated_merit_in_the_same_battle() {
    use battle_core::decision::DecisionPoint::{Insert, SegmentTarget};
    for (merit, first, second) in [(19, 6, 9), (59, 9, 9), (119, 9, 15), (121, 15, 15)] {
        let mut s = install(raw(Front, 3), build(S2, 12.), merit);
        s.max_actions = 2;
        let mut session = launch(&s);
        let mut first_loss = 0.;
        for (cast, segments) in [first, second].into_iter().enumerate() {
            if cast == 1 {
                let d = next_decision(&mut session);
                assert_eq!(d.point, Insert);
                close(
                    observed(&d, "fei").dynamic_values[MERIT],
                    f64::from(merit + 1),
                );
                first_loss = s.waves[0][0].stats.max_hp - observed(&d, "f0").hp;
                let op = d
                    .legal
                    .into_iter()
                    .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
                    .unwrap();
                session.submit_targeted(d.id, op, "f0").unwrap();
            }
            for i in 1..=segments {
                let d = next_decision(&mut session);
                assert_eq!(d.point, SegmentTarget);
                assert_eq!(d.observation.segment_index, Some(i));
                session.submit(d.id, Some(d.legal[0].clone())).unwrap();
            }
        }
        let r = play_steps(&s, session, &[]);
        close(charge(&r), 0.);
        close(state(&r, "fei").dynamic_values[MERIT], f64::from(merit + 2));
        if merit == 59 {
            assert!(enemy_loss(&r, 2) > 0.);
        }
        if merit == 121 {
            assert!(enemy_loss(&r, 0) > first_loss * 2.);
        }
    }
}

#[test]
fn opening_trace_counts_a_missed_follow_up_but_not_an_already_used_one() {
    let mut b = build(BASE, 0.);
    b.traces.b1 = true;
    let s = install(raw(Front, 1), b.clone(), 0);
    let r = play(&s, &[(0, Basic, Some("f0"))]);
    close(charge(&r), 4.);
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 150.;
    s.allies[1].actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
    s.max_actions = 3;
    let s = install(s, b, 0);
    let r = play(&s, &[(1, Basic, None), (0, Basic, Some("f0"))]);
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
        session.submit_targeted(d.id, basic, "f0").unwrap();
        break;
    }
    let d = next_decision(&mut session);
    close(observed(&d, "fei").ultimate_resource.unwrap(), 12.);
    let ult = d
        .legal
        .into_iter()
        .find(|op| s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap();
    session.submit_targeted(d.id, ult, "f0").unwrap();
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
            .entry("fei".into())
            .or_default()
            .insert("feixiao/dragged".into(), dragged);
        let s = install(s, b, 0);
        let r = play(&s, &[(0, Basic, Some("f0"))]);
        close(enemy_loss(&r, 1), ratio * 10. * 2.);
        close(enemy_loss(&r, 0) - enemy_loss(&r, 1), 10.);
        close(charge(&r), 2.);
    }
}

#[test]
fn skill_attack_trace_and_fourth_eidolon_apply_at_different_times() {
    let mut b = build(BASE, 0.);
    b.traces.b3 = true;
    b.eidolons = 4;
    let mut s = raw(Front, 1);
    s.mechanics.base_attack.insert("fei".into(), 10.);
    s.mechanics.base_speed.insert("fei".into(), 100.);
    let mut s = install(s, b, 0);
    let first = play(&s, &[(0, Skill, Some("f0"))]);
    close(enemy_loss(&first, 0), 20. * 1.48);
    close(state(&first, "fei").speed, 100.);
    s.max_actions = 2;
    let both = play(&s, &[(0, Skill, Some("f0"))]);
    close(enemy_loss(&both, 0), (20. + 11. * 1.6) * 1.48);
    close(state(&both, "fei").speed, 108.);
}

#[test]
fn star_gifts_select_segments_without_becoming_permanent_merit() {
    for (stars, initial, segments) in [(1, 19, 6), (2, 9, 6), (2, 10, 9), (3, 0, 9), (3, 90, 15)] {
        let mut b = build(S2, 6.);
        b.stars = stars;
        let s = install(raw(Front, 3), b, initial);
        let r = combo(&s, launch(&s), segments, true);
        close(
            state(&r, "fei").dynamic_values[MERIT],
            f64::from(initial + 1),
        );
    }
}

#[test]
fn every_two_merits_above_general_increase_damage_once() {
    let cast = |merit| {
        let s = install(raw(Front, 3), build(S2, 6.), merit);
        combo(&s, launch(&s), 15, true)
    };
    let cap = cast(120);
    let odd = cast(121);
    let even = cast(122);
    for i in 0..3 {
        close(enemy_loss(&cap, i), enemy_loss(&odd, i));
        close(
            enemy_loss(&even, i) - enemy_loss(&cap, i),
            10. * 1.5 * 1.25 * 0.02 * 16.,
        );
    }
    close(enemy_loss(&cap, 0), 10. * 1.5 * 1.25 * (0.9 * 15. + 1.6));
    close(enemy_loss(&cap, 1), 10. * 1.5 * 1.25 * 0.6 * 16.);
}

#[test]
fn first_eidolon_stacks_once_per_choice_and_caps_before_the_finisher() {
    let mut b = build(BASE, 6.);
    b.eidolons = 1;
    let s = install(raw(Front, 2), b, 0);
    let r = combo(&s, launch(&s), 6, true);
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
    let r = play(&s, &[(0, Skill, Some("f0"))]);
    close(enemy_loss(&r, 1), 11. * 1.6);
    close(charge(&r), 1.);
}

#[test]
fn an_ultimate_killing_the_first_phase_does_not_hit_the_next_one_or_its_neighbor() {
    let mut s = raw(Front, 2);
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.enemy_phases.insert(
        "f0".into(),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    let s = install(s, build(BASE, 6.), 0);
    let r = combo(&s, launch(&s), 1, true);
    assert_eq!(state(&r, "f0").phase, 2);
    close(state(&r, "f0").hp, 1000.);
    close(enemy_loss(&r, 1), 0.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn restored_combo_locks_a_nonfirst_target_and_excludes_it_from_secondary_damage() {
    let s = install(raw(Front, 3), build(S2, 6.), 60);
    let s: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next_decision(&mut session);
    let op = d
        .legal
        .into_iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap();
    session.submit_targeted(d.id, op, "f1").unwrap();
    let r = combo(&s, session, 9, true);
    let base = 10. * 1.5 * 1.25;
    close(enemy_loss(&r, 1), base * (9. * 0.9 + 1.6));
    for i in [0, 2] {
        close(enemy_loss(&r, i), base * 10. * 0.6);
    }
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
    s.mechanics.toughness.insert("f0".into(), 10.);
    s.mechanics.max_toughness.insert("f0".into(), 10.);
    s.mechanics
        .natural_weaknesses
        .insert("f0".into(), vec![Element::Fire]);
    let s = install(s, b, 0);
    let automatic = simulate(&s, 42).unwrap();
    let axe_only = combo(&s, launch(&s), 6, false);
    close(state(&automatic, "f0").toughness, 0.);
    close(
        enemy_loss(&automatic, 0) - enemy_loss(&axe_only, 0),
        5. * 3.,
    );
}
