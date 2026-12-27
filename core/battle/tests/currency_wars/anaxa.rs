//! 057 那刻夏。用固定攻击力和天然弱点数区分施放、逐段命中与额外战技。
use super::{add_elements, build_at, enemy_loss as loss, play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;
use Element::{Fire, Ice, Imaginary, Physical, Quantum, Thunder, Wind};
const ALL: [Element; 7] = [Wind, Ice, Fire, Thunder, Physical, Quantum, Imaginary];
const A: UnitId = UnitId(0);
const E: UnitId = UnitId(1);
const BASE: u32 = 1405;
const S2: u32 = 140502;

fn build(id: u32) -> CharacterBuild {
    let mut b = build_at(A, id, Some(0.));
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    b
}
fn raw(counts: &[usize]) -> Scenario {
    let mut s = quantum_scene(vec![(unit(A, 100.), Front)], counts.len());
    add_elements(&mut s, &ALL);
    for (f, &count) in s.waves[0].iter_mut().zip(counts) {
        f.stats.toughness_broken = false;
        s.mechanics.toughness.insert(f.id, 500.);
        s.mechanics.max_toughness.insert(f.id, 500.);
        s.mechanics
            .natural_weaknesses
            .insert(f.id, ALL[..count].to_vec());
    }
    s.max_actions = 10;
    s.max_av = 150.;
    s.ally_skill_points.initial = 3;
    s
}
fn setup(mut s: Scenario, b: CharacterBuild, t: TeamBuild) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup(&[b], t).unwrap();
    s
}
fn scene(counts: &[usize], b: CharacterBuild) -> Scenario {
    setup(raw(counts), b, TeamBuild::default())
}
fn weak(r: &BattleResult, i: usize) -> usize {
    state(r, UnitId(i + 1))
        .weaknesses
        .as_ref()
        .unwrap()
        .all
        .len()
}
fn cast(s: &Scenario, kind: ActionKind) -> BattleResult {
    play(s, &[(0, kind, Some(E))])
}

#[test]
fn basic_applies_one_missing_type_after_damage_and_restores_one_point() {
    let r = cast(&scene(&[0, 2], build(BASE)), Basic);
    close(loss(&r, 0), 9.);
    close(state(&r, E).toughness, 500.);
    assert_eq!((weak(&r, 0), weak(&r, 1)), (1, 2));
    close(state(&r, A).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn one_skill_prioritizes_every_unhit_enemy_and_halves_bounce_toughness() {
    let s = scene(&[1; 5], build(BASE));
    let r = play(&s, &[(0, Skill, Some(UnitId(4)))]);
    for i in 0..5 {
        close(loss(&r, i), 7. * 2. * 0.9);
        assert_eq!(weak(&r, i), 2);
        close(
            state(&r, UnitId(i + 1)).toughness,
            if i == 3 { 490. } else { 495. },
        );
    }
    close(state(&r, A).energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn reaching_five_during_basic_only_qualifies_the_next_cast() {
    let mut s = scene(&[4], build(BASE));
    let first = cast(&s, Basic);
    close(state(&first, A).energy, 20.);
    assert_eq!(weak(&first, 0), 5);
    close(loss(&first, 0), 9.);
    s.max_av = 210.;
    let r = play(&s, &[(0, Basic, Some(E)), (0, Basic, Some(E))]);
    close(state(&r, A).energy, 70.);
    close(state(&r, E).toughness, 450.);
    assert_eq!(r.ally_skill_points, 5);
}
#[test]
fn disclosure_uses_initial_primary_not_a_disclosed_bounce_target() {
    let r = cast(&scene(&[1, 5], build(BASE)), Skill);
    close(state(&r, A).energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn free_skill_repeats_once_even_when_all_seven_types_are_present() {
    let r = cast(&scene(&[7], build(BASE)), Skill);
    close(state(&r, A).energy, 60.);
    close(state(&r, E).toughness, 440.);
    close(loss(&r, 0), 7. * 10. * 1.5 * 0.9);
    assert_eq!(weak(&r, 0), 7);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn single_target_gains_a_missing_weakness_on_every_hit() {
    let r = cast(&scene(&[1], build(BASE)), Skill);
    assert_eq!(weak(&r, 0), 6);
    close(state(&r, E).toughness, 470.);
    close(loss(&r, 0), 7. * (4. * 1.2 + 1.5) * 0.9);
    close(state(&r, A).energy, 30.);
}
#[test]
fn defeated_primary_redirects_the_free_skill_to_a_survivor() {
    let mut s = raw(&[5, 1]);
    s.waves[0][0].initial_hp = 1.;
    let r = cast(&setup(s, build(BASE), TeamBuild::default()), Basic);
    close(state(&r, E).hp, 0.);
    close(state(&r, UnitId(2)).toughness, 470.);
    assert_eq!(weak(&r, 1), 6);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn ultimate_applies_all_weaknesses_before_its_own_wind_damage() {
    let mut b = build(BASE);
    b.initial_energy = Some(140.);
    let mut s = scene(&[0, 2], b);
    s.max_actions = 1;
    let r = play(&s, &[(0, Ultimate, None)]);
    for i in 0..2 {
        assert_eq!(weak(&r, i), 7);
        close(state(&r, UnitId(i + 1)).toughness, 480.);
        close(loss(&r, i), 16. * 1.3 * 0.9);
    }
    close(state(&r, A).energy, 5.);
}
#[test]
fn start_energy_requires_absence_of_disclosure_across_the_field() {
    for (count, energy) in [(4, 60.), (5, 30.)] {
        let mut b = build(BASE);
        b.traces.b1 = true;
        let r = cast(&scene(&[1, count], b), Basic);
        close(state(&r, A).energy, energy);
    }
}
#[test]
fn first_rank_refunds_only_the_first_skill_in_a_battle() {
    let mut b = build(BASE);
    b.eidolons = 1;
    let mut s = scene(&[5], b);
    s.max_av = 210.;
    let r = play(&s, &[(0, Skill, Some(E)), (0, Skill, Some(E))]);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn second_rank_implants_on_each_spawn_and_reduces_resistance() {
    let mut b = build(BASE);
    b.eidolons = 2;
    let r = cast(&scene(&[1, 2], b), Basic);
    assert_eq!((weak(&r, 0), weak(&r, 1)), (3, 3));
    close(loss(&r, 0), 9. * 1.2);
}

fn carried(layers: u32) -> TeamBuild {
    TeamBuild {
        anaxa_magic_layers: layers,
        ..Default::default()
    }
}
fn layers(r: &BattleResult) -> f64 {
    state(r, A).dynamic_values[&"anaxa.magic_layers".into()]
}
fn remainder(r: &BattleResult) -> f64 {
    state(r, A).dynamic_values[&"anaxa.skill_count".into()]
}
#[test]
fn star_parameters_and_pursuit_steps_match_each_other() {
    for (stars, ratio, aura, combo) in [
        (1, 0.7, 0.3, 0.05),
        (2, 0.875, 0.4, 0.1),
        (3, 1.26, 0.5, 0.15),
        (4, 1.96, 0.6, 0.2),
    ] {
        let mut b = build(S2);
        b.stars = stars;
        let fire = |v| cast(&setup(raw(&[0; 5]), b.clone(), carried(v)), Skill);
        let before = fire(4);
        let after = fire(5);
        let twice = fire(10);
        let total = |r: &BattleResult| (0..5).map(|i| loss(r, i)).sum::<f64>();
        let delta = 10. * ratio * (1. + aura) * 0.9 * 1.5 * (1. + 0.6 * f64::from(stars - 1));
        close(total(&after) - total(&before), delta);
        close(total(&twice) - total(&before), 2. * delta);
        close(
            state(&after, A).dynamic_values[&CURRENCY_WARS_BASE_COMBO_RATE.into()],
            combo,
        );
        close(layers(&after), 5.);
        close(remainder(&after), 1.);
        for i in 0..5 {
            assert_eq!(weak(&after, i), 1);
        }
    }
}
#[test]
fn extra_skill_crosses_the_fifth_layer_before_its_own_pursuit() {
    let fire = |v| cast(&setup(raw(&[7]), build(S2), carried(v)), Skill);
    let no = fire(3);
    let one = fire(4);
    let three = fire(9);
    close(layers(&one), 5.);
    close(remainder(&one), 0.);
    close(layers(&three), 10.);
    close(state(&three, A).energy, 60.);
    let delta = 7. * 1.6 * 0.9 * 1.5;
    close(loss(&one, 0) - loss(&no, 0), delta);
    close(loss(&three, 0) - loss(&no, 0), 3. * delta);
}
#[test]
fn only_permanent_magic_survives_between_battles() {
    let s = setup(raw(&[1]), build(S2), carried(4));
    let r = cast(&s, Skill);
    close(remainder(&r), 1.);
    let next = setup(raw(&[1]), build(S2), carried(layers(&r) as u32));
    let basic = cast(&next, Basic);
    close(remainder(&basic), 0.);
    let again = cast(&next, Skill);
    close(layers(&again), 4.);
    close(remainder(&again), 1.);
}
#[test]
fn s2_ultimate_neither_advances_magic_nor_deals_pursuit() {
    let mut b = build(S2);
    b.initial_energy = Some(140.);
    let fire = |v| {
        let mut s = setup(raw(&[1]), b.clone(), carried(v));
        s.max_actions = 1;
        play(&s, &[(0, Ultimate, None)])
    };
    let r = fire(10);
    close(loss(&r, 0), loss(&fire(0), 0));
    close(layers(&r), 10.);
    close(remainder(&r), 0.);
}
#[test]
fn chimera_skill_bonus_does_not_amplify_pursuit() {
    for (stars, team, own) in [(1, 0.16, 0.2), (2, 0.32, 0.4), (3, 0.48, 0.8)] {
        let fire = |v| {
            let mut input = carried(v);
            input.anaxa_chimera_stars = stars;
            setup(raw(&[1]), build(S2), input)
        };
        let s = fire(0);
        close(s.mechanics.currency_wars[0].basic_bonus, team);
        close(s.mechanics.currency_wars[0].skill_bonus, team + own);
        let base = cast(&s, Skill);
        let extra = cast(&fire(5), Skill);
        close(loss(&extra, 0) - loss(&base, 0), 7. * 1.6 * 0.9 * 1.5);
        let plain = cast(&scene(&[1], build(S2)), Skill);
        close(loss(&base, 0), loss(&plain, 0) * (1. + team + own));
    }
}
#[test]
fn invalid_chimera_can_be_retried_without_residual_panel_bonuses() {
    let mut s = raw(&[1]);
    let mut t = carried(0);
    t.anaxa_chimera_stars = 4;
    super::rejected_install(&mut s, |s| s.install_lineup(&[build(S2)], t));
    s.install_lineup(&[build(S2)], carried(0)).unwrap();
    close(s.mechanics.currency_wars[0].skill_bonus, 0.);
}
#[test]
fn technique_supplies_wind_at_entry_even_when_the_target_has_no_weakness() {
    let mut b = build(BASE);
    b.technique = true;
    let r = cast(&scene(&[0, 0], b), Basic);
    close(state(&r, E).toughness, 490.);
    assert!(state(&r, UnitId(2))
        .weaknesses
        .as_ref()
        .unwrap()
        .attached
        .contains(&Wind));
}
#[test]
fn no_points_still_allows_a_free_skill_after_basic() {
    let mut s = scene(&[5], build(BASE));
    s.ally_skill_points.initial = 0;
    let r = cast(&s, Basic);
    close(state(&r, A).energy, 50.);
    assert_eq!(r.ally_skill_points, 1);
}

#[test]
fn defense_ignore_counts_unique_types_on_the_victim_before_the_hit() {
    for n in 1..=4 {
        let mut b = build(BASE);
        b.traces.b3 = true;
        let mut s = raw(&[n, 7]);
        s.waves[0][0].stats.defense = 210.;
        let r = cast(&setup(s, b, carried(0)), Basic);
        close(loss(&r, 0), 9. / (2. - 0.04 * n as f64));
    }
}
#[test]
fn sublimation_expires_at_enemy_turn_start_but_the_hit_implant_remains() {
    let mut s = raw(&[0]);
    s.waves[0][0].stats.speed = 150.;
    s.max_av = 80.;
    let mut b = build(BASE);
    b.initial_energy = Some(140.);
    let r = play(&setup(s, b, carried(0)), &[(0, Ultimate, None)]);
    assert_eq!(weak(&r, 0), 1);
    assert!(state(&r, E)
        .modifiers
        .iter()
        .all(|m| !matches!(m.id.as_str(), "anaxa.sublimation" | "anaxa.control")));
}
#[test]
fn mixed_erudition_and_technique_use_the_actual_initiator_in_both_orders() {
    for reverse in [false, true] {
        let mut s = quantum_scene(vec![(unit(A, 100.), Front), (unit(E, 1.), Front)], 1);
        s.mechanics.currency_wars.clear();
        add_elements(&mut s, &ALL);
        let foe = UnitId(2);
        s.mechanics.natural_weaknesses.insert(foe, vec![]);
        let mut a = build(BASE);
        a.technique = true;
        a.traces.b2 = true;
        a.break_damage = None;
        let mut team = [a, build_at(E, 1204, Some(0.))];
        if reverse {
            team.reverse();
        }
        s.install_lineup(
            &team,
            TeamBuild {
                initiator: Some(E),
                ..Default::default()
            },
        )
        .unwrap();
        let r = play(&s, &[(0, Basic, Some(foe))]);
        assert!(state(&r, foe)
            .weaknesses
            .as_ref()
            .unwrap()
            .attached
            .contains(&Thunder));
        for id in [A, E] {
            assert!(state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id == "anaxa.erudition"));
        }
    }
}
#[test]
fn anaxa_in_back_row_contributes_no_skill_or_aura() {
    let mut s = quantum_scene(
        vec![(unit(A, 100.), BattleRow::Back), (unit(E, 110.), Front)],
        1,
    );
    add_elements(&mut s, &ALL);
    s.install_lineup_with_fixed_allies(&[build(S2)], carried(10))
        .unwrap();
    assert!(!s.is_participant(0));
    let r = battle_core::engine::simulate(&s, 42).unwrap();
    assert!(!state(&r, E)
        .modifiers
        .iter()
        .any(|m| m.id == "anaxa.s2.team_damage"));
}
#[test]
fn seeded_auto_replay_preserves_damage_and_permanent_layers_across_ranks() {
    for rank in 0..=6 {
        let mut b = build(S2);
        b.eidolons = rank;
        b.traces = Traces {
            b1: true,
            b2: true,
            b3: true,
        };
        let s = setup(raw(&[5, 5, 5]), b, carried(9));
        let run = || battle_core::engine::simulate(&s, 42).unwrap();
        let first = run();
        let second = run();
        close(layers(&first), 10.);
        close(layers(&second), 10.);
        for i in 0..3 {
            close(loss(&first, i), loss(&second, i));
            assert_eq!(weak(&first, i), weak(&second, i));
        }
        if rank >= 4 {
            assert!(state(&first, A)
                .modifiers
                .iter()
                .any(|m| m.id == "anaxa.attack" && m.stacks == 2));
        }
    }
}
#[test]
fn candidate_binding_rejects_duplicate_elements_and_invalid_weights() {
    for (names, weight) in [
        (vec!["anaxa.fire", "anaxa.fire"], 1),
        (vec!["anaxa.sublimation"], 1),
        (vec!["anaxa.fire", "anaxa.wind"], u32::MAX),
        (vec![], 1),
    ] {
        let mut s = scene(&[1], build(BASE));
        s.allies[0].actions[0]
            .effects
            .push(Effect::ImplantRandomWeakness {
                target: Target::AbilityTarget,
                modifiers: names.into_iter().map(String::from).collect(),
                missing_weight: weight,
                attached_weight: 1,
            });
        assert!(battle_core::engine::BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn auto_prefers_a_disclosed_primary_when_health_and_wind_are_equal() {
    for counts in [[1, 5], [5, 1]] {
        let s = scene(&counts, build(BASE));
        let r = battle_core::engine::simulate(&s, 42).unwrap();
        close(state(&r, A).energy, 60.);
    }
}
#[test]
fn rank_six_combines_both_trace_paths_and_the_independent_multiplier() {
    let fire = |rank| {
        let mut b = build(BASE);
        b.eidolons = rank;
        b.traces.b2 = true;
        let mut s = raw(&[0]);
        s.allies[0].stats.crit_rate = 1.;
        cast(&setup(s, b, carried(0)), Basic)
    };
    close(loss(&fire(6), 0), loss(&fire(5), 0) * 1.5 * 1.3);
}

#[test]
fn basic_and_skill_select_their_own_level_across_the_growth_breakpoint() {
    for (basic, skill, direct, hit) in [
        (2, 6, 0.6, 0.525),
        (3, 7, 0.7, 0.56875),
        (4, 8, 0.8, 0.6125),
    ] {
        let mut b = build(BASE);
        b.levels.basic = basic;
        b.levels.skill = skill;
        b.levels.talent = 1;
        let s = scene(&[1; 5], b);
        let normal = cast(&s, Basic);
        close(loss(&normal, 0), 9. * direct);
        let bounce = cast(&s, Skill);
        for i in 0..5 {
            close(loss(&bounce, i), 9. * 2. * hit);
        }
    }
}

#[test]
fn automatic_skill_gate_tracks_the_active_erudition_bonus_not_the_roster_order() {
    for (rank, count, points, expected) in [
        (0, 1, 2, Skill),
        (0, 2, 2, Basic),
        (0, 2, 3, Skill),
        (6, 2, 2, Skill),
    ] {
        for reversed in [false, true] {
            let mut units = vec![(unit(A, 100.), Front)];
            let mut b = build(BASE);
            b.traces.b2 = true;
            b.break_damage = None;
            b.eidolons = rank;
            let mut team = vec![b];
            if count == 2 {
                units.push((unit(E, 1.), Front));
                team.push(build_at(E, 1204, Some(0.)));
            }
            if reversed {
                team.reverse();
            }
            let mut s = quantum_scene(units, 1);
            s.mechanics.currency_wars.clear();
            s.ally_skill_points.initial = points;
            add_elements(&mut s, &ALL);
            let foe = s.waves[0][0].id;
            s.mechanics.natural_weaknesses.insert(foe, vec![]);
            s.install_lineup(&team, TeamBuild::default()).unwrap();
            let auto = battle_core::engine::simulate(&s, 42).unwrap();
            let manual = play(&s, &[(0, expected, Some(foe))]);
            assert_eq!(
                auto.ally_skill_points, manual.ally_skill_points,
                "E{rank} {count} {points}"
            );
            close(state(&auto, A).energy, state(&manual, A).energy);
            close(state(&auto, foe).hp, state(&manual, foe).hp);
            let there =
                |r: &BattleResult| state(r, foe).weaknesses.as_ref().unwrap().attached.clone();
            assert_eq!(there(&auto), there(&manual));
        }
    }
}
