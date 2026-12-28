//! 055 黑天鹅。攻击力 10、敌人零防御，单独核对奥迹层数和实际伤害。
use super::{add_elements, build_at, enemy_loss as loss, play, quantum_scene};
use crate::common::*;
use battle_core::{
    content::*, elements::Element, engine::simulate, expression::Expression, model::*,
    modifiers::Property,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const B: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const E: UnitId = UnitId(2);
const MID: UnitId = UnitId(3);
const BASE: u32 = 1307;
const S2: u32 = 130702;
fn build(id: u32) -> CharacterBuild {
    build_at(B, id, Some(0.))
}
fn scene(b: CharacterBuild, row: BattleRow, n: usize, count: u32) -> Scenario {
    let mut s = quantum_scene(vec![(unit(B, 100.), row), (unit(A, 1.), Front)], n);
    add_elements(
        &mut s,
        &[
            Element::Wind,
            Element::Fire,
            Element::Physical,
            Element::Thunder,
        ],
    );
    s.mechanics.base_speed.insert(B, 100.);
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = 3;
    s.max_actions = count;
    s.max_av = 2000.;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn accuracy(s: &mut Scenario) {
    let e = timed_status(
        s,
        "accuracy",
        StatusKind::Buff,
        30,
        &[Property::EffectHit],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/accuracy")
        .unwrap()
        .properties[0]
        .value = Expression::Constant { value: 1. };
    s.mechanics
        .register_trigger(Trigger::new(B, BattleEvent::BattleStart, vec![e]));
}
fn layers(r: &BattleResult, id: UnitId) -> u32 {
    state(r, id)
        .modifiers
        .iter()
        .filter(|m| m.id == "black_swan.arcana" && m.source == EventId::Unit(B))
        .map(|m| m.stacks)
        .sum()
}
#[test]
fn skill_applies_defense_down_only_to_the_blast() {
    let r = play(&scene(build(BASE), Front, 4, 1), &[(0, Skill, Some(MID))]);
    for (i, dmg) in [9., 9., 9., 0.].into_iter().enumerate() {
        close(loss(&r, i), dmg);
        assert_eq!(
            state(&r, UnitId(2 + i))
                .modifiers
                .iter()
                .any(|m| m.id == "black_swan.defense_down" && m.remaining_ticks == Some(3)),
            i < 3
        );
    }
    close(state(&r, B).energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn basic_adds_five_stacks_with_trace_and_hits_one_target() {
    let mut b = build(BASE);
    b.traces.b1 = true;
    let mut s = scene(b, Front, 3, 1);
    accuracy(&mut s);
    let r = play(&s, &[(0, Basic, Some(MID))]);
    close(loss(&r, 1), 10.);
    close(loss(&r, 0), 0.);
    assert_eq!(layers(&r, MID), 5);
    assert_eq!(layers(&r, E), 0);
    close(state(&r, B).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn ultimate_reveals_all_targets_before_damage() {
    let mut b = build(BASE);
    b.initial_energy = Some(120.);
    let r = play(&scene(b, Front, 3, 1), &[(0, Ultimate, None)]);
    for i in 0..3 {
        close(loss(&r, i), 15.);
    }
    close(state(&r, B).energy, 5.);
}
#[test]
fn natural_arcana_halves_then_rebuilds_and_hits_neighbors() {
    let mut b = build(BASE);
    b.traces.b1 = true;
    let mut s = scene(b, Front, 4, 2);
    accuracy(&mut s);
    s.waves[0][1].stats.speed = 90.;
    let r = play(&s, &[(0, Basic, Some(MID))]);
    close(loss(&r, 1), 10. + 24. + 5. * 1.2);
    close(loss(&r, 0), 18.);
    close(loss(&r, 2), 18.);
    close(loss(&r, 3), 0.);
    assert_eq!(layers(&r, MID), 4);
}
#[test]
fn detonation_keeps_stacks_and_avoids_natural_splash() {
    for element in [
        None,
        Some(Element::Wind),
        Some(Element::Physical),
        Some(Element::Fire),
        Some(Element::Thunder),
    ] {
        let mut b = build(BASE);
        b.traces.b1 = true;
        let mut s = scene(b, Front, 3, 2);
        accuracy(&mut s);
        s.allies[1].stats.speed = 90.;
        s.allies[1].actions = vec![action(
            "trigger",
            vec![Effect::Detonate {
                element,
                ratio: 1.,
                target: Target::AllEnemies,
            }],
        )];
        let r = play(&s, &[(0, Basic, Some(MID)), (1, Basic, None)]);
        close(loss(&r, 1), 40.);
        close(loss(&r, 0), 0.);
        close(loss(&r, 2), 0.);
        assert_eq!(layers(&r, MID), 6);
    }
}
#[test]
fn back_skill_spends_no_points_and_gains_memory_at_each_star() {
    for (stars, speed) in [(1, 160.), (2, 200.), (3, 240.), (4, 280.)] {
        let mut b = build(S2);
        b.stars = stars;
        let r = simulate(&scene(b, Back, 1, 1), 42).unwrap();
        close(r.elapsed_av, 10000. / speed);
        assert_eq!(r.ally_skill_points, 3);
        close(state(&r, B).dynamic_values[&"black_swan.memory".into()], 1.);
        assert_eq!(layers(&r, E), 6);
    }
}
#[test]
fn every_rank_and_form_replays_from_a_clean_scene() {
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
            let mut s = scene(b, row, 3, 12);
            for e in &mut s.waves[0] {
                e.stats.speed = 80.;
            }
            let r = simulate(&s, 55).unwrap();
            assert_eq!(r.actions, 12);
            assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 55).unwrap()));
        }
    }
}

#[test]
fn revealed_natural_tick_preserves_existing_stacks() {
    let mut b = build(BASE);
    b.eidolons = 2;
    b.initial_energy = Some(120.);
    let mut s = scene(b, Front, 1, 2);
    accuracy(&mut s);
    s.waves[0][0].stats.speed = 120.;
    let r = play(&s, &[(0, Ultimate, None)]);
    assert!((31..=32).contains(&layers(&r, E)));
}
#[test]
fn fifth_skill_consumes_one_memory_bar_and_fires_one_follow_up() {
    for (count, expected) in [(4, 4.), (6, 0.), (7, 1.)] {
        let s = scene(build(S2), Back, 1, count);
        let r = simulate(&s, 55).unwrap();
        close(
            state(&r, B).dynamic_values[&"black_swan.memory".into()],
            expected,
        );
        assert_eq!(r.ally_skill_points, 3);
        if count == 6 {
            assert!(loss(&r, 0) > 200.);
        }
    }
}
#[test]
fn entry_applies_thirty_stacks_per_enemy_at_e2() {
    for rank in [0, 2, 6] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let mut s = scene(b, Front, 3, 1);
        s.max_av = 1.;
        let r = simulate(&s, 55).unwrap();
        for i in 2..5 {
            assert_eq!(
                layers(&r, UnitId(i)),
                match rank {
                    0 => 0,
                    2 => 30,
                    _ => 60,
                }
            );
        }
    }
}

#[test]
fn resistance_reduction_requires_a_dot_on_the_actual_victim() {
    let mut b = build(BASE);
    b.eidolons = 1;
    b.traces.b1 = true;
    for target in [E, MID] {
        let mut s = scene(b.clone(), Front, 2, 2);
        accuracy(&mut s);
        let r = play(&s, &[(0, Basic, Some(E)), (0, Basic, Some(target))]);
        close(loss(&r, 0), if target == E { 22.5 } else { 10. });
        close(loss(&r, 1), if target == E { 0. } else { 10. });
    }
}

#[test]
fn kafka_and_guinaifen_detonations_keep_the_same_owners_in_either_order() {
    for row in [Front, Back] {
        let mut s = quantum_scene(
            vec![
                (unit(B, 100.), row),
                (unit(A, 110.), Front),
                (unit(E, 105.), Front),
            ],
            3,
        );
        add_elements(
            &mut s,
            &[
                Element::Fire,
                Element::Physical,
                Element::Wind,
                Element::Thunder,
            ],
        );
        for u in &s.allies {
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
        }
        for enemy in &mut s.waves[0] {
            enemy.stats.speed = 85.;
            enemy.stats.max_hp = 1e8;
            enemy.initial_hp = 1e8;
        }
        s.max_actions = 25;
        s.max_av = 2000.;
        s.ally_skill_points.initial = 3;
        let mut b = build(S2);
        b.eidolons = 2;
        b.traces.b1 = true;
        let mut builds = [
            b,
            build_at(A, 100502, Some(0.)),
            build_at(E, 121002, Some(0.)),
        ];
        let mut rev = s.clone();
        rev.mechanics.trait_status = vec![LineupTrait {
            id: Some(201002),
            members: 6,
            active_threshold: 6,
        }];
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        builds.reverse();
        rev.install_lineup(&builds, TeamBuild::default()).unwrap();
        let r = simulate(&s, 55).unwrap();
        let other = simulate(&rev, 55).unwrap();
        assert_eq!(r.actions, 25);
        for enemy in &s.waves[0] {
            assert!(layers(&r, enemy.id) > 0);
            assert_eq!(layers(&r, enemy.id), layers(&other, enemy.id));
            close(state(&r, enemy.id).hp, state(&other, enemy.id).hp);
        }
    }
}

#[test]
fn effect_hit_trace_increases_teammate_damage_and_caps_at_seventy_two_percent() {
    for (hit, total) in [(0., 10.), (1., 16.), (1.6, 17.2)] {
        let mut b = build(BASE);
        b.traces.b3 = true;
        let mut s = scene(b, Front, 1, 1);
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![action("ally", vec![damage(10., Target::AllEnemies)])];
        accuracy(&mut s);
        s.mechanics
            .modifier_definitions
            .get_mut("cw/status/accuracy")
            .unwrap()
            .properties[0]
            .value = Expression::Constant { value: hit };
        let r = play(&s, &[(1, Basic, None)]);
        close(loss(&r, 0), total);
    }
}
#[test]
fn technique_rolls_independently_for_every_enemy_with_a_stable_seed() {
    let mut b = build(BASE);
    b.technique = true;
    let mut s = scene(b, Front, 5, 1);
    s.max_av = 1.;
    let mut varied = false;
    for seed in 0..8 {
        let r = simulate(&s, seed).unwrap();
        let again = simulate(&s, seed).unwrap();
        for i in 2..7 {
            let n = layers(&r, UnitId(i));
            assert!(n >= 1);
            varied |= n != layers(&r, E);
            assert_eq!(n, layers(&again, UnitId(i)));
        }
    }
    assert!(varied);
}

#[test]
fn lethal_natural_tick_still_splashes_both_neighbors() {
    let mut b = build(BASE);
    b.traces.b1 = true;
    let mut s = scene(b, Front, 4, 2);
    accuracy(&mut s);
    s.waves[0][1].stats.speed = 90.;
    s.waves[0][1].initial_hp = 11.;
    s.max_av = 130.;
    let r = play(&s, &[(0, Basic, Some(MID))]);
    close(state(&r, MID).hp, 0.);
    close(loss(&r, 0), 18.);
    close(loss(&r, 2), 18.);
    close(loss(&r, 3), 0.);
}

#[test]
fn first_lethal_dot_can_complete_memory_before_the_next_turn() {
    let mut s = scene(build(S2), Back, 2, 3);
    accuracy(&mut s);
    s.mechanics
        .dynamic_values
        .get_mut(&B)
        .unwrap()
        .insert("black_swan.memory".into(), 4.);
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].initial_hp = 1.;
    s.max_av = 45.;
    let r = simulate(&s, 55).unwrap();
    close(state(&r, E).hp, 0.);
    close(state(&r, B).dynamic_values[&"black_swan.memory".into()], 0.);
    assert!(loss(&r, 1) > 30.);
}

#[test]
fn arcana_triggers_firekiss_once_without_changing_its_damage_element() {
    let mut s = quantum_scene(vec![(unit(B, 100.), Front), (unit(A, 1.), Front)], 1);
    s.mechanics.currency_wars.clear();
    add_elements(&mut s, &[Element::Wind, Element::Fire]);
    s.waves[0][0].stats.speed = 90.;
    s.max_actions = 2;
    let mut b = build(BASE);
    b.traces.b1 = true;
    s.install_lineup(&[b, build_at(A, 1210, Some(0.))], TeamBuild::default())
        .unwrap();
    accuracy(&mut s);
    let r = play(&s, &[(0, Basic, Some(E))]);
    close(loss(&r, 0), 10. + 30. * 1.07);
    assert_eq!(
        state(&r, E)
            .modifiers
            .iter()
            .filter(|m| m.id == "guinaifen.firekiss")
            .map(|m| m.stacks)
            .sum::<u32>(),
        1
    );
}

#[test]
fn back_firekiss_reads_arcana_as_burn_after_a_natural_tick() {
    let mut s = quantum_scene(vec![(unit(B, 100.), Front), (unit(A, 1.), Back)], 1);
    add_elements(&mut s, &[Element::Wind, Element::Fire]);
    s.waves[0][0].stats.speed = 300.;
    s.max_actions = 1;
    let mut b = build(S2);
    b.eidolons = 2;
    s.install_lineup(&[b, build_at(A, 121002, Some(0.))], TeamBuild::default())
        .unwrap();
    let r = simulate(&s, 55).unwrap();
    assert_eq!(
        state(&r, E)
            .modifiers
            .iter()
            .filter(|m| m.id == "guinaifen.firekiss")
            .map(|m| m.stacks)
            .sum::<u32>(),
        1
    );
}

#[test]
fn automatic_skill_crosses_basic_at_two_points() {
    for (points, after) in [(1, 2), (2, 1)] {
        let mut s = scene(build(BASE), Front, 3, 1);
        s.ally_skill_points.initial = points;
        let result = simulate(&s, 55).unwrap();
        assert_eq!(result.ally_skill_points, after);
    }
}
