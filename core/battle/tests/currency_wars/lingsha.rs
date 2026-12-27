//! 052 灵砂。分别观察浮元的行动轴、剩余次数和插入攻击。
use super::{add_elements, build_at, enemy_loss as loss, play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const L: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const F: UnitId = UnitId(2);
const BASE: u32 = 1222;
const S2: u32 = 122202;
fn build(id: u32) -> CharacterBuild {
    build_at(L, id, Some(0.))
}
fn raw(row: BattleRow, n: usize, speed: f64) -> Scenario {
    let mut s = quantum_scene(vec![(unit(L, speed), row), (unit(A, 1.), Front)], n);
    add_elements(&mut s, &[Element::Fire]);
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
fn left(r: &BattleResult) -> f64 {
    state(r, L).dynamic_values[&"lingsha.remaining".into()]
}
#[test]
fn basic_energy_depends_on_trace_and_does_not_summon() {
    for (enabled, energy) in [(false, 20.), (true, 30.)] {
        let mut b = build(BASE);
        b.traces.b2 = enabled;
        let r = play(&setup(raw(Front, 2, 100.), b, 1), &[(0, Basic, Some(F))]);
        close(loss(&r, 0), 10.);
        close(loss(&r, 1), 0.);
        close(state(&r, L).energy, energy);
        assert_eq!(r.ally_skill_points, 4);
        close(left(&r), 0.);
    }
}
#[test]
fn skill_heals_summons_advances_and_caps_charges() {
    let mut s = raw(Front, 2, 300.);
    s.allies[1].initial_hp = 100.;
    let mut s = setup(s, build(BASE), 1);
    let r = play(&s, &[(0, Skill, None)]);
    close(loss(&r, 0), 8.);
    close(loss(&r, 1), 8.);
    close(state(&r, A).hp, 521.4);
    close(state(&r, L).energy, 30.);
    close(left(&r), 3.);
    close(r.summon_axes[0].remaining_distance, 8000.);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, None), (0, Skill, None)]);
    close(left(&r), 5.);
    assert_eq!(r.ally_skill_points, 1);
}
#[test]
fn technique_expires_after_three_natural_turns() {
    let mut b = build(BASE);
    b.technique = true;
    let r = simulate(&setup(raw(Front, 1, 10.), b, 3), 42).unwrap();
    close(loss(&r, 0), 45.);
    close(left(&r), 0.);
    close(r.elapsed_av, 30000. / 90.);
    assert!(!r.summon_axes[0].present);
}
#[test]
fn ultimate_advances_existing_axis_and_does_not_create_one() {
    for present in [true, false] {
        let mut b = build(BASE);
        b.initial_energy = Some(110.);
        b.technique = present;
        let mut s = raw(Front, 1, 10.);
        s.allies[1].initial_hp = 100.;
        let r = play(
            &setup(s, b, if present { 2 } else { 1 }),
            &[(0, Ultimate, None)],
        );
        close(loss(&r, 0), if present { 30. } else { 15. });
        close(left(&r), if present { 2. } else { 0. });
        close(state(&r, A).hp, if present { 822.4 } else { 461.2 });
        close(state(&r, L).energy, 5.);
        close(r.elapsed_av, 0.);
    }
}
fn incoming(id: u32, hit: f64, trace: bool, count: u32) -> BattleResult {
    let mut b = build(id);
    b.technique = id == BASE;
    b.traces.b3 = trace;
    let mut s = raw(Front, 1, 10.);
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("strike", vec![damage(hit, Target::AllEnemies)])];
    simulate(&setup(s, b, count), 42).unwrap()
}
#[test]
fn trace_at_sixty_percent_preserves_charges_and_distance() {
    let r = incoming(BASE, 400., true, 2);
    close(loss(&r, 0), 15.);
    close(left(&r), 3.);
    close(state(&r, A).hp, 961.2);
    close(r.elapsed_av, 50.);
    close(r.summon_axes[0].remaining_distance, 5500.);
    close(loss(&incoming(BASE, 399., true, 2), 0), 0.);
    close(loss(&incoming(BASE, 400., false, 2), 0), 0.);
}
#[test]
fn wars_rescue_requires_strictly_below_half_health() {
    close(loss(&incoming(S2, 500., false, 2), 0), 0.);
    let r = incoming(S2, 501., false, 2);
    close(loss(&r, 0), 30.);
    close(r.elapsed_av, 50.);
    close(state(&r, A).hp, 860.2);
}
#[test]
fn wars_stars_control_fuyuan_damage_healing_and_speed() {
    for (stars, strength, rate, heal, speed) in [
        (1, 1., 1., 1., 90.),
        (2, 1.6, 1.25, 1.5, 150.),
        (3, 2.2, 1.8, 2., 210.),
        (4, 2.8, 2.8, 2.5, 270.),
    ] {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(Front, 1, 10.);
        s.allies[1].initial_hp = 50.;
        let r = simulate(&setup(s, b, 1), 42).unwrap();
        close(loss(&r, 0), 30. * strength * rate);
        close(state(&r, A).hp, 50. + 361.2 * heal);
        close(r.elapsed_av, 10000. / speed);
        assert!(r.summon_axes[0].present);
    }
}
#[test]
fn back_row_uses_automatic_free_skill() {
    let mut s = raw(Back, 1, 100.);
    s.allies[1].initial_hp = 100.;
    let r = simulate(&setup(s, build(S2), 1), 42).unwrap();
    close(loss(&r, 0), 22.);
    close(state(&r, A).hp, 521.4);
    assert_eq!(r.ally_skill_points, 3);
    close(state(&r, L).energy, 30.);
}
#[test]
fn wars_ultimate_inserts_without_resetting_natural_turn() {
    let mut b = build(S2);
    b.initial_energy = Some(110.);
    let r = play(&setup(raw(Front, 1, 100.), b, 2), &[(0, Ultimate, None)]);
    close(loss(&r, 0), 72.);
    close(r.elapsed_av, 0.);
    close(r.summon_axes[0].remaining_distance, 10000.);
}
#[test]
fn mixed_team_replays_in_either_install_order() {
    for row in [Front, Back] {
        let mut s = quantum_scene(
            vec![
                (unit(L, 100.), row),
                (unit(A, 110.), Front),
                (unit(F, 105.), Front),
            ],
            3,
        );
        add_elements(
            &mut s,
            &[Element::Fire, Element::Imaginary, Element::Quantum],
        );
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e9;
            foe.initial_hp = 1e9;
        }
        s.max_actions = 25;
        s.max_av = 2000.;
        s.ally_skill_points.initial = 3;
        let mut builds = [
            build(S2),
            build_at(A, 120802, Some(0.)),
            build_at(F, 131702, Some(0.)),
        ];
        let mut reverse = s.clone();
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        builds.reverse();
        reverse
            .install_lineup(&builds, TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 25);
        assert_eq!(
            format!("{r:?}"),
            format!("{:?}", simulate(&reverse, 42).unwrap())
        );
    }
}

#[test]
fn only_unbroken_fire_weak_enemy_takes_all_extra_hits() {
    for (rank, remaining) in [(0, 80.), (1, 70.), (6, 40.)] {
        let mut b = build(BASE);
        b.technique = true;
        b.eidolons = rank;
        b.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        let mut s = raw(Front, 3, 1.);
        for (i, foe) in s.waves[0].iter_mut().enumerate() {
            foe.stats.toughness_broken = i == 0;
            s.mechanics
                .toughness
                .insert(foe.id, if i == 0 { 0. } else { 100. });
            s.mechanics.max_toughness.insert(foe.id, 100.);
            s.mechanics
                .natural_weaknesses
                .insert(foe.id, if i == 2 { vec![] } else { vec![Element::Fire] });
        }
        let s = setup(s, b, 1);
        for seed in 1..=4 {
            let r = simulate(&s, seed).unwrap();
            close(state(&r, UnitId(3)).toughness, remaining);
            close(state(&r, UnitId(4)).toughness, 100.);
        }
    }
}
#[test]
fn fuyuan_cleanses_one_debuff_per_ally() {
    let mut b = build(BASE);
    b.technique = true;
    let mut s = setup(raw(Front, 1, 10.), b, 1);
    for key in ["first", "second"] {
        let status = timed_status(
            &mut s,
            key,
            StatusKind::Debuff,
            3,
            &[],
            None,
            Target::AllAllies,
        )
        .unwrap();
        s.mechanics
            .triggers
            .push(Trigger::new(A, BattleEvent::BattleStart, vec![status]));
    }
    let r = simulate(&s, 42).unwrap();
    for id in [L, A] {
        assert_eq!(
            state(&r, id)
                .modifiers
                .iter()
                .filter(|m| m.remaining_ticks == Some(3))
                .count(),
            1
        );
    }
}
#[test]
fn break_conversion_caps_at_two_hundred_percent() {
    for (value, attack, bonus) in [(1., 12.5, 1.1), (2., 15., 1.2), (3., 15., 1.2)] {
        let mut b = build(BASE);
        b.traces.b1 = true;
        b.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: value,
        });
        let mut s = raw(Front, 1, 100.);
        s.allies[1].initial_hp = 100.;
        let r = play(&setup(s, b, 1), &[(0, Skill, None)]);
        close(loss(&r, 0), attack * 0.8);
        close(state(&r, A).hp, 100. + (420. + 0.14 * attack) * bonus);
    }
}
#[test]
fn both_rescues_can_fire_on_the_same_enemy_attack() {
    let r = incoming(S2, 501., true, 3);
    close(loss(&r, 0), 60.);
    close(r.elapsed_av, 50.);
}
#[test]
fn all_ranks_and_rows_replay_with_a_fixed_seed() {
    for rank in 0..=6 {
        for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
            let mut b = build(id);
            b.eidolons = rank;
            b.technique = row == Front;
            b.traces = Traces {
                b1: true,
                b2: true,
                b3: true,
            };
            let s = setup(raw(row, 3, 100.), b, 15);
            let r = simulate(&s, 17).unwrap();
            assert_eq!(r.actions, 15);
            assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 17).unwrap()));
        }
    }
}

#[test]
fn healing_trait_applies_once_with_hyacine_in_either_order() {
    for reversed in [false, true] {
        let mut s = raw(Front, 1, 100.);
        add_elements(&mut s, &[Element::Wind]);
        for u in &s.allies {
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
        }
        let mut h = build_at(A, 140902, Some(0.));
        h.levels.memosprite_skill = 6;
        h.levels.memosprite_talent = 6;
        let mut builds = [build(S2), h];
        if reversed {
            builds.reverse();
        }
        s.install_lineup(
            &builds,
            TeamBuild {
                trait_status: vec![LineupTrait {
                    id: Some(201002),
                    members: 6,
                    active_threshold: 6,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        for panel in s.mechanics.currency_wars.iter().take(2) {
            assert_eq!(panel.reductions, vec![0.12]);
            close(panel.damage_bonus, 0.6);
        }
    }
}
#[test]
fn base_summon_can_return_after_expiry() {
    let mut b = build(BASE);
    b.technique = true;
    let s = setup(raw(Front, 1, 25.), b, 4);
    let r = play(&s, &[(0, Skill, None)]);
    close(loss(&r, 0), 53.);
    close(left(&r), 3.);
    assert!(r.summon_axes[0].present);
    close(r.summon_axes[0].remaining_distance, 8000.);
}
#[test]
fn back_row_earns_ten_energy_on_natural_fuyuan_turn() {
    let r = simulate(&setup(raw(Back, 1, 100.), build(S2), 2), 42).unwrap();
    close(state(&r, L).energy, 40.);
    close(loss(&r, 0), 62.);
    close(r.elapsed_av, 8000. / 90.);
}

#[test]
fn current_fuyuan_charges_health_and_points_drive_auto_refresh() {
    for (hp, points, expected) in [(501., 3, 4), (500., 3, 2), (1000., 4, 3)] {
        let mut s = raw(Front, 1, 400.);
        s.allies[1].initial_hp = hp;
        s.ally_skill_points.initial = points;
        let mut b = build(BASE);
        b.technique = true;
        let r = simulate(&setup(s, b, 1), 42).unwrap();
        assert_eq!(r.ally_skill_points, expected);
    }
    for id in [BASE, S2] {
        let mut s = raw(Front, 1, 400.);
        s.ally_skill_points.initial = 1;
        s.mechanics
            .auto_profiles
            .entry(A)
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        assert_eq!(
            simulate(&setup(s, build(id), 1), 42)
                .unwrap()
                .ally_skill_points,
            2
        );
    }
}

#[test]
fn healing_trait_uses_membership_even_without_lingsha_or_hyacine() {
    for tier in [0, 2, 4, 6] {
        let mut s = raw(Front, 1, 100.);
        s.mechanics.trait_status = vec![LineupTrait {
            id: Some(201002),
            members: 6,
            active_threshold: 6,
        }];
        let mut team = TeamBuild {
            trait_status: vec![LineupTrait {
                id: Some(201002),
                members: tier,
                active_threshold: tier,
            }],
            ..Default::default()
        };
        team.member_traits.insert(A, vec![201002, 201002]);
        s.allies[1].stats.healing_bonus = 0.1;
        s.install_lineup_with_fixed_allies(&[build(121002)], team)
            .unwrap();
        close(s.allies[0].stats.healing_bonus, 0.);
        close(s.allies[1].stats.healing_bonus, 0.1 + tier as f64 / 10.);
        let panel = &s.mechanics.currency_wars[1];
        assert_eq!(
            panel.reductions,
            if tier == 0 { vec![] } else { vec![0.12] }
        );
        close(panel.damage_bonus, if tier == 6 { 0.6 } else { 0. });
    }
}

#[test]
fn trace_and_season_rescue_share_the_hit_but_keep_independent_charges() {
    let r = incoming(S2, 501., true, 3);
    close(r.elapsed_av, 50.);
    close(loss(&r, 0), 60.);
    close(state(&r, A).hp, 1000.);
}

#[test]
fn sixth_rank_resistance_aura_survives_a_phase_that_clears_statuses() {
    let mut b = build(S2);
    b.eidolons = 6;
    let mut s = raw(Front, 1, 300.);
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.enemy_phases.insert(
        F,
        vec![EnemyPhase {
            max_hp: 1000.,
            clear_modifiers: true,
            ..Default::default()
        }],
    );
    let r = play(&setup(s, b, 1), &[(0, Basic, Some(F))]);
    let foe = state(&r, F);
    assert_eq!(foe.phase, 2);
    assert_eq!(
        foe.modifiers
            .iter()
            .filter(|m| m.id == "lingsha.resistance_down")
            .count(),
        1
    );
}
