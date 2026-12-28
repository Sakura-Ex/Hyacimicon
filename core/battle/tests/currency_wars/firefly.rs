//! 流萤。使用固定攻击力与击破系数分别观察直接伤害、削韧和超击破。
use super::{add_elements, build_at, elation_scene, enemy_loss, play};
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;
const BASE: u32 = 1310;
const S2: u32 = 131002;
const SAM: UnitId = UnitId(0);
const PARTNER: UnitId = UnitId(1);
const FIRST: UnitId = UnitId(2);
const SECOND: UnitId = UnitId(3);
const THIRD: UnitId = UnitId(4);
fn raw(base: bool) -> Scenario {
    with_foes(base, 3)
}
fn with_foes(base: bool, n: usize) -> Scenario {
    let mut s = elation_scene(
        vec![(unit(SAM, 100.), Front), (unit(PARTNER, 1.), Front)],
        n,
        base,
    );
    add_elements(&mut s, &[Element::Fire]);
    for foe in &mut s.waves[0] {
        foe.stats.toughness_broken = false;
        s.mechanics.toughness.insert(foe.id, 500.);
        s.mechanics.max_toughness.insert(foe.id, 500.);
        s.mechanics
            .natural_weaknesses
            .insert(foe.id, vec![Element::Physical]);
    }
    s
}
fn build(id: u32, energy: f64) -> CharacterBuild {
    let mut b = build_at(SAM, id, Some(energy));
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    b
}
fn installed(mut s: Scenario, b: CharacterBuild) -> Scenario {
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
#[test]
fn ordinary_skill_floors_hp_fills_energy_and_advances_only_the_next_turn() {
    for (initial, hp) in [(1000., 600.), (200., 1.)] {
        let mut s = raw(true);
        s.allies[0].initial_hp = initial;
        let mut s = installed(s, build(BASE, 0.));
        let r = play(&s, &[(0, Skill, Some(SECOND))]);
        close(state(&r, SAM).hp, hp);
        close(state(&r, SAM).energy, 240.);
        close(enemy_loss(&r, 1), 18.);
        assert_eq!(r.ally_skill_points, 2);
        s.max_actions = 3;
        let r = play(
            &s,
            &[
                (0, Skill, Some(SECOND)),
                (0, Basic, Some(FIRST)),
                (0, Basic, Some(FIRST)),
            ],
        );
        close(r.elapsed_av, 275.);
        close(enemy_loss(&r, 0), 18.);
    }
}
#[test]
fn combustion_pulls_sam_then_expires_on_its_own_clock() {
    let mut s = installed(raw(true), build(BASE, 240.));
    s.max_actions = 5;
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Basic, Some(FIRST)),
            (0, Basic, Some(FIRST)),
            (0, Basic, Some(FIRST)),
            (0, Basic, Some(SECOND)),
        ],
    );
    close(enemy_loss(&r, 0), 54.);
    close(enemy_loss(&r, 1), 9.);
    let expiry = 10000. / 70.;
    close(r.elapsed_av, expiry + 100. - (expiry - 125.) * 1.6);
}
#[test]
fn enhanced_skill_implants_all_three_before_reducing_toughness() {
    for rank in 0..=6 {
        let mut b = build(BASE, 240.);
        b.eidolons = rank;
        let mut s = raw(true);
        s.allies[0].initial_hp = 500.;
        let mut s = installed(s, b);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(SECOND))]);
        close(r.elapsed_av, 0.);
        close(state(&r, SAM).hp, 750.);
        assert_eq!(r.ally_skill_points, if rank == 0 { 2 } else { 3 });
        for (id, base) in [(FIRST, 15.), (SECOND, 30.), (THIRD, 15.)] {
            close(
                state(&r, id).toughness,
                500. - base * if rank == 6 { 2. } else { 1.5 },
            );
        }
    }
}
#[test]
fn base_energy_floor_and_forked_action_choices_do_not_leak() {
    let s = installed(raw(true), build(BASE, 0.));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut session);
    close(super::observed(&d, SAM).energy, 120.);
    let fork = session.fork().unwrap();
    let basic = super::play_steps(&s, session, &[(0, Basic, Some(FIRST))]);
    let skill = super::play_steps(&s, fork, &[(0, Skill, Some(FIRST))]);
    close(state(&basic, SAM).energy, 140.);
    close(state(&basic, SAM).hp, 1000.);
    close(state(&skill, SAM).hp, 600.);
    close(state(&skill, SAM).energy, 240.);
}
#[test]
fn s2_auto_uses_the_enhanced_attack_after_the_base_deadline() {
    let mut s = installed(raw(false), build(S2, 0.));
    s.max_actions = 5;
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 187.5);
    assert!(enemy_loss(&r, 1) > 0.);
}

fn broken(s: &mut Scenario) {
    for foe in &mut s.waves[0] {
        foe.stats.toughness_broken = true;
        s.mechanics.toughness.insert(foe.id, 0.);
    }
}

#[test]
fn upgraded_super_break_thresholds_and_direct_damage_cap_are_independent() {
    for (be, rate) in [(1.49_f64, 0.), (1.5, 1.), (2.99, 1.), (3., 1.5), (4., 1.5)] {
        let mut s = raw(true);
        broken(&mut s);
        let mut b = build(BASE, 240.);
        b.break_damage.as_mut().unwrap().break_effect = be;
        b.traces.b2 = true;
        let mut s = installed(s, b);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(SECOND))]);
        let main = 10. * (2. + 0.2 * be.min(3.6)) + 100. * 4.5 * (1. + be) * 1.2 * rate;
        close(enemy_loss(&r, 1), main);
        close(enemy_loss(&r, 0), main / 2.);
        close(enemy_loss(&r, 2), main / 2.);
    }
}

#[test]
fn dahlia_zone_stacks_with_sams_conversion_in_both_install_orders() {
    let run = |zone, trace, reverse| {
        let mut s = raw(true);
        broken(&mut s);
        let mut sam = build(BASE, 240.);
        sam.break_damage.as_mut().unwrap().break_effect = 1.5;
        sam.traces.b2 = trace;
        let mut d = build_at(PARTNER, 1321, Some(0.));
        d.technique = zone;
        d.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        let mut party = [sam, d];
        if reverse {
            party.reverse();
        }
        s.install_lineup(&party, TeamBuild::default()).unwrap();
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(SECOND))]);
        enemy_loss(&r, 1)
    };
    let combined = run(true, true, false);
    close(combined, run(true, true, true));
    let zone_only = run(true, false, false);
    assert!(combined > zone_only && combined > run(false, true, false));
    // 完全燃烧与大丽花各加 50% 击破效率，强化战技中心削韧从 45 提高到 60。
    let conversion = |stance: f64| 100. * (stance / 10.) * (1. + 1.5) * 1.2;
    close(combined - zone_only, conversion(60.));
    close(
        run(false, true, false) - run(false, false, false),
        conversion(45.),
    );
}
#[test]
fn second_eidolon_grants_one_extra_turn_for_simultaneous_breaks() {
    for rank in [1, 2] {
        let mut s = raw(true);
        for t in s.mechanics.toughness.values_mut() {
            *t = 1.;
        }
        let mut b = build(BASE, 240.);
        b.eidolons = rank;
        let mut s = installed(s, b);
        s.max_actions = 3;
        let r = play(
            &s,
            &[
                (0, Ultimate, None),
                (0, Skill, Some(SECOND)),
                (0, Basic, Some(SECOND)),
            ],
        );
        close(r.elapsed_av, if rank == 1 { 62.5 } else { 0. });
        assert!(s.waves[0].iter().all(|u| state(&r, u.id).toughness == 0.));
    }
}

#[test]
fn reversed_installation_preserves_sam_and_phainon_replacement() {
    for fatal in [true, false] {
        let run = |reverse: bool| {
            let mut s = with_foes(true, 1);
            s.mechanics.base_speed.insert(PARTNER, 100.);
            s.allies[1].stats.speed = 100.;
            let mut party = [build(BASE, 0.), build_at(PARTNER, 1408, None)];
            if reverse {
                party.reverse();
            }
            s.install_lineup(&party, TeamBuild::default()).unwrap();
            s.mechanics.resources.get_mut(&PARTNER).unwrap().initial = 15.;
            if fatal {
                let foe = &mut s.waves[0][0];
                foe.stats.speed = 80.;
                foe.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
            }
            s.max_actions = if fatal { 4 } else { 9 };
            s.max_av = 2000.;
            simulate(&s, 42).unwrap()
        };
        let a = run(false);
        let b = run(true);
        for r in [&a, &b] {
            let sam = state(r, SAM);
            assert!(
                sam.alive && !sam.absent,
                "fatal={fatal}, AV={}, actions={}",
                r.elapsed_av,
                r.actions
            );
            close(sam.hp, 1000.);
            close(sam.energy, 120.);
            const KHASLANA: UnitId = UnitId(3);
            let k = state(r, KHASLANA);
            assert!(k.absent);
            assert_eq!(k.dynamic_values[&"phainon.remaining".into()] > 0., fatal);
        }
        close(a.elapsed_av, b.elapsed_av);
        close(enemy_loss(&a, 0), enemy_loss(&b, 0));
    }
}

#[test]
fn overload_heals_once_implants_every_enemy_and_counts_whole_speed_steps() {
    for (star, step) in [(1, 35.), (2, 30.), (3, 25.), (4, 20.)] {
        for delta in [-0.1, 0.] {
            let mut s = raw(false);
            let mut b = build(S2, 240.);
            b.stars = star;
            s.allies[0].stats.speed = 6. * step + delta - 60.;
            s.allies[0].initial_hp = 250.;
            let s = installed(s, b);
            let r = play(&s, &[(0, Ultimate, None)]);
            close(state(&r, SAM).hp, 750.);
            close(state(&r, SAM).energy, 5.);
            assert_eq!(r.ally_skill_points, 3);
            assert_eq!(s.waves[0].len(), 3);
            for (i, enemy) in s.waves[0].iter().enumerate() {
                close(
                    state(&r, enemy.id).toughness,
                    500. - if delta < 0. { 35. } else { 36. },
                );
                let power = [125., 200., 275., 350.][star as usize - 1];
                close(enemy_loss(&r, i), 27. * power / 100. * 1.25);
            }
        }
    }
}
#[test]
fn s2_fixed_energy_and_enhanced_skill_cost() {
    for (kind, gain, sp) in [(Basic, 10., 4), (Skill, 15., 2)] {
        let mut s = installed(raw(false), build(S2, 0.));
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, kind, Some(SECOND))]);
        close(r.elapsed_av, 0.);
        close(state(&r, SAM).energy, 5. + gain);
        assert_eq!(r.ally_skill_points, sp);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn overload_converts_once_per_target_and_only_after_break() {
    for (star, stance, rate) in [(1, 34., 0.8), (2, 35., 1.), (3, 36., 1.2), (4, 38., 1.4)] {
        let mut s = raw(false);
        s.waves[0][0].stats.toughness_broken = true;
        s.mechanics.toughness.insert(FIRST, 0.);
        s.mechanics.toughness.insert(SECOND, 1.);
        s.mechanics.toughness.insert(THIRD, 25.);
        let mut b = build(S2, 240.);
        b.stars = star;
        let s = installed(s, b);
        let r = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
        let mut hits: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "super_break_damage")
            .map(|e| e.amount.unwrap())
            .collect();
        hits.sort_by(f64::total_cmp);
        assert_eq!(hits.len(), 2, "{hits:?}");
        let power = [125., 200., 275., 350.][star as usize - 1];
        let damage = 10. * stance * rate * power / 100. * 1.25;
        close(hits[0], damage * 0.6);
        close(hits[1], damage);
    }
}
#[test]
fn technique_applies_fire_weakness_before_the_first_basic_in_each_wave() {
    let mut s = with_foes(true, 2);
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 1.;
    let mut b = build(BASE, 0.);
    b.technique = true;
    s.max_actions = 3;
    let s = installed(s, b);
    let r = play(&s, &[(0, Basic, Some(SECOND))]);
    close(enemy_loss(&r, 1), 27.);
    close(state(&r, SECOND).toughness, 470.);
}

#[test]
fn battle_cry_refills_and_advances_only_on_wave_one() {
    let mut s = with_foes(false, 2);
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 1.;
    let mut s = installed(s, build(S2, 0.));
    s.max_actions = 3;
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            // 终结技击杀首波敌人，接下来的两次普攻都选择第二波的同模板实例。
            (0, Basic, Some(SECOND)),
            (0, Basic, Some(SECOND)),
        ],
    );
    assert!(!state(&r, FIRST).alive);
    assert!(state(&r, SECOND).alive);
    close(state(&r, SAM).energy, 25.);
    close(r.elapsed_av, 62.5);
}

#[test]
fn first_trace_counts_broken_targets_and_delays_the_timer_up_to_three_times() {
    let mut s = raw(true);
    for t in s.mechanics.toughness.values_mut() {
        *t = 1.;
    }
    let mut b = build(BASE, 240.);
    b.traces.b1 = true;
    let mut s = installed(s, b);
    s.max_actions = 5;
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Skill, Some(SECOND)),
            (0, Basic, Some(SECOND)),
            (0, Basic, Some(SECOND)),
            (0, Basic, Some(SECOND)),
        ],
    );
    close(state(&r, SAM).dynamic_values[&"firefly.delays".into()], 3.);
    let expiry = 13000. / 70.;
    close(r.elapsed_av, expiry + 100. - (expiry - 125.) * 1.6);
}

#[test]
fn attack_conversion_uses_only_complete_tens_over_eighteen_hundred() {
    for (atk, be) in [(1809., 0.), (1810., 0.008), (1821., 0.016)] {
        let mut s = raw(true);
        s.allies[0].stats.attack = atk;
        s.mechanics.base_attack.insert(SAM, atk);
        let mut b = build(BASE, 240.);
        b.traces.b3 = true;
        let mut s = installed(s, b);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(SECOND))]);
        close(enemy_loss(&r, 1), atk * (2. + 0.2 * be) * 0.9);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn skill_and_trace_settle_separately_and_do_not_hit_a_revived_target() {
    for lethal in [false, true] {
        let mut s = with_foes(false, 1);
        broken(&mut s);
        if lethal {
            let foe = &mut s.waves[0][0];
            foe.initial_hp = 100.;
            foe.revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
        }
        let mut b = build(S2, 0.);
        b.traces.b2 = true;
        b.break_damage.as_mut().unwrap().break_effect = 1.5;
        let s = installed(s, b);
        let r = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
        let hits: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "super_break_damage")
            .map(|e| e.amount.unwrap())
            .collect();
        assert_eq!(hits.len(), if lethal { 1 } else { 2 }, "{hits:?}");
        if !lethal {
            close(hits[0], 340. * 2.5 * 0.8 * 1.5625);
            close(hits[1], 340. * 2.5 * 1.5625);
        }
    }
}

#[test]
fn combustion_and_extra_turn_variables_do_not_reuse_template_slots() {
    for id in [BASE, S2] {
        for key in ["firefly.delays", "firefly.extra_turn_used"] {
            let mut s = raw(id == BASE);
            s.mechanics
                .dynamic_values
                .entry(SAM)
                .or_default()
                .insert(key.into(), 1.);
            super::rejected_install(&mut s, |s| {
                s.install_lineup_with_fixed_allies(&[build(id, 0.)], TeamBuild::default())
            });
        }
    }
}
#[test]
fn burn_reduction_is_maximal_and_out_of_form_it_tracks_lost_hp() {
    for (initial, loss) in [(1000., 100.), (600., 80.), (200., 60.)] {
        let mut s = raw(true);
        s.allies[0].initial_hp = initial;
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
        let s = installed(s, build(BASE, 0.));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, SAM).hp, initial - loss);
    }
    let mut s = raw(true);
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
    let mut s = installed(s, build(BASE, 240.));
    s.max_actions = 3;
    let r = play(&s, &[(0, Ultimate, None), (0, Basic, Some(FIRST))]);
    close(state(&r, SAM).hp, 940.);
}

#[test]
fn auto_blast_prefers_two_neighbors_until_an_edge_boss_takes_priority() {
    for boss in [false, true] {
        let mut s = raw(true);
        if boss {
            s.mechanics.boss_enemies.insert(FIRST);
        }
        let mut s = installed(s, build(BASE, 240.));
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        for (i, stance) in if boss {
            [45., 22.5, 0.]
        } else {
            [22.5, 45., 22.5]
        }
        .into_iter()
        .enumerate()
        {
            close(state(&r, s.waves[0][i].id).toughness, 500. - stance);
        }
    }
}

#[test]
fn automatic_basic_priority_overrides_skill_priority_in_both_forms() {
    for id in [BASE, S2] {
        for prefer_basic in [false, true] {
            let mut s = raw(id == BASE);
            // S2 首先释放开场终结技。
            if id == S2 {
                s.max_actions = 2;
            }
            s.ally_skill_points.initial = 1;
            s.mechanics
                .auto_profiles
                .entry(PARTNER)
                .or_default()
                .tags
                .insert(AutoTag::AlwaysNeedsPoint);
            if prefer_basic {
                s.mechanics
                    .auto_profiles
                    .entry(SAM)
                    .or_default()
                    .tags
                    .insert(AutoTag::PreferBasic);
            }
            let s = installed(s, build(id, 0.));
            assert_eq!(
                s.mechanics.ultimate_priority[&SAM],
                if id == BASE { 10 } else { 20 }
            );
            let result = simulate(&s, 42).unwrap();
            assert_eq!(result.ally_skill_points, if prefer_basic { 2 } else { 0 });
        }
    }
}
