//! 054 忘归人。固定攻击力 10、击破等级系数 100、削韧单位 10。
use super::{add_elements, build_at, enemy_loss as loss, play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const F: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const E: UnitId = UnitId(2);
const CENTER: UnitId = UnitId(3);
const BASE: u32 = 1225;
const S2: u32 = 122502;
fn profile() -> BreakDamage {
    BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    }
}
fn build(id: u32) -> CharacterBuild {
    let mut b = build_at(F, id, Some(0.));
    b.break_damage = Some(profile());
    b
}
fn raw(row: BattleRow, n: usize, gauge: f64, weak: bool) -> Scenario {
    let mut s = quantum_scene(vec![(unit(F, 100.), row), (unit(A, 1.), Front)], n);
    add_elements(&mut s, &[Element::Fire, Element::Imaginary]);
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    for foe in &mut s.waves[0] {
        foe.stats.toughness_broken = false;
        s.mechanics.toughness.insert(foe.id, gauge);
        s.mechanics.max_toughness.insert(foe.id, gauge);
        s.mechanics
            .natural_weaknesses
            .insert(foe.id, if weak { vec![Element::Fire] } else { vec![] });
    }
    s.ally_skill_points.initial = 3;
    s.max_av = 2000.;
    s
}
fn setup(mut s: Scenario, b: CharacterBuild, count: u32) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s.max_actions = count;
    s
}
#[test]
fn basic_only_affects_the_selected_enemy() {
    let s = setup(raw(Front, 3, 100., true), build(BASE), 1);
    let r = play(&s, &[(0, Basic, Some(CENTER))]);
    close(state(&r, F).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
    for (i, expected) in [0., 9., 0.].into_iter().enumerate() {
        close(loss(&r, i), expected);
    }
    close(state(&r, CENTER).toughness, 90.);
    close(state(&r, E).toughness, 100.);
}
#[test]
fn skill_grants_blast_without_costing_an_extra_point() {
    let s = setup(raw(Front, 4, 100., true), build(BASE), 2);
    let r = play(&s, &[(0, Skill, Some(A)), (0, Basic, Some(CENTER))]);
    assert_eq!(r.ally_skill_points, 3);
    close(state(&r, F).energy, 50.);
    for (i, expected) in [4.5, 9., 4.5, 0.].into_iter().enumerate() {
        close(loss(&r, i), expected);
    }
    for (i, expected) in [95., 90., 95., 100.].into_iter().enumerate() {
        close(state(&r, UnitId(i + 2)).toughness, expected);
    }
}
#[test]
fn ultimate_bypasses_missing_weakness_on_every_enemy() {
    let mut b = build(BASE);
    b.initial_energy = Some(130.);
    let r = play(
        &setup(raw(Front, 3, 100., false), b, 1),
        &[(0, Ultimate, None)],
    );
    for i in 0..3 {
        close(loss(&r, i), 18.);
        close(state(&r, UnitId(2 + i)).toughness, 80.);
    }
    close(state(&r, F).energy, 5.);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn normal_break_then_exo_break_grants_e2_energy_only_twice() {
    let mut b = build(BASE);
    b.eidolons = 2;
    let mut s = setup(raw(Front, 1, 10., true), b, 1);
    for (n, energy) in [(1, 23.), (2, 46.), (3, 66.)] {
        s.max_actions = n;
        let r = play(&s, &vec![(0, Basic, Some(E)); n as usize]);
        close(state(&r, F).energy, energy);
        close(state(&r, E).toughness, 0.);
    }
}
#[test]
fn second_hit_does_both_super_break_and_exo_break() {
    let mut s = setup(raw(Front, 1, 10., true), build(BASE), 1);
    let mut total = 0.;
    for (n, expected) in [(1, 159.), (2, 260.), (3, 110.)] {
        s.max_actions = n;
        let r = play(&s, &vec![(0, Basic, Some(E)); n as usize]);
        close(loss(&r, 0) - total, expected);
        total = loss(&r, 0);
    }
}
#[test]
fn backline_uses_its_own_speed_and_free_blast_at_every_star() {
    for (stars, speed) in [(1, 160.), (2, 200.), (3, 240.), (4, 280.)] {
        let mut b = build(S2);
        b.stars = stars;
        let r = simulate(&setup(raw(Back, 3, 100., false), b, 1), 54).unwrap();
        close(r.elapsed_av, 10000. / speed);
        assert_eq!(r.ally_skill_points, 3);
        let mut reductions = [E, CENTER, UnitId(4)].map(|id| 100. - state(&r, id).toughness);
        reductions.sort_by(f64::total_cmp);
        close(reductions[2], 5.);
        close(reductions[1], 2.5);
    }
}
#[test]
fn foxian_prayer_only_bypasses_weakness_for_its_recipient() {
    for (target, remaining) in [(F, 92.5), (A, 100.)] {
        let mut b = build(BASE);
        b.eidolons = 1;
        let s = setup(raw(Front, 1, 100., false), b, 2);
        let r = play(&s, &[(0, Skill, Some(target)), (0, Basic, Some(E))]);
        close(state(&r, E).toughness, remaining);
    }
}
#[test]
fn all_forms_and_eidolons_replay_without_sharing_weakness_state() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.technique = row == Front;
            b.traces = Traces {
                b1: true,
                b2: true,
                b3: true,
            };
            let s = setup(raw(row, 3, 40., true), b, 12);
            let r = simulate(&s, 54).unwrap();
            assert_eq!(r.actions, 12);
            assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 54).unwrap()));
        }
    }
}

fn break_team(tier: usize) -> TeamBuild {
    TeamBuild {
        trait_status: vec![LineupTrait {
            id: Some(200502),
            members: tier,
            active_threshold: tier,
        }],
        ..Default::default()
    }
}
#[test]
fn exo_size_tracks_form_without_the_break_trait() {
    for (id, row, ratio) in [(BASE, Front, 0.4), (S2, Front, 0.4), (S2, Back, 0.5)] {
        let s = setup(raw(row, 1, 10., true), build(id), 1);
        if row == Front {
            let r = play(&s, &[(0, Basic, Some(E))]);
            close(state(&r, E).exo_toughness, 10. * ratio);
        } else {
            let r = simulate(&s, 54).unwrap();
            close(state(&r, E).exo_toughness, 10. * ratio);
        }
    }
}
#[test]
fn every_trait_threshold_uses_star_specific_reduction_and_refreshes_after_each_break() {
    for (tier, ratio) in [(2, 0.60), (4, 0.52), (6, 0.44), (8, 0.36)] {
        for (stars, cut) in [(1, 0.08), (2, 0.10), (3, 0.12), (4, 0.14)] {
            let mut b = build(S2);
            b.stars = stars;
            let mut s = raw(Front, 1, 100., true);
            s.mechanics.toughness.insert(E, 10.);
            s.install_lineup_with_fixed_allies(&[b], break_team(tier))
                .unwrap();
            let r = play(&s, &[(0, Basic, Some(E))]);
            close(state(&r, E).exo_toughness, 100. * (ratio - cut));
        }
    }
}
#[test]
fn break_trait_works_without_fugue() {
    let mut s = raw(Front, 1, 100., true);
    s.mechanics.toughness.insert(E, 10.);
    let mut other = build_at(F, 122202, Some(0.));
    other.break_damage = Some(profile());
    s.install_lineup_with_fixed_allies(&[other], break_team(2))
        .unwrap();
    let r = play(&s, &[(0, Basic, Some(E))]);
    close(state(&r, E).exo_toughness, 60.);
}
#[test]
fn extra_break_vulnerability_caps_at_four_and_never_replaces_the_base_gauge() {
    let mut s = raw(Front, 1, 10., true);
    let mut b = build(S2);
    b.stars = 4;
    s.install_lineup_with_fixed_allies(&[b], break_team(8))
        .unwrap();
    s.max_actions = 4;
    let r = play(&s, &[(0, Basic, Some(E)); 4]);
    let enemy = state(&r, E);
    close(enemy.toughness, 0.);
    assert_eq!(
        enemy
            .modifiers
            .iter()
            .find(|m| m.id == "fugue.break_vulnerability")
            .unwrap()
            .stacks,
        4
    );
}
#[test]
fn backline_second_eidolon_advances_allies_only_every_second_basic() {
    for actions in [1, 2, 3] {
        let run = |rank| {
            let mut b = build(S2);
            b.eidolons = rank;
            simulate(&setup(raw(Back, 1, 500., true), b, actions), 54).unwrap()
        };
        let baseline = run(1);
        let boosted = run(2);
        close(
            state(&baseline, A).remaining_distance - state(&boosted, A).remaining_distance,
            if actions == 1 { 0. } else { 2400. },
        );
    }
}
#[test]
fn technique_advances_first_action_and_first_skill_refunds_its_cost() {
    let mut b = build(BASE);
    b.technique = true;
    b.traces.b2 = true;
    let r = play(
        &setup(raw(Front, 1, 100., true), b, 1),
        &[(0, Skill, Some(A))],
    );
    close(r.elapsed_av, 60.);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn mixed_party_keeps_break_and_burn_sources_when_reordered() {
    for row in [Front, Back] {
        let mut s = quantum_scene(
            vec![
                (unit(F, 102.), row),
                (unit(A, 104.), Front),
                (unit(E, 100.), Back),
            ],
            3,
        );
        add_elements(&mut s, &[Element::Fire, Element::Imaginary]);
        for u in &s.allies {
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
            s.mechanics.base_attack.insert(u.id, u.stats.attack);
        }
        for foe in &mut s.waves[0] {
            foe.stats.toughness_broken = false;
            s.mechanics.toughness.insert(foe.id, 40.);
            s.mechanics.max_toughness.insert(foe.id, 40.);
            s.mechanics
                .natural_weaknesses
                .insert(foe.id, vec![Element::Fire]);
        }
        let mut builds = [
            build(S2),
            build_at(A, 121802, Some(0.)),
            build_at(E, 120302, Some(0.)),
        ];
        for b in &mut builds {
            b.break_damage = Some(profile());
        }
        s.max_actions = 24;
        s.max_av = 2000.;
        s.ally_skill_points.initial = 3;
        let mut reverse = s.clone();
        s.install_lineup(&builds, break_team(2)).unwrap();
        builds.reverse();
        reverse.install_lineup(&builds, break_team(2)).unwrap();
        let r = simulate(&s, 54).unwrap();
        assert_eq!(r.actions, 24);
        assert_eq!(
            format!("{r:?}"),
            format!("{:?}", simulate(&reverse, 54).unwrap())
        );
    }
}

#[test]
fn break_member_bonuses_follow_explicit_membership_once() {
    for (tier, bonus, speed) in [
        (2, 0.2, 110.),
        (4, 0.4, 120.),
        (6, 0.6, 130.),
        (8, 1., 150.),
    ] {
        for member in [false, true] {
            let mut team = break_team(tier);
            if member {
                team.member_traits.insert(F, vec![200502, 200502]);
            }
            let mut s = raw(Front, 1, 100., true);
            s.install_lineup_with_fixed_allies(&[build(S2)], team)
                .unwrap();
            close(s.allies[0].stats.speed, if member { speed } else { 100. });
            close(s.allies[1].stats.speed, 1.);
            close(
                s.mechanics.currency_wars[0].break_bonus,
                if member { bonus } else { 0. },
            );
            close(s.mechanics.currency_wars[1].break_bonus, 0.);
            let r = play(&s, &[(0, Basic, Some(E))]);
            close(loss(&r, 0), 15.75);
        }
    }
}

#[test]
fn prayer_expires_at_the_start_of_the_third_following_turn() {
    let s = setup(raw(Front, 3, 100., false), build(BASE), 4);
    let r = play(
        &s,
        &[
            (0, Skill, Some(F)),
            (0, Basic, Some(CENTER)),
            (0, Basic, Some(CENTER)),
            (0, Basic, Some(CENTER)),
        ],
    );
    close(state(&r, CENTER).toughness, 90.);
    close(state(&r, E).toughness, 95.);
    close(loss(&r, 0), 9.);
    assert!(!state(&r, F)
        .modifiers
        .iter()
        .any(|m| m.id == "fugue.foxian_prayer"));
}

#[test]
fn recasting_prayer_changes_the_recipient_until_e6() {
    for rank in [0, 6] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let s = setup(raw(Front, 1, 100., false), b, 2);
        let r = play(&s, &[(0, Skill, Some(F)), (0, Skill, Some(A))]);
        for owner in [F, A] {
            assert_eq!(
                state(&r, owner)
                    .modifiers
                    .iter()
                    .filter(|m| m.id == "fugue.foxian_prayer")
                    .count(),
                usize::from(owner == A || rank == 6)
            );
        }
    }
}

#[test]
fn foxian_prayer_uses_the_season_tag_until_a_score_is_supplied() {
    for (tag, recipient) in [(None, A), (Some(100.), A), (Some(0.), F)] {
        for reverse in [false, true] {
            let mut s = raw(Front, 2, 100., true);
            add_elements(&mut s, &[Element::Physical]);
            let mut team = TeamBuild::default();
            team.scores.entry(F).or_default().damage_carry = 0.5;
            if let Some(value) = tag {
                team.scores.entry(A).or_default().damage_carry = value;
            }
            let mut ally = build_at(A, 131502, Some(0.));
            ally.break_damage = Some(profile());
            let mut party = [build(S2), ally];
            if reverse {
                party.reverse();
            }
            s.install_lineup(&party, team).unwrap();
            s.max_actions = 1;
            let r = simulate(&s, 42).unwrap();
            for holder in [F, A] {
                assert_eq!(
                    state(&r, holder)
                        .modifiers
                        .iter()
                        .any(|m| m.id == "fugue.foxian_prayer"),
                    holder == recipient,
                    "tag={tag:?}, reverse={reverse}"
                );
            }
            let manual = play(&s, &[(0, Skill, Some(F))]);
            assert!(state(&manual, F)
                .modifiers
                .iter()
                .any(|m| m.id == "fugue.foxian_prayer"));
        }
    }
}
