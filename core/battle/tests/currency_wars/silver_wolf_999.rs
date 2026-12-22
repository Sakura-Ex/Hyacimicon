use super::{elation_build, elation_scene, elation_team, play};
use crate::common::*;
use battle_core::{engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;

fn scene(b: CharacterBuild, speed: f64) -> Scenario {
    let mut s = elation_scene(vec![(unit("wolf", 100.), Front)], 2, b.id == 1506);
    s.install_lineup(&[b], elation_team(speed)).unwrap();
    s
}
fn score(r: &BattleResult) -> f64 {
    state(r, "wolf").dynamic_values["silver_wolf_999/score"]
}
#[test]
fn skill_gains_five_more_points_than_basic_and_hits_both() {
    let s = scene(elation_build("wolf", 1506), 1.);
    let normal = play(&s, &[(0, Basic, Some("f1"))]);
    close(state(&normal, "f0").hp, 100000.);
    assert!(state(&normal, "f1").hp < 100000.);
    let skill = play(&s, &[(0, Skill, None)]);
    close(score(&skill) - score(&normal), 5.);
    assert_eq!(skill.ally_skill_points, 2);
    for id in ["f0", "f1"] {
        assert!(state(&skill, id).hp <= 99984.);
    }
}
#[test]
fn untransformed_performance_adds_score_without_attacking() {
    let r = simulate(&scene(elation_build("wolf", 1506), 200.), 42).unwrap();
    close(score(&r), 17.);
    close(state(&r, "f0").hp, 100000.);
    close(state(&r, "f1").hp, 100000.);
}
#[test]
fn transform_advances_immediately_then_three_enhanced_basics_clear_score() {
    let mut b = elation_build("wolf", 1506);
    b.initial_energy = Some(0.);
    let mut s = scene(b, 1.);
    s.mechanics
        .dynamic_values
        .get_mut("wolf")
        .unwrap()
        .insert("silver_wolf_999/score".into(), 59.);
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Basic, None),
            (0, Basic, None),
            (0, Basic, None),
        ],
    );
    close(score(&r), 0.);
    close(r.elapsed_av, 200.);
    for id in ["f0", "f1"] {
        assert!(state(&r, id).hp < 99900.);
    }
}

#[test]
fn war_score_and_caps_are_independent_of_energy() {
    let mut b = elation_build("wolf", 150602);
    b.initial_energy = Some(0.);
    let mut s = scene(b, 1.);
    let r = play(&s, &[(0, Ultimate, None)]);
    close(score(&r), 61.);
    close(
        state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
        3.,
    );
    s.mechanics
        .dynamic_values
        .get_mut("wolf")
        .unwrap()
        .insert("silver_wolf_999/score".into(), 299.);
    close(score(&play(&s, &[(0, Ultimate, None)])), 300.);
}
#[test]
fn cross_wave_barrage_resumes_at_the_same_av_and_charges_once() {
    let mut s = scene(elation_build("wolf", 150602), 1.);
    let next = s.waves[0].pop().unwrap();
    s.waves[0][0].initial_hp = 0.01;
    s.waves.push(vec![next]);
    s.max_actions = 3;
    let r = play(
        &s,
        &[(0, Ultimate, None), (0, Basic, None), (0, Basic, None)],
    );
    close(r.elapsed_av, 0.);
    assert_eq!(r.waves_cleared, 1);
    assert!(state(&r, "f1").hp < 99900.);
    close(
        state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
        2.,
    );
    close(state(&r, "wolf").dynamic_values["silver_wolf_999/hits"], 0.);
}

#[test]
fn rejects_duplicate_wrong_tier_and_foreign_console_choices() {
    for (id, ids) in [
        (150602, vec![353301, 353301]),
        (150602, vec![353502]),
        (150602, vec![353301, 353404]),
        (1502, vec![353302]),
    ] {
        let mut b = elation_build("wolf", id);
        b.silver_wolf_console = ids;
        let mut s = elation_scene(vec![(unit("wolf", 100.), Front)], 1, false);
        assert!(s.install_lineup(&[b], elation_team(1.)).is_err());
        assert!(s.mechanics.aha_moment.is_none());
    }
}
#[test]
fn every_console_choice_at_its_own_tier_installs_and_modifies_speed() {
    for id in (353301..=353304)
        .chain(353401..=353408)
        .chain(353501..=353508)
        .chain([353601])
    {
        let mut b = elation_build("wolf", 150602);
        b.silver_wolf_console = match id {
            353301..=353304 => vec![id],
            353401..=353408 => vec![353301, id],
            _ => vec![353301, 353401, id],
        };
        b.stars = b.silver_wolf_console.len() as u8;
        let speed = match id {
            353301..=353304 => 110.,
            353401..=353408 => 130.,
            353601 => 229.,
            _ => 170.,
        };
        let r = play(&scene(b, 1.), &[(0, Ultimate, None)]);
        close(state(&r, "wolf").speed, speed);
    }
}
#[test]
fn eidolon_two_extra_basic_is_free_only_in_currency_wars() {
    for (id, initial, remain) in [(1506, 119., 3.), (150602, 59., 4.)] {
        let mut b = elation_build("wolf", id);
        b.eidolons = 2;
        let mut s = scene(b, 1.);
        s.mechanics
            .dynamic_values
            .get_mut("wolf")
            .unwrap()
            .insert("silver_wolf_999/score".into(), initial);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
        close(r.elapsed_av, 0.);
        close(
            state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
            remain,
        );
    }
}
#[test]
fn only_basic_borrows_the_star_specific_share_of_damage_bonus() {
    for (stars, share) in [(1, 0.6), (2, 0.7), (3, 0.8)] {
        let mut b = elation_build("wolf", 150602);
        b.stars = stars;
        let mut s = scene(b, 1.);
        let hit =
            |s: &Scenario, kind, target| 100000. - state(&play(s, &[(0, kind, target)]), "f0").hp;
        let normal = hit(&s, Basic, Some("f0"));
        let skill = hit(&s, Skill, None);
        s.mechanics
            .aha_moment
            .as_mut()
            .unwrap()
            .bonuses
            .damage_bonus = 1.;
        close(hit(&s, Basic, Some("f0")), normal * (1. + share));
        close(hit(&s, Skill, None), skill);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_kill_on_bullet_twenty_five_keeps_the_first_box() {
    let mut s = scene(elation_build("wolf", 150602), 1.);
    let next = s.waves[0].pop().unwrap();
    s.max_actions = 2;
    let control = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
    let hits = control
        .events
        .iter()
        .filter(|e| e.kind == "damage" && e.actor == "wolf")
        .take(25)
        .map(|e| e.amount.unwrap())
        .collect::<Vec<_>>();
    assert_eq!(hits.len(), 25);
    s.waves[0][0].initial_hp = hits.iter().sum::<f64>() - 0.001;
    s.waves.push(vec![next]);
    let interrupted = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
    let vars = &state(&interrupted, "wolf").dynamic_values;
    close(vars["silver_wolf_999/hits"], 75.);
    close(vars["silver_wolf_999/boxes"], 3.);
    s.max_actions = 3;
    let resumed = play(
        &s,
        &[(0, Ultimate, None), (0, Basic, None), (0, Basic, None)],
    );
    let first = resumed
        .events
        .iter()
        .find(|e| e.kind == "damage" && e.target.as_deref() == Some("f1"))
        .unwrap();
    assert!(first.amount.unwrap() > hits[0] * 10.);
}
