use super::{elation_build, elation_scene, elation_team, play};
use crate::common::*;
use battle_core::{engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

fn base(b: CharacterBuild, speed: f64) -> Scenario {
    let mut s = elation_scene(vec![(unit("yao", 100.), Front)], 3, true);
    s.install_lineup(&[b], elation_team(speed)).unwrap();
    s
}
#[test]
fn blast_uses_selected_center_and_awards_thirty_energy() {
    let s = base(elation_build("yao", 1502), 1.);
    let r = play(&s, &[(0, Basic, Some("f0"))]);
    close(state(&r, "yao").energy, 30.);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, "f2").hp, 100000.);
    let mut hits = [
        100000. - state(&r, "f0").hp - 9.,
        100000. - state(&r, "f1").hp - 3.,
    ];
    hits.sort_by(f64::total_cmp);
    close(hits[0], 0.);
    close(hits[1], 20. * (1. + 100. / 260.));
}
#[test]
fn field_costs_one_point_and_technique_opens_it_for_free() {
    let mut b = elation_build("yao", 1502);
    let r = play(&base(b.clone(), 1.), &[(0, Skill, None)]);
    assert_eq!(r.ally_skill_points, 2);
    close(state(&r, "yao").energy, 30.);
    b.technique = true;
    let mut opener = base(b, 1.);
    opener.max_actions = 2;
    let r = play(&opener, &[(0, Basic, Some("f1"))]);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, "yao").energy, 60.);
}
#[test]
fn extra_moment_precedes_regular_axis_and_restores_points() {
    let mut b = elation_build("yao", 1502);
    b.initial_energy = Some(180.);
    b.traces.b2 = true;
    let mut s = base(b, 200.);
    s.max_actions = 3;
    let r = play(&s, &[(0, Ultimate, None)]);
    close(r.elapsed_av, 50.);
    assert_eq!(r.ally_skill_points, 5);
    close(state(&r, "yao").energy, 15.);
    #[cfg(feature = "diagnostics")]
    {
        let turns: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "aha_moment_start")
            .map(|e| (e.av, e.amount))
            .collect();
        assert_eq!(turns, [(0., Some(20.)), (50., Some(7.))]);
    }
}
#[test]
fn back_row_keeps_the_team_axis_and_shares_one_performance_per_member() {
    for stars in 1..=3 {
        for rank in 0..=6 {
            let mut s = elation_scene(
                vec![(unit("yao", 110.), Back), (unit("wolf", 100.), Front)],
                3,
                false,
            );
            let mut y = CharacterBuild::new("yao", 150202);
            let mut w = CharacterBuild::new("wolf", 150602);
            for b in [&mut y, &mut w] {
                b.stars = stars;
                b.eidolons = rank;
            }
            s.install_lineup(&[w, y], elation_team(120.)).unwrap();
            let m = s.mechanics.aha_moment.as_ref().unwrap();
            assert_eq!(
                m.performers
                    .iter()
                    .map(|p| p.owner.as_str())
                    .collect::<Vec<_>>(),
                ["yao", "wolf"]
            );
            s.max_actions = 12;
            let r = simulate(&s, 42).unwrap();
            assert!(state(&r, "f0").hp < 100000.);
            close(
                state(&r, "f0").hp,
                state(&simulate(&s, 42).unwrap(), "f0").hp,
            );
        }
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn fortune_deduplicates_targets_and_only_base_repeats_on_spend() {
    for (id, row) in [(1502, Front), (150202, Back)] {
        let mut s = elation_scene(
            vec![(unit("wave", 130.), Front), (unit("yao", 90.), row)],
            3,
            id == 1502,
        );
        s.install_lineup(
            &[elation_build("wave", 1513), elation_build("yao", id)],
            elation_team(1.),
        )
        .unwrap();
        s.max_actions = if row == Back { 2 } else { 1 };
        let r = play(&s, &[(0, Skill, None)]);
        let mut hits = r
            .events
            .iter()
            .filter(|e| e.kind == "damage" && e.action.as_deref() == Some("yao_guang/fortune"))
            .map(|e| e.target.as_deref().unwrap())
            .collect::<Vec<_>>();
        hits.sort_unstable();
        if row == Back {
            assert_eq!(hits, ["f0", "f1", "f2"]);
        } else {
            assert_eq!(hits.len(), 2);
        }
    }
}

#[test]
fn second_eidolon_speed_applies_only_while_the_field_is_active() {
    let mut b = elation_build("yao", 1502);
    b.eidolons = 2;
    let mut s = base(b, 1.);
    let r = play(&s, &[(0, Skill, None)]);
    close(state(&r, "yao").speed, 112.);
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Skill, None),
            (0, Basic, Some("f0")),
            (0, Basic, Some("f1")),
            (0, Basic, Some("f2")),
        ],
    );
    close(state(&r, "yao").speed, 100.);
}
#[test]
fn mixed_finale_lineup_is_independent_of_build_order_and_uses_one_axis() {
    for star_first in [false, true] {
        let mut party = vec![
            (unit("yao", 90.), Back),
            (unit("wolf", 110.), Front),
            (unit("aha", 100.), Front),
        ];
        if star_first {
            party.rotate_right(1);
        }
        let mut s = elation_scene(party, 2, false);
        s.install_lineup(
            &[
                elation_build("aha", 151112),
                elation_build("wolf", 150602),
                elation_build("yao", 150202),
            ],
            elation_team(180.),
        )
        .unwrap();
        assert_eq!(s.mechanics.aha_moment.as_ref().unwrap().performers.len(), 2);
        s.max_actions = 9;
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, "f0").hp < 100000.);
    }
}
