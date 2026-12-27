//! 036 娜塔莎。治疗者 1000 生命、10 攻击，伤者生命上限单独指定。
use super::{add_elements, build_at, enemy_loss, play, quantum_scene};
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const BASE: u32 = 1105;
const S2: u32 = 110502;
const NATASHA: UnitId = UnitId(0);
const PATIENT_A: UnitId = UnitId(1);
const PATIENT_B: UnitId = UnitId(2);

fn build(id: u32) -> CharacterBuild {
    build_at(NATASHA, id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit(NATASHA, 100.), row),
            (unit(PATIENT_A, 1.), Front),
            (unit(PATIENT_B, 1.), Front),
        ],
        n,
    );
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
    }
    add_elements(&mut s, &[Element::Physical, Element::Thunder]);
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
fn patient(s: &mut Scenario, i: usize, hp: f64, max: f64) {
    s.allies[i].stats.max_hp = max;
    s.allies[i].initial_hp = hp;
}
fn curse(s: &mut Scenario) {
    let effects = (0..2)
        .map(|i| {
            timed_status(
                s,
                &format!("curse{i}"),
                StatusKind::Debuff,
                6,
                &[],
                None,
                Target::AllEnemies,
            )
            .unwrap()
        })
        .collect();
    s.waves[0][0].stats.speed = 400.;
    s.waves[0][0].actions = vec![action("curse", effects)];
}
fn curses(r: &BattleResult, id: UnitId) -> usize {
    state(r, id)
        .modifiers
        .iter()
        .filter(|m| m.id.contains("curse"))
        .count()
}

#[test]
fn front_forms_use_the_same_skill_and_check_the_exact_thirty_percent_boundary() {
    for id in [BASE, S2] {
        for (hp, heal) in [(299., 577.5), (300., 577.5), (301., 385.)] {
            let mut s = raw(Front, 1);
            patient(&mut s, 1, hp, 1000.);
            patient(&mut s, 2, 100., 1000.);
            let r = play(&install(s, build(id)), &[(0, Skill, Some(PATIENT_A))]);
            close(state(&r, PATIENT_A).hp, hp + heal);
            close(state(&r, PATIENT_B).hp, 100.);
            close(state(&r, NATASHA).energy, 30.);
            assert_eq!(r.ally_skill_points, 2);
        }
    }
}

#[test]
fn skill_and_basic_forks_keep_targets_energy_and_point_costs_separate() {
    let mut s = raw(Front, 2);
    s.allies[1].initial_hp = 200.;
    let s = install(s, build(BASE));
    let mut b = BattleSession::new(&s, 42).unwrap();
    let _ = super::next_decision(&mut b);
    let f = b.fork().unwrap();
    let basic = super::play_steps(&s, b, &[(0, Basic, Some(UnitId(4)))]);
    let skill = super::play_steps(&s, f, &[(0, Skill, Some(PATIENT_A))]);
    close(enemy_loss(&basic, 0), 0.);
    close(enemy_loss(&basic, 1), 10.);
    close(enemy_loss(&skill, 1), 0.);
    close(state(&basic, PATIENT_A).hp, 200.);
    close(state(&skill, PATIENT_A).hp, 777.5);
    close(state(&basic, NATASHA).energy, 20.);
    assert_eq!((basic.ally_skill_points, skill.ally_skill_points), (4, 2));
}

#[test]
fn periodic_heal_rechecks_low_hp_and_counts_recipient_turns() {
    for extended in [false, true] {
        let mut b = build(BASE);
        b.traces.b3 = extended;
        let mut s = raw(Front, 1);
        patient(&mut s, 1, 2400., 10000.);
        s.allies[1].stats.speed = 99.;
        s.max_actions = 7;
        let r = play(
            &install(s, b),
            &[
                (0, Skill, Some(PATIENT_A)),
                (1, Basic, None),
                (0, Basic, Some(UnitId(3))),
                (1, Basic, None),
                (0, Basic, Some(UnitId(3))),
                (1, Basic, None),
                (0, Basic, Some(UnitId(3))),
            ],
        );
        // 即时治疗后仍低于 30%，第一跳后过线，后续恢复正常值。
        close(
            state(&r, PATIENT_A).hp,
            2400. + 385. * 1.5 + 264. * 1.5 + 264. * if extended { 2. } else { 1. },
        );
    }
}

#[test]
fn skill_trace_dispels_one_debuff_from_its_selected_target_only() {
    for enabled in [false, true] {
        let mut b = build(BASE);
        b.traces.b1 = enabled;
        let mut s = raw(Front, 1);
        curse(&mut s);
        s.waves[0][0].stats.speed = 150.;
        s.max_actions = 2;
        let r = play(&install(s, b), &[(0, Skill, Some(PATIENT_A))]);
        assert_eq!(curses(&r, PATIENT_A), if enabled { 1 } else { 2 });
        assert_eq!(curses(&r, PATIENT_B), 2);
    }
}

#[test]
fn ultimate_checks_low_hp_separately_before_healing_and_e2_ticks_once() {
    for rank in [0, 2] {
        let mut b = build(BASE);
        b.initial_energy = Some(90.);
        b.eidolons = rank;
        let mut s = raw(Front, 1);
        patient(&mut s, 1, 1500., 5000.);
        patient(&mut s, 2, 1501., 5000.);
        s.allies[1].stats.speed = 500.;
        s.allies[2].stats.speed = 450.;
        s.max_actions = 5;
        let r = play(
            &install(s, b),
            &[
                (0, Ultimate, None),
                (1, Basic, None),
                (2, Basic, None),
                (1, Basic, None),
                (2, Basic, None),
            ],
        );
        close(
            state(&r, PATIENT_A).hp,
            1500. + 506. * 1.5 + if rank == 2 { 220. } else { 0. },
        );
        close(state(&r, PATIENT_B).hp, 1501. + 506.);
        close(state(&r, NATASHA).energy, 5.);
    }
}

#[test]
fn back_basic_star_speed_blast_and_charge_do_not_require_input() {
    for (stars, speed) in [(1, 160.), (2, 200.), (3, 240.), (4, 280.)] {
        let mut b = build(S2);
        b.stars = stars;
        let s = install(raw(Back, 3), b);
        let r = play(&s, &[]);
        close(r.elapsed_av, 10000. / speed);
        close(state(&r, NATASHA).energy, 30.);
        let mut hits = [enemy_loss(&r, 0), enemy_loss(&r, 1), enemy_loss(&r, 2)];
        hits.sort_by(f64::total_cmp);
        close(hits[2], 2. * hits[1]);
        assert!(hits[1] > 0.);
    }
}

#[test]
fn back_ultimate_heals_the_front_and_each_hot_expires_independently() {
    for (stars, immediate, tick) in [
        (1, 840., 560.),
        (2, 1260., 840.),
        (3, 1680., 1120.),
        (4, 2100., 1400.),
    ] {
        let mut b = build(S2);
        b.stars = stars;
        b.initial_energy = Some(90.);
        let mut s = raw(Back, 1);
        patient(&mut s, 1, 8000., 20000.);
        patient(&mut s, 2, 8000., 20000.);
        s.allies[0].initial_hp = 600.;
        s.allies[1].stats.speed = 1000.;
        s.max_actions = 4;
        let r = play(&install(s, b), &[(1, Basic, None); 3]);
        close(state(&r, NATASHA).hp, 600.);
        close(state(&r, PATIENT_A).hp, 8000. + immediate + 2. * tick);
        close(state(&r, PATIENT_B).hp, 8000. + immediate);
    }
}

#[test]
fn back_emergency_heals_the_injured_front_member_at_the_threshold_once() {
    for (stars, healing, shots) in [
        (1, 1120., 1.),
        (2, 1680., 1.),
        (3, 2240., 2.),
        (4, 2800., 2.),
    ] {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(Back, 1);
        patient(&mut s, 1, 3001., 10000.);
        patient(&mut s, 2, 3002., 10000.);
        s.waves[0][0].stats.speed = 1000.;
        s.waves[0][0].actions = vec![action("sweep", vec![damage(1., Target::AllEnemies)])];
        s.max_actions = 2;
        let r = simulate(&install(s, b), 42).unwrap();
        close(state(&r, PATIENT_A).hp, 2999. + healing);
        close(state(&r, PATIENT_B).hp, 3000. + healing * (shots - 1.));
    }
}

#[test]
fn back_attack_buff_and_eidolon_bonuses_apply_to_front_attacks() {
    for (stars, bonus) in [(1, 0.4), (2, 0.6), (3, 0.8), (4, 1.)] {
        for (rank, mul) in [(0, 1.), (3, 1.01), (5, 1.02)] {
            let mut b = build(S2);
            b.stars = stars;
            b.eidolons = rank;
            let mut s = raw(Back, 1);
            s.allies[1].stats.speed = 1000.;
            s.allies[1].actions = vec![action(
                "test",
                vec![Effect::Damage {
                    scale: Scale::Attack,
                    ratio: 1.,
                    flat: 0.,
                    hits: 1,
                    can_crit: false,
                    target: Target::AllEnemies,
                }],
            )];
            let r = simulate(&install(s, b), 42).unwrap();
            close(enemy_loss(&r, 0), 10. * (1. + bonus) * mul);
        }
    }
}

#[test]
fn back_bleed_uses_the_lower_of_target_hp_and_snapshotted_attack() {
    for (stars, power, attack, cap) in [
        (1, 1.25, 14., 10.),
        (2, 1.75, 16., 12.5),
        (3, 2.25, 18., 18.),
        (4, 2.75, 20., 28.),
    ] {
        for max in [8.5 * attack * cap, 100000.] {
            let mut b = build(S2);
            b.stars = stars;
            let mut s = raw(Back, 1);
            s.waves[0][0].stats.max_hp = max;
            s.waves[0][0].initial_hp = max;
            s.waves[0][0].stats.speed = 150.;
            let mut s = install(s, b);
            let before = simulate(&s, 42).unwrap();
            s.max_actions = 2;
            let after = simulate(&s, 42).unwrap();
            close(
                state(&before, UnitId(3)).hp - state(&after, UnitId(3)).hp,
                f64::min(attack * cap, max * 0.1) * power * 3.,
            );
        }
    }
}

fn pair(reverse: bool, rank: u8, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit(UnitId(0), 105.), Front),
            (unit(UnitId(1), 100.), Back),
        ],
        n,
    );
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
    }
    add_elements(&mut s, &[Element::Physical, Element::Thunder]);
    let mut builds = [
        build_at(UnitId(0), 100502, Some(0.)),
        build_at(UnitId(1), S2, Some(0.)),
    ];
    builds[1].eidolons = rank;
    for e in &mut s.waves[0] {
        e.stats.speed = 95.;
        s.mechanics.mind_control_excluded.insert(e.id);
    }
    if reverse {
        builds.reverse();
    }
    s.install_lineup(&builds, TeamBuild::default()).unwrap();
    s
}
#[test]
fn both_install_orders_keep_identical_bleed_and_follow_up_state() {
    for rank in 0..=6 {
        let run = |reverse| {
            let mut s = pair(reverse, rank, 3);
            s.max_actions = 20;
            let result = simulate(&s, 42).unwrap();
            assert!(enemy_loss(&result, 0) > 0.);
            #[cfg(feature = "diagnostics")]
            {
                let bytes = serde_json::to_vec(&s).unwrap();
                let copy = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
                assert_eq!(
                    serde_json::to_value(&result).unwrap(),
                    serde_json::to_value(simulate(&copy.battle, 42).unwrap()).unwrap()
                );
            }
            format!("{result:?}")
        };
        assert_eq!(run(true), run(false));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn kafka_detonation_and_natural_tick_share_natashas_snapshot_without_spending_a_turn() {
    for (rank, cap) in [(0, 10.), (6, 20.)] {
        let mut s = pair(false, rank, 1);
        s.max_av = 110.;
        s.max_actions = 12;
        let r = play(&s, &[(0, Skill, Some(UnitId(2)))]);
        let amounts = r
            .events
            .iter()
            .filter(|e| {
                e.actor == EventId::Unit(UnitId(1))
                    && e.kind == "damage"
                    && e.attack_type == Some(AttackType::Dot)
            })
            .map(|e| e.amount.unwrap())
            .collect::<Vec<_>>();
        assert_eq!(amounts.len(), 2, "{amounts:?}");
        close(amounts[0], amounts[1] * 0.75);
        close(
            amounts[1],
            14. * cap * 1.25 * 3. * if rank == 6 { 1.02 } else { 1. },
        );
        assert!(state(&r, UnitId(2))
            .modifiers
            .iter()
            .any(|m| m.source == EventId::Unit(UnitId(1)) && m.remaining_ticks == Some(2)));
    }
}

#[test]
fn fourth_star_is_legal_but_the_fifth_rolls_back_every_field() {
    let mut s = raw(Back, 1);
    let mut b = build(S2);
    b.stars = 5;
    super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
    });
    let mut b = build(S2);
    b.stars = 4;
    let r = simulate(&install(s, b), 42).unwrap();
    close(r.elapsed_av, 10000. / 280.);
}

#[test]
fn bleed_recalculates_the_hp_ceiling_after_a_boss_phase_and_freezes_source_attack() {
    for (next_hp, expected) in [(600., 60.), (100000., 140.)] {
        let mut s = raw(Back, 1);
        super::phase_first_enemy(&mut s, 1000., false);
        s.mechanics.enemy_phases.get_mut(&UnitId(3)).unwrap()[0].max_hp = next_hp;
        s.allies[1].stats.speed = 150.;
        let boost = timed_status(
            &mut s,
            "more_attack",
            StatusKind::Buff,
            3,
            &[battle_core::modifiers::Property::AttackAddedRatio],
            None,
            Target::AllAllies,
        )
        .unwrap();
        s.allies[1].actions = vec![action(
            "phase",
            vec![boost, damage(2000., Target::AllEnemies)],
        )];
        s.waves[0][0].stats.speed = 130.;
        s.max_actions = 3;
        let r = simulate(&install(s, build(S2)), 42).unwrap();
        assert_eq!(state(&r, UnitId(3)).phase, 2);
        close(state(&r, UnitId(3)).hp, next_hp - 3. * 1.25 * expected);
    }
}

#[test]
fn back_second_eidolon_adds_only_to_periodic_healing() {
    for rank in [0, 1, 2, 3, 6] {
        let mut b = build(S2);
        b.initial_energy = Some(90.);
        b.eidolons = rank;
        let mut s = raw(Back, 1);
        for i in [1, 2] {
            patient(&mut s, i, 5000., 10000.);
        }
        s.allies[1].stats.speed = 500.;
        s.max_actions = 2;
        let r = play(&install(s, b), &[(1, Basic, None)]);
        let bonus = if rank >= 1 { 1.1 } else { 1. };
        close(state(&r, PATIENT_B).hp, 5000. + 840. * bonus);
        close(
            state(&r, PATIENT_A).hp - state(&r, PATIENT_B).hp,
            bonus * if rank >= 2 { 840. } else { 560. },
        );
    }
}

#[test]
fn base_first_eidolon_self_rescue_triggers_only_once() {
    let mut b = build(BASE);
    b.eidolons = 1;
    let mut s = raw(Front, 1);
    patient(&mut s, 0, 6000., 10000.);
    s.waves[0][0].stats.speed = 500.;
    s.waves[0][0].actions = vec![action("hit", vec![damage(3000., Target::AllEnemies)])];
    s.max_actions = 2;
    let r = simulate(&install(s, b), 42).unwrap();
    close(state(&r, NATASHA).hp, 2850.);
}

#[test]
fn auto_heals_the_lowest_member_and_switches_to_basic_at_full_health() {
    let mut s = raw(Front, 1);
    let healthy = simulate(&install(s.clone(), build(BASE)), 42).unwrap();
    assert_eq!(healthy.ally_skill_points, 4);
    patient(&mut s, 1, 350., 1000.);
    patient(&mut s, 2, 100., 1000.);
    let r = simulate(&install(s, build(BASE)), 42).unwrap();
    close(state(&r, PATIENT_A).hp, 350.);
    close(state(&r, PATIENT_B).hp, 677.5);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn full_back_ultimate_cleanses_one_per_front_after_reaching_ninety() {
    let mut b = build(S2);
    b.initial_energy = Some(60.);
    let mut s = raw(Back, 1);
    curse(&mut s);
    s.waves[0][0].stats.speed = 200.;
    s.max_actions = 3;
    let r = simulate(&install(s, b), 42).unwrap();
    close(state(&r, NATASHA).energy, 5.);
    for id in [PATIENT_A, PATIENT_B] {
        assert_eq!(curses(&r, id), 1);
    }
}

#[test]
fn front_hot_snapshots_outgoing_bonus_while_back_hot_reads_it_each_tick() {
    for row in [Front, Back] {
        let mut s = raw(row, 1);
        patient(&mut s, 1, 4000., 10000.);
        let buff = timed_status(
            &mut s,
            "boost",
            StatusKind::Buff,
            4,
            &[battle_core::modifiers::Property::Bonus(
                battle_core::mechanics::attributes::Attribute::HealingBonus,
            )],
            None,
            Target::AllAllies,
        )
        .unwrap();
        s.allies[2].actions = vec![action("boost", vec![buff])];
        s.max_actions = 3;
        if row == Front {
            s.allies[2].stats.speed = 90.;
            s.allies[1].stats.speed = 80.;
            let r = play(
                &install(s, build(BASE)),
                &[
                    (0, Skill, Some(PATIENT_A)),
                    (2, Basic, None),
                    (1, Basic, None),
                ],
            );
            close(state(&r, PATIENT_A).hp, 4000. + 385. + 264.);
        } else {
            s.allies[2].stats.speed = 500.;
            s.allies[1].stats.speed = 400.;
            let mut b = build(S2);
            b.initial_energy = Some(90.);
            let r = play(&install(s, b), &[(2, Basic, None), (1, Basic, None)]);
            close(state(&r, PATIENT_A).hp, 4000. + 840. + 1120.);
        }
    }
}

#[test]
fn only_final_defeats_recharge_rescue_up_to_three() {
    for (kills, expected) in [(0, 1.), (1, 2.), (3, 3.)] {
        let mut s = raw(Back, 5);
        s.allies[1].stats.speed = 500.;
        s.allies[1].actions = vec![action("sweep", vec![damage(10., Target::AllEnemies)])];
        for e in s.waves[0].iter_mut().take(kills + 1) {
            e.initial_hp = 1.;
        }
        super::phase_first_enemy(&mut s, 1., false);
        let r = play(&install(s, build(S2)), &[(1, Basic, None)]);
        close(
            state(&r, NATASHA).dynamic_values[&"natasha.back.charge".into()],
            expected,
        );
    }
}

#[test]
fn first_recovered_charge_immediately_rescues_another_patient() {
    let mut s = raw(Back, 2);
    for i in [1, 2] {
        patient(&mut s, i, 3001., 10000.);
    }
    s.waves[0][0].stats.speed = 600.;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(1., Target::AllEnemies)])];
    s.waves[0][1].initial_hp = 1.;
    s.allies[2].stats.speed = 500.;
    s.allies[2].actions = vec![action("counter", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 2;
    let r = play(&install(s, build(S2)), &[(2, Basic, None)]);
    for id in [PATIENT_A, PATIENT_B] {
        close(state(&r, id).hp, 4120.);
    }
    close(
        state(&r, NATASHA).dynamic_values[&"natasha.back.charge".into()],
        0.,
    );
}

#[test]
fn automatic_reserves_the_last_point_for_a_demanding_ally() {
    for form in [BASE, S2] {
        for points in [1, 2] {
            let mut s = raw(Front, 1);
            s.ally_skill_points.initial = points;
            s.allies[1].initial_hp = 200.;
            s.mechanics
                .auto_profiles
                .entry(UnitId(2))
                .or_default()
                .tags
                .insert(AutoTag::AlwaysNeedsPoint);
            let s = install(s, build(form));
            assert_eq!(s.mechanics.ultimate_priority[&UnitId(0)], 40);
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.ally_skill_points, if points == 1 { 2 } else { 1 });
            assert_eq!(state(&r, UnitId(1)).hp > 200., points == 2);
        }
    }
}
