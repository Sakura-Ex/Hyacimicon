//! 大黑塔 4.8。固定攻击 10，关闭行迹与暴击后逐目标核对扩散和额外倍率。
use super::{add_elements, build_at, elation_scene, enemy_loss, play};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const THE_HERTA: UnitId = UnitId(0);

const BASE: u32 = 1401;
const S2: u32 = 140102;

fn raw(id: u32, n: usize) -> Scenario {
    let mut s = elation_scene(vec![(unit(THE_HERTA, 100.), Front)], n, id == BASE);
    add_elements(&mut s, &[Element::Ice]);
    s
}

fn installed(b: CharacterBuild, n: usize) -> Scenario {
    let mut s = raw(b.id, n);
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}

fn interpretation(r: &BattleResult, id: UnitId) -> u32 {
    state(r, id)
        .modifiers
        .iter()
        .find(|m| m.id == "the_herta.interpretation")
        .map_or(0, |m| m.stacks)
}

#[test]
fn base_opening_favors_elite_and_only_primary_gets_the_skill_stack() {
    let mut s = raw(BASE, 3);
    s.mechanics.elite_enemies.insert(UnitId(3));
    s.install_lineup(&[build_at(THE_HERTA, BASE, Some(0.))], TeamBuild::default())
        .unwrap();
    let r = play(&s, &[(0, Skill, Some(UnitId(2)))]);
    assert_eq!(
        [UnitId(1), UnitId(2), UnitId(3)].map(|id| interpretation(&r, id)),
        [1, 2, 26]
    );
}

#[test]
fn enemy_death_transfers_only_its_own_stacks_to_the_surviving_elite() {
    for (id, expected) in [(BASE, 27), (S2, 84)] {
        let mut s = raw(id, 3);
        s.mechanics.elite_enemies.insert(UnitId(3));
        s.waves[0][0].initial_hp = 1.;
        s.install_lineup(&[build_at(THE_HERTA, id, Some(0.))], TeamBuild::default())
            .unwrap();
        let r = play(&s, &[(0, Basic, Some(UnitId(1)))]);
        assert_eq!(interpretation(&r, UnitId(3)), expected);
        assert_eq!(interpretation(&r, UnitId(2)), if id == S2 { 42 } else { 1 });
    }
}

#[test]
fn two_consecutive_kills_transfer_both_marks_to_the_surviving_elite() {
    for (id, expected) in [(BASE, 28), (S2, 126)] {
        let mut s = raw(id, 3);
        s.mechanics.elite_enemies.insert(UnitId(3));
        s.waves[0][0].initial_hp = 1.;
        s.waves[0][1].initial_hp = 1.;
        s.max_actions = 2;
        s.install_lineup(&[build_at(THE_HERTA, id, Some(0.))], TeamBuild::default())
            .unwrap();
        let r = play(
            &s,
            &[(0, Basic, Some(UnitId(1))), (0, Basic, Some(UnitId(2)))],
        );
        assert_eq!(interpretation(&r, UnitId(3)), expected);
    }
}

#[test]
fn ultimate_reorders_s2_marks_before_damage_without_merging_them() {
    let mut s = raw(S2, 2);
    s.mechanics.elite_enemies.insert(UnitId(2));
    s.install_lineup(&[build_at(THE_HERTA, S2, Some(190.))], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(UnitId(1))), (0, Ultimate, None)]);
    assert_eq!(interpretation(&r, UnitId(1)), 42);
    assert_eq!(interpretation(&r, UnitId(2)), 43);
}

#[test]
fn enhanced_skill_uses_the_previous_stack_count_then_applies_each_form_reset() {
    for (id, rank, after) in [(BASE, 0, 2), (BASE, 1, 16), (S2, 0, 54), (S2, 1, 68)] {
        let mut b = build_at(THE_HERTA, id, Some(220.));
        b.eidolons = rank;
        let mut s = installed(b, 1);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(UnitId(1)))]);
        assert_eq!(interpretation(&r, UnitId(1)), after);
        let (before, talent, factor) = if id == BASE {
            (26., 0.08, 1.)
        } else {
            (42., 0.04, 1.25 * 2.5 * 1.03)
        };
        let counted = before * if rank == 1 { 1.5 } else { 1. };
        close(
            enemy_loss(&r, 0),
            18. * (2. + 2.8 + talent * counted) * factor,
        );
    }
}

#[test]
fn second_eidolon_opens_enhanced_and_advances_next_turn_by_thirty_five_percent() {
    for id in [BASE, S2] {
        let mut b = build_at(THE_HERTA, id, Some(0.));
        b.eidolons = 2;
        let mut s = installed(b, 1);
        s.max_actions = 2;
        let r = play(
            &s,
            &[(0, Skill, Some(UnitId(1))), (0, Basic, Some(UnitId(1)))],
        );
        close(r.elapsed_av, 165.);
        assert!(enemy_loss(&r, 0) > 40.);
    }
}

#[test]
fn a2_energy_counts_unique_enemies_not_expansion_hits() {
    let mut b = build_at(THE_HERTA, BASE, Some(0.));
    b.traces.b1 = true;
    let s = installed(b, 5);
    let r = play(&s, &[(0, Skill, Some(UnitId(3)))]);
    close(state(&r, THE_HERTA).energy, 45.);
}

#[test]
fn skill_expands_twice_without_counting_overlapping_neighbors_twice() {
    for (primary, hits) in [
        (UnitId(3), [1., 2., 3., 2., 1.]),
        (UnitId(1), [3., 2., 1., 0., 0.]),
    ] {
        let s = installed(build_at(THE_HERTA, BASE, Some(0.)), 5);
        let r = play(&s, &[(0, Skill, Some(primary))]);
        for (i, count) in hits.into_iter().enumerate() {
            close(enemy_loss(&r, i), 7. * count);
        }
        assert_eq!(r.ally_skill_points, 2);
        close(state(&r, THE_HERTA).energy, 30.);
    }
}

#[test]
fn four_s2_stars_apply_one_vulnerability_step_on_entry() {
    for (stars, power, bonus) in [
        (1, 1.25, 0.03),
        (2, 2., 0.04),
        (3, 2.75, 0.05),
        (4, 3.5, 0.06),
    ] {
        let mut b = build_at(THE_HERTA, S2, Some(0.));
        b.stars = stars;
        let s = installed(b, 2);
        let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
        close(enemy_loss(&r, 0), 0.);
        close(enemy_loss(&r, 1), 10. * power * 2.5 * (1. + bonus));
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn eidolon_six_counts_living_enemies_once_and_adds_resistance_penetration() {
    for (n, extra) in [(1, 4.), (2, 2.5), (3, 1.4), (5, 1.4)] {
        let mut b = build_at(THE_HERTA, BASE, Some(220.));
        b.eidolons = 6;
        let s = installed(b, n);
        let r = play(&s, &[(0, Ultimate, None)]);
        for i in 0..n {
            close(enemy_loss(&r, i), 18.8 * (2.2 + extra) * 1.2);
        }
        close(state(&r, THE_HERTA).speed, 112.);
    }
}

#[test]
fn s2_group_trait_counts_a_non_erudition_ally_exactly_once() {
    for grouped in [false, true] {
        let mut s = elation_scene(
            vec![(unit(THE_HERTA, 100.), Front), (unit(UnitId(1), 1.), Front)],
            1,
            false,
        );
        add_elements(&mut s, &[Element::Ice]);
        let mut b = build_at(THE_HERTA, S2, Some(0.));
        b.traces.b1 = true;
        b.traces.b2 = true;
        let mut team = TeamBuild::default();
        if grouped {
            team.member_traits.insert(UnitId(1), [200302].into());
        }
        s.install_lineup_with_fixed_allies(&[b], team).unwrap();
        let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
        close(state(&r, THE_HERTA).energy, if grouped { 29. } else { 23. });
        assert_eq!(interpretation(&r, UnitId(2)), if grouped { 46 } else { 43 });
    }
}

#[test]
fn ultimate_advances_and_a_basic_can_save_inspiration_for_later() {
    for save in [false, true] {
        let mut s = installed(build_at(THE_HERTA, BASE, Some(220.)), 1);
        let mut steps = vec![(0, Ultimate, None)];
        if save {
            steps.push((0, Basic, Some(UnitId(1))));
        }
        steps.push((0, Skill, Some(UnitId(1))));
        s.max_actions = steps.len() as u32;
        let r = play(&s, &steps);
        close(r.elapsed_av, if save { 100. } else { 0. });
        assert_eq!(r.ally_skill_points, if save { 3 } else { 2 });
        assert!(enemy_loss(&r, 0) > 36. + 18. * (3. * 0.8 + 0.4));
    }
}

fn mixed(reverse: bool) -> Scenario {
    let mut s = elation_scene(
        vec![(unit(THE_HERTA, 100.), Front), (unit(UnitId(1), 90.), Back)],
        3,
        false,
    );
    add_elements(&mut s, &[Element::Ice]);
    let mut team = [
        build_at(THE_HERTA, S2, Some(220.)),
        build_at(UnitId(1), 121502, Some(0.)),
    ];
    if reverse {
        team.reverse();
    }
    s.install_lineup(
        &team,
        TeamBuild {
            level_base_attack: 100.,
            ..Default::default()
        },
    )
    .unwrap();
    s.max_actions = 8;
    s
}

#[test]
fn automatic_hanya_pair_is_order_independent() {
    let run = |reverse| simulate(&mixed(reverse), 42).unwrap();
    let (a, b) = (run(false), run(true));
    assert_eq!(a.actions, 8);
    assert_eq!(a.ally_skill_points, b.ally_skill_points);
    for i in 0..3 {
        assert!(enemy_loss(&a, i) > 0.);
        close(enemy_loss(&a, i), enemy_loss(&b, i));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn mixed_replay_preserves_typed_marks_and_automatic_choices() {
    let s = mixed(false);
    let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let run = |s: &Scenario| serde_json::to_value(simulate(s, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&restored));
}

#[test]
fn interpretation_can_outscore_an_isolated_normal_target_but_not_an_elite() {
    for elite in [false, true] {
        let mut s = raw(BASE, 1);
        if elite {
            s.mechanics.elite_enemies.insert(UnitId(1));
        }
        s.install_lineup(&[build_at(THE_HERTA, BASE, Some(0.))], TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, if elite { 2 } else { 4 });
    }
}
