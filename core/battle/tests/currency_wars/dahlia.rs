//! 032 大丽花。削韧单位为 10，击破等级系数为 100，关闭暴击与幸运一击。
use super::{add_elements, build_at, play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const BASE: u32 = 1321;
const S2: u32 = 132102;
fn build(id: u32) -> CharacterBuild {
    let mut b = build_at(UnitId(0), id, Some(0.));
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    b
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    with_party(
        vec![(unit(UnitId(0), 100.), row), (unit(UnitId(1), 1.), Front)],
        n,
    )
}
fn with_party(party: Vec<(Unit, BattleRow)>, n: usize) -> Scenario {
    let mut s = quantum_scene(party, n);
    add_elements(&mut s, &[Element::Fire]);
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    for f in &mut s.waves[0] {
        f.stats.toughness_broken = false;
        s.mechanics.toughness.insert(f.id, 500.);
        s.mechanics.max_toughness.insert(f.id, 500.);
        s.mechanics
            .natural_weaknesses
            .insert(f.id, vec![Element::Fire]);
    }
    s.ally_skill_points.initial = 3;
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
#[test]
fn skill_opens_zone_before_blast_without_faking_a_break() {
    for (kind, energy, sp) in [(Basic, 55., 4), (Skill, 65., 2)] {
        let s = install(raw(Front, 4), build(BASE));
        let r = play(&s, &[(0, kind, Some(UnitId(3)))]);
        close(state(&r, UnitId(0)).energy, energy);
        assert_eq!(r.ally_skill_points, sp);
        for (i, f) in s.waves[0].iter().enumerate() {
            let (reduction, loss) = match (kind, i) {
                (Skill, 0..=2) => (15., 0.9 * (16. + 100. * 1.5 * 0.6)),
                (Basic, 1) => (10., 9.),
                _ => (0., 0.),
            };
            let end = state(&r, f.id);
            close(end.toughness, 500. - reduction);
            close(end.hp, 100000. - loss);
        }
    }
}
#[test]
fn ultimate_implants_before_reducing_and_divides_only_the_attack_damage() {
    for count in [1, 3] {
        let mut s = raw(Front, count);
        for v in s.mechanics.natural_weaknesses.values_mut() {
            v.clear();
        }
        let mut b = build(BASE);
        b.initial_energy = Some(95.);
        let s = install(s, b);
        let r = play(&s, &[(0, Ultimate, None)]);
        close(state(&r, UnitId(0)).energy, 5.);
        for f in &s.waves[0] {
            close(state(&r, f.id).toughness, 480.);
            close(state(&r, f.id).hp, 100000. - 27. / count as f64);
        }
    }
}
#[test]
fn back_opens_once_and_has_its_own_turn() {
    for stars in 1..=3 {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(Back, 1);
        s.max_av = 1.;
        let r = simulate(&install(s, b), 42).unwrap();
        close(
            state(&r, UnitId(0)).energy,
            if stars == 3 { 65. } else { 35. },
        );
        close(state(&r, UnitId(2)).toughness, 485.);
    }
}

#[test]
fn unmatched_weakness_blocks_unbroken_conversion_but_does_not_disable_zone() {
    let mut s = raw(Front, 3);
    s.mechanics
        .natural_weaknesses
        .get_mut(&UnitId(2))
        .unwrap()
        .clear();
    s.mechanics
        .natural_weaknesses
        .get_mut(&UnitId(4))
        .unwrap()
        .clear();
    s.mechanics.toughness.insert(UnitId(4), 0.);
    s.waves[0][2].stats.toughness_broken = true;
    let s = install(s, build(BASE));
    let r = play(&s, &[(0, Skill, Some(UnitId(3)))]);
    close(state(&r, UnitId(2)).toughness, 500.);
    close(state(&r, UnitId(2)).hp, 100000. - 16. * 0.9);
    close(state(&r, UnitId(3)).hp, 100000. - 106. * 0.9);
    close(state(&r, UnitId(4)).hp, 100000. - 106.);
}
#[test]
fn zone_expires_at_third_owner_turn_start() {
    let mut s = raw(Front, 1);
    s.max_actions = 4;
    let s = install(s, build(BASE));
    let r = play(
        &s,
        &[
            (0, Skill, Some(UnitId(2))),
            (0, Basic, Some(UnitId(2))),
            (0, Basic, Some(UnitId(2))),
            (0, Basic, Some(UnitId(2))),
        ],
    );
    close(state(&r, UnitId(2)).toughness, 500. - 3. * 15. - 10.);
}
#[test]
fn e1_fixed_reduction_is_per_target_once_and_ignores_efficiency() {
    let mut s = raw(Front, 4);
    s.max_actions = 2;
    let mut b = build(BASE);
    b.eidolons = 1;
    let s = install(s, b);
    let r = play(
        &s,
        &[(0, Skill, Some(UnitId(3))), (0, Skill, Some(UnitId(4)))],
    );
    for (id, hits) in [
        (UnitId(2), 1.),
        (UnitId(3), 2.),
        (UnitId(4), 2.),
        (UnitId(5), 1.),
    ] {
        close(state(&r, id).toughness, 500. - hits * 15. - 125.);
    }
}
#[test]
fn e2_applies_weakness_to_each_new_wave() {
    let mut s = raw(Front, 2);
    for v in s.mechanics.natural_weaknesses.values_mut() {
        v.clear();
    }
    let second = s.waves[0].pop().unwrap();
    s.waves.push(vec![second]);
    s.waves[0][0].initial_hp = 1.;
    s.max_actions = 2;
    let mut b = build(BASE);
    b.eidolons = 2;
    let s = install(s, b);
    let r = play(
        &s,
        &[(0, Basic, Some(UnitId(2))), (0, Basic, Some(UnitId(3)))],
    );
    close(state(&r, UnitId(3)).toughness, 500. - 10. - 125.);
}
fn ally_attacks(id: u32, stars: u8, eidolons: u8) -> BattleResult {
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 500.;
    s.allies[1].actions = vec![action("ally", vec![damage(1., Target::AllEnemies); 3])];
    s.max_av = 55.;
    s.max_actions = 20;
    let mut b = build(id);
    b.stars = stars;
    b.eidolons = eidolons;
    simulate(&install(s, b), 42).unwrap()
}
#[test]
fn follow_up_limits_count_attacks_not_hits() {
    for (id, stars, attacks, initial) in [
        (BASE, 1, 1., 35.),
        (S2, 1, 1., 35.),
        (S2, 2, 2., 35.),
        (S2, 3, 2., 65.),
    ] {
        let r = ally_attacks(id, stars, 0);
        close(state(&r, UnitId(2)).toughness, 500. - attacks * 5. * 3.);
        close(state(&r, UnitId(0)).energy, initial + attacks * 2.);
    }
}
#[test]
fn e4_adds_five_hits_to_each_follow_up() {
    for id in [BASE, S2] {
        let r = ally_attacks(id, 1, 4);
        close(state(&r, UnitId(2)).toughness, 500. - 125. - 10. * 3.);
    }
}

#[test]
fn migrated_aha_and_legacy_rappa_share_a_team_with_dahlia() {
    for row in [Front, Back] {
        let mut s = with_party(
            vec![
                (unit(UnitId(0), 100.), row),
                (unit(UnitId(1), 106.), Front),
                (unit(UnitId(2), 111.), Front),
            ],
            2,
        );
        add_elements(&mut s, &Element::ALL);
        for u in &s.allies {
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
            s.mechanics.base_attack.insert(u.id, u.stats.attack);
        }
        s.max_av = 250.;
        s.max_actions = 30;
        let mut builds = [
            build(S2),
            build_at(UnitId(1), 151112, None),
            build_at(UnitId(2), 131702, Some(0.)),
        ];
        for b in &mut builds {
            b.break_damage = build(BASE).break_damage;
        }
        let mut reversed = s.clone();
        s.install_lineup(&builds, super::elation_team(100.))
            .unwrap();
        builds.reverse();
        reversed
            .install_lineup(&builds, super::elation_team(100.))
            .unwrap();
        for seed in [1, 42, 123] {
            let result = simulate(&s, seed).unwrap();
            let again = simulate(&reversed, seed).unwrap();
            assert!(result.actions >= 4);
            assert!(state(&result, UnitId(1))
                .dynamic_values
                .contains_key(&"aha.threshold".into()));
            assert!(!state(&result, UnitId(0))
                .dynamic_values
                .contains_key(&"aha.threshold".into()));
            for id in [UnitId(1), UnitId(0), UnitId(2), UnitId(3), UnitId(4)] {
                let (l, r) = (state(&result, id), state(&again, id));
                close(l.hp, r.hp);
                close(l.energy, r.energy);
                assert_eq!(l.dynamic_values, r.dynamic_values);
            }
            #[cfg(feature = "diagnostics")]
            {
                let saved: Scenario =
                    serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
                let replay = simulate(&saved, seed).unwrap();
                assert_eq!(
                    serde_json::to_value(&result).unwrap(),
                    serde_json::to_value(&replay).unwrap()
                );
            }
        }
    }
}
#[test]
fn manual_zone_state_does_not_leak_into_a_sibling_branch() {
    use battle_core::engine::BattleSession;
    let s = install(raw(Front, 1), build(BASE));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let _ = super::next_decision(&mut session);
    let fork = session.fork().unwrap();
    let result = super::play_steps(&s, fork, &[(0, Skill, Some(UnitId(2)))]);
    let original = super::play_steps(&s, session, &[(0, Basic, Some(UnitId(2)))]);
    close(state(&result, UnitId(2)).toughness, 485.);
    close(state(&original, UnitId(2)).toughness, 490.);
}

#[test]
fn every_form_and_rank_repeats_with_the_same_seed() {
    for (id, row, stars) in [
        (BASE, Front, 1),
        (S2, Front, 1),
        (S2, Front, 2),
        (S2, Front, 3),
        (S2, Back, 1),
        (S2, Back, 2),
        (S2, Back, 3),
    ] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.stars = stars;
            b.initial_energy = None;
            b.technique = row == Front;
            b.traces = Traces::default();
            let mut s = raw(row, 3);
            s.allies[1].stats.speed = 110.;
            s.allies[1].actions = vec![action("strike", vec![damage(5., Target::AllEnemies)])];
            s.max_actions = 11;
            let s = install(s, b);
            let run = || {
                simulate(&s, 42).unwrap_or_else(|e| panic!("{id}, {row:?}, {stars}, {rank}: {e}"))
            };
            let (a, b) = (run(), run());
            assert!(a.actions >= 3);
            assert_eq!(a.actions, b.actions);
            for id in [UnitId(2), UnitId(3), UnitId(4), UnitId(1), UnitId(0)] {
                close(state(&a, id).hp, state(&b, id).hp);
                assert_eq!(state(&a, id).dynamic_values, state(&b, id).dynamic_values);
            }
        }
    }
}
#[test]
fn back_turn_grants_a_free_follow_up_before_the_partner_attacks() {
    for (stars, av) in [(1, 62.5), (2, 50.), (3, 100. / 2.4)] {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(Back, 1);
        s.max_actions = 10;
        s.max_av = av + 5.;
        s.allies[1].stats.speed = 10000. / (av + 2.);
        s.allies[1].actions = vec![action("ally", vec![damage(1., Target::AllEnemies)])];
        let result = simulate(&install(s, b), 42).unwrap();
        close(
            state(&result, UnitId(2)).toughness,
            500. - 15. - 2. * 5. * 4.5,
        );
        close(
            state(&result, UnitId(0)).energy,
            if stars == 3 { 125. } else { 95. },
        );
    }
}
#[test]
fn sp_trace_counts_follow_ups_even_with_two_chances_in_one_turn() {
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 500.;
    s.allies[1].actions = vec![action("ally", vec![damage(1., Target::AllEnemies)])];
    s.max_actions = 20;
    s.max_av = 60.1;
    let mut b = build(S2);
    b.stars = 2;
    b.traces.b2 = true;
    let result = simulate(&install(s, b), 42).unwrap();
    close(state(&result, UnitId(2)).toughness, 470.);
    assert_eq!(result.ally_skill_points, 4);
}

#[test]
fn fire_implant_refunds_once_and_reduces_every_victim() {
    let mut b = build(BASE);
    b.initial_energy = Some(95.);
    b.traces.b3 = true;
    let mut s = raw(Front, 3);
    for v in s.mechanics.natural_weaknesses.values_mut() {
        v.clear();
    }
    let r = play(&install(s, b), &[(0, Ultimate, None)]);
    for f in [UnitId(2), UnitId(3), UnitId(4)] {
        close(state(&r, f).toughness, 460.);
    }
    close(state(&r, UnitId(0)).energy, 18.);
    close(state(&r, UnitId(0)).speed, 130.);
}
#[test]
fn initiator_precedes_highest_break_effect_and_supplies_wilt_element() {
    for initiator in [Some(UnitId(1)), None] {
        let mut s = quantum_scene(
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 1.), Front),
                (unit(UnitId(2), 1.), Front),
            ],
            1,
        );
        s.mechanics.currency_wars.clear();
        add_elements(&mut s, &Element::ALL);
        s.mechanics.natural_weaknesses.insert(UnitId(3), vec![]);
        let mut b = build_at(UnitId(0), BASE, Some(95.));
        b.break_damage = None;
        let mut r = build_at(UnitId(2), 1317, Some(0.));
        r.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 2.,
        });
        s.install_lineup(
            &[b, build_at(UnitId(1), 1220, Some(0.)), r],
            TeamBuild {
                initiator,
                ..Default::default()
            },
        )
        .unwrap();
        let result = play(&s, &[(0, Ultimate, None)]);
        let weaknesses = &state(&result, UnitId(3))
            .weaknesses
            .as_ref()
            .unwrap()
            .attached;
        assert_eq!(
            weaknesses,
            &[
                Element::Fire,
                if initiator.is_some() {
                    Element::Wind
                } else {
                    Element::Imaginary
                }
            ]
            .into()
        );
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn e1_increases_a_single_conversion_instead_of_granting_a_second_hit() {
    let mut b = build(BASE);
    b.eidolons = 1;
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.toughness_broken = true;
    s.mechanics.toughness.insert(UnitId(2), 0.);
    let s = install(s, b);
    let result = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
    let hits: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == "super_break_damage")
        .map(|e| e.amount.unwrap())
        .collect();
    // 10 点战技受 50% 效率加成，一魂追加 125 固定。两段分别按 100% 转化。
    assert_eq!(hits, vec![150., 1250.]);
}

#[test]
fn b1_transfers_break_effect_only_to_allies_for_the_opening_turn() {
    let mut b = build(BASE);
    b.traces.b1 = true;
    b.break_damage.as_mut().unwrap().break_effect = 1.;
    let mut s = raw(Front, 1);
    s.ally_skill_points.initial = 0;
    s.allies[1].stats.speed = 200.;
    s.allies[1].actions = vec![action(
        "ally",
        vec![Effect::ElementalToughness {
            amount: 10.,
            efficiency: 0.,
            ignore_weakness: 0.,
            super_break: None,
            element: Element::Fire,
            break_damage: build(BASE).break_damage.unwrap(),
            target: Target::AllEnemies,
        }],
    )];
    s.waves[0][0].stats.toughness_broken = true;
    s.mechanics.toughness.insert(UnitId(2), 0.);
    let r = simulate(&install(s, b), 42).unwrap();
    close(
        state(&r, UnitId(2)).hp,
        100000. - 100. * (1. + 0.5 + 0.24) * 0.6,
    );
}

#[test]
fn e1_rearms_on_an_in_place_boss_phase_change() {
    let mut b = build(BASE);
    b.eidolons = 1;
    let mut s = raw(Front, 1);
    s.max_actions = 3;
    s.waves[0][0].initial_hp = 12.;
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 100000.,
            toughness: Some(500.),
            actions: None,
            clear_modifiers: false,
        }],
    );
    let r = play(&install(s, b), &[(0, Basic, Some(UnitId(2))); 3]);
    assert_eq!(state(&r, UnitId(2)).phase, 2);
    close(state(&r, UnitId(2)).toughness, 365.);
}

#[test]
fn technique_extra_conversion_only_applies_to_broken_opening_target() {
    for broken in [false, true] {
        let mut s = raw(Front, 1);
        s.mechanics.currency_wars.clear();
        s.waves[0][0].stats.toughness_broken = broken;
        if broken {
            s.mechanics.toughness.insert(UnitId(2), 0.);
        }
        let mut b = build(BASE);
        b.technique = true;
        let hit = Effect::ElementalToughness {
            element: Element::Fire,
            amount: 10.,
            efficiency: 0.,
            ignore_weakness: 0.,
            super_break: None,
            break_damage: b.break_damage.unwrap(),
            target: Target::AllEnemies,
        };
        s.mechanics.register_trigger_at(
            -70,
            Trigger::new(UnitId(1), BattleEvent::BattleStart, vec![hit.clone()]),
        );
        s.mechanics.register_trigger_at(
            -55,
            Trigger::new(UnitId(1), BattleEvent::BattleStart, vec![hit]),
        );
        s.install_lineup_with_fixed_allies(
            &[b],
            TeamBuild {
                initiator: Some(UnitId(1)),
                ..Default::default()
            },
        )
        .unwrap();
        s.max_av = 1.;
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, UnitId(2)).hp,
            100000. - if broken { 270. } else { 162. },
        );
    }
}

#[test]
fn back_e6_advances_the_highest_damage_front_member() {
    let mut ends = Vec::new();
    for rank in [5, 6] {
        let mut s = with_party(
            vec![
                (unit(UnitId(0), 100.), Back),
                (unit(UnitId(1), 1.), Front),
                (unit(UnitId(2), 200.), Front),
            ],
            1,
        );
        s.mechanics.currency_wars[2] = CurrencyWarsPanel {
            row: Front,
            ..Default::default()
        };
        s.allies[2].actions = vec![action("strong", vec![damage(20., Target::AllEnemies)])];
        s.max_av = 55.;
        s.max_actions = 12;
        let mut b = build(S2);
        b.eidolons = rank;
        let r = simulate(&install(s, b), 42).unwrap();
        ends.push((
            state(&r, UnitId(1)).remaining_distance,
            state(&r, UnitId(2)).remaining_distance,
        ));
    }
    close(ends[0].0, ends[1].0);
    close(ends[0].1 - ends[1].1, 2000.);
}

#[test]
fn v48_back_blast_uses_current_hp_to_distinguish_equivalent_centers() {
    for lower in [1, 2] {
        let mut s = raw(Back, 4);
        s.max_av = 1.;
        // 较低当前生命反而拥有较高生命百分比。两个内侧目标的邻位和削韧条件一致。
        s.waves[0][lower].initial_hp = 50000.;
        s.waves[0][lower].stats.max_hp = 50000.;
        s.waves[0][3 - lower].initial_hp = 75000.;
        let s = install(s, build(S2));
        for seed in [1, 2, 42, 123] {
            let result = simulate(&s, seed).unwrap();
            for (i, f) in s.waves[0].iter().enumerate() {
                assert_eq!(
                    state(&result, f.id).toughness,
                    if i.abs_diff(lower) <= 1 { 485. } else { 500. },
                    "seed {seed} center {lower} victim {i}"
                );
            }
        }
    }
}
#[test]
fn v48_back_blast_favors_two_neighbors_over_one_when_other_scores_match() {
    let mut s = raw(Back, 3);
    s.max_av = 1.;
    let s = install(s, build(S2));
    for seed in 0..8 {
        let r = simulate(&s, seed).unwrap();
        for f in &s.waves[0] {
            close(state(&r, f.id).toughness, 485.);
        }
    }
}

#[test]
fn automatic_zone_opening_reserves_a_point_and_basic_favors_fire_weakness() {
    for id in [BASE, S2] {
        let mut s = raw(Front, 2);
        s.ally_skill_points.initial = 1;
        s.mechanics.natural_weaknesses.insert(UnitId(2), vec![]);
        let mut s = install(s, build(id));
        assert_eq!(s.mechanics.ultimate_priority[&UnitId(0)], 20);
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        close(state(&r, UnitId(2)).toughness, 500.);
        close(state(&r, UnitId(3)).toughness, 490.);
    }
}
#[test]
fn v48_auto_skill_respects_zone_and_sp_without_restricting_manual_play() {
    for id in [BASE, S2] {
        for (zone, points, skill) in [(false, 1, true), (true, 3, false), (true, 4, true)] {
            let mut s = raw(Front, 3);
            s.ally_skill_points.initial = points;
            let mut b = build(id);
            b.technique = zone;
            let s = install(s, b);
            let r = simulate(&s, 42).unwrap();
            assert_eq!(
                r.ally_skill_points,
                if skill { points - 1 } else { points + 1 },
                "{id} zone {zone} sp {points}"
            );
            if skill {
                for foe in &s.waves[0] {
                    close(state(&r, foe.id).toughness, 485.);
                }
            }
            let manual = play(&s, &[(0, Skill, Some(UnitId(2)))]);
            close(state(&manual, UnitId(4)).toughness, 500.);
        }
    }
}
#[test]
fn v48_back_blast_skips_hidden_candidates_and_can_prefer_fire_weakness() {
    for hide in [false, true] {
        let mut s = raw(Back, 4);
        s.max_av = 1.;
        s.waves[0][1].initial_hp = 50000.;
        s.waves[0][2].initial_hp = 70000.;
        if hide {
            let hidden = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
            s.mechanics.register_trigger_at(
                -90,
                Trigger::new(UnitId(3), BattleEvent::BattleStart, vec![hidden]),
            );
        } else {
            s.mechanics
                .natural_weaknesses
                .get_mut(&UnitId(3))
                .unwrap()
                .clear();
        }
        let s = install(s, build(S2));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).toughness, 500.);
        close(state(&r, UnitId(5)).toughness, 485.);
        if hide {
            close(state(&r, UnitId(3)).hp, 50000.);
        }
    }
}

#[test]
fn e2_constant_resistance_reduction_survives_both_phase_policies() {
    for clear in [true, false] {
        let mut b = build(BASE);
        b.eidolons = 2;
        let mut s = raw(Front, 1);
        super::phase_first_enemy(&mut s, 1., clear);
        s.mechanics.enemy_phases.get_mut(&UnitId(2)).unwrap()[0].toughness = Some(500.);
        s.max_actions = 2;
        let r = play(&install(s, b), &[(0, Basic, Some(UnitId(2))); 2]);
        let boss = state(&r, UnitId(2));
        assert_eq!(boss.phase, 2);
        assert_eq!(
            boss.modifiers
                .iter()
                .filter(|m| m.id == "dahlia/resistance")
                .count(),
            1
        );
    }
}

#[test]
fn opening_blast_converts_fugue_super_break_once_per_target() {
    for n in [1, 3] {
        for reverse in [false, true] {
            let mut s = with_party(
                vec![
                    (unit(UnitId(0), 100.), Back),
                    (unit(UnitId(1), 100.), Front),
                ],
                n,
            );
            let mut party = [build(S2), build_at(UnitId(1), 122502, Some(0.))];
            party[1].break_damage = party[0].break_damage;
            if reverse {
                party.reverse();
            }
            s.install_lineup(&party, TeamBuild::default()).unwrap();
            s.max_av = 1.;
            let mut baseline = s.clone();
            baseline
                .mechanics
                .modifier_definitions
                .get_mut("fugue.super_break")
                .unwrap()
                .properties
                .clear();
            let control = simulate(&baseline, 42).unwrap();
            let r = simulate(&s, 42).unwrap();
            for enemy in &s.waves[0] {
                let end = state(&r, enemy.id);
                close(end.toughness, 485.);
                assert!(state(&control, enemy.id).hp - end.hp > 0.);
            }
        }
    }
}
