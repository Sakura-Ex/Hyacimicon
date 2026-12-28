//! 053 巡猎三月七。固定攻击力 10、零防御与抗性，独立校验师父增益和强化普攻。
use super::{add_elements, build_at, enemy_loss as loss, play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const M: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const F: UnitId = UnitId(2);
const BASE: u32 = 1224;
const S2: u32 = 122402;
fn build(id: u32) -> CharacterBuild {
    build_at(M, id, Some(0.))
}
fn raw(row: BattleRow, master_speed: f64) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(M, 100.), row), (unit(A, master_speed), Front)],
        2,
    );
    add_elements(
        &mut s,
        &[Element::Imaginary, Element::Fire, Element::Physical],
    );
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s.ally_skill_points.initial = 3;
    s.max_av = 2000.;
    s
}
fn setup(mut s: Scenario, b: CharacterBuild, count: u32) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    let other = build_at(A, if b.id == BASE { 1317 } else { 131702 }, Some(0.));
    let team = TeamBuild {
        march_7th_hunt_master: (b.id == S2 && s.mechanics.currency_wars[0].row == Back)
            .then_some(A),
        ..Default::default()
    };
    s.install_lineup(&[b, other], team).unwrap();
    s.max_actions = count;
    s
}
#[test]
fn untrained_basic_charges_once_without_a_master() {
    let r = play(
        &setup(raw(Front, 1.), build(BASE), 1),
        &[(0, Basic, Some(F))],
    );
    close(loss(&r, 0), 10.);
    close(loss(&r, 1), 0.);
    close(state(&r, M).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn teaching_costs_one_point_and_gives_speed_to_the_selected_ally() {
    let r = play(
        &setup(raw(Front, 80.), build(BASE), 1),
        &[(0, Skill, Some(A))],
    );
    close(state(&r, M).energy, 30.);
    close(state(&r, A).speed, 88.);
    close(state(&r, M).speed, 100.);
    assert_eq!(r.ally_skill_points, 2);
    close(loss(&r, 0), 0.);
}
#[test]
fn offensive_master_adds_damage_only_on_the_selected_target() {
    let r = play(
        &setup(raw(Front, 1.), build(BASE), 2),
        &[(0, Skill, Some(A)), (0, Basic, Some(UnitId(3)))],
    );
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 12.);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn ultimate_hits_one_enemy_and_refunds_five_energy() {
    let mut b = build(BASE);
    b.initial_energy = Some(110.);
    let r = play(&setup(raw(Front, 1.), b, 1), &[(0, Ultimate, Some(F))]);
    close(loss(&r, 0), 24.);
    close(loss(&r, 1), 0.);
    close(state(&r, M).energy, 5.);
}
#[test]
fn technique_and_fourth_eidolon_pay_separately() {
    for (rank, technique, expected) in [(0, true, 50.), (4, false, 25.), (4, true, 55.)] {
        let mut b = build(BASE);
        b.eidolons = rank;
        b.technique = technique;
        let r = play(&setup(raw(Front, 1.), b, 1), &[(0, Basic, Some(F))]);
        close(state(&r, M).energy, expected);
    }
}
#[test]
fn opening_advance_and_master_speed_use_separate_clocks() {
    let mut b = build(BASE);
    b.traces.b1 = true;
    b.eidolons = 1;
    let r = play(&setup(raw(Front, 90.), b, 1), &[(0, Skill, Some(A))]);
    close(r.elapsed_av, 75.);
    close(state(&r, M).speed, 110.);
    close(state(&r, A).speed, 99.);
}
#[test]
fn enhancement_at_seven_is_immediate_and_sp_neutral() {
    let mut s = raw(Front, 1.);
    s.max_av = 1200.;
    let s = setup(s, build(BASE), 8);
    let r = play(&s, &[(0, Basic, Some(F)); 8]);
    close(r.elapsed_av, 700.);
    assert_eq!(r.ally_skill_points, 5);
    let hits = (loss(&r, 0) - 70.) / (8. * 1.8);
    assert!((3.0..=6.0).contains(&hits.round()));
    close(hits, hits.round());
}
#[test]
fn master_hit_and_second_eidolon_follow_up_have_separate_owners() {
    let steps = [(0, Skill, Some(A)), (1, Basic, Some(F))];
    let mut b = build(BASE);
    let zero = play(&setup(raw(Front, 90.), b.clone(), 2), &steps);
    b.eidolons = 2;
    let two = play(&setup(raw(Front, 90.), b, 3), &steps);
    close(loss(&two, 0) - loss(&zero, 0), 8.);
    close(loss(&two, 1), 0.);
    close(two.elapsed_av, zero.elapsed_av);
}
#[test]
fn backline_uses_star_speed_and_gives_the_master_a_separate_bonus() {
    for (stars, ratio) in [(1, 1.6), (2, 2.), (3, 2.4), (4, 2.8)] {
        let mut b = build(S2);
        b.stars = stars;
        let s = setup(raw(Back, 80.), b, 1);
        let r = simulate(&s, 53).unwrap();
        close(
            state(&r, A).speed,
            80. * (1.1 + 0.05 * f64::from(stars - 1)),
        );
        close(r.elapsed_av, 100. / ratio);
        assert_eq!(r.ally_skill_points, 3);
        assert!(loss(&r, 0) + loss(&r, 1) > 0.);
    }
}
#[test]
fn all_forms_and_eidolons_replay_without_sharing_charge() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.traces = Traces {
                b1: true,
                b2: true,
                b3: true,
            };
            let s = setup(raw(row, 90.), b, 15);
            let r = simulate(&s, 53).unwrap();
            assert_eq!(r.actions, 15);
            assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 53).unwrap()));
        }
    }
}

fn charge(r: &BattleResult) -> f64 {
    state(r, M).dynamic_values[&"march_7th_hunt.charge".into()]
}
#[test]
fn master_gives_one_charge_per_action_and_follow_up_gives_one_more() {
    for (rank, expected, count) in [(0, 1., 2), (2, 2., 3)] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let s = setup(raw(Front, 90.), b, count);
        let r = play(&s, &[(0, Skill, Some(A)), (1, Basic, Some(F))]);
        close(charge(&r), expected);
    }
}
#[test]
fn a_master_attack_can_make_march_act_before_her_natural_turn() {
    let s = setup(raw(Front, 14.), build(BASE), 9);
    let mut steps = vec![(0, Basic, Some(F)); 6];
    steps.extend([
        (0, Skill, Some(A)),
        (1, Basic, Some(F)),
        (0, Basic, Some(F)),
    ]);
    let r = play(&s, &steps);
    close(r.elapsed_av, 700. + 200. / 15.4);
    close(charge(&r), 0.);
    assert_eq!(r.ally_skill_points, 5);
}
#[test]
fn ultimate_upgrades_exactly_one_enhanced_basic() {
    let mut s = raw(Front, 1.);
    s.max_av = 1800.;
    let mut b = build(BASE);
    b.initial_energy = Some(110.);
    let mut s = setup(s, b, 9);
    let mut steps = vec![(0, Ultimate, Some(UnitId(3)))];
    steps.extend([(0, Basic, Some(F)); 8]);
    let r = play(&s, &steps);
    close(loss(&r, 1), 24.);
    let hits = (loss(&r, 0) - 70.) / 14.4;
    close(hits, hits.round());
    assert!((5.0..=8.0).contains(&hits.round()));
    close(charge(&r), 0.);
    s.max_actions = 17;
    steps.extend([(0, Basic, Some(F)); 8]);
    let next = play(&s, &steps);
    let more = (loss(&next, 0) - loss(&r, 0) - 70.) / 14.4;
    close(more, more.round());
    assert!((3.0..=6.0).contains(&more.round()));
}
fn wars(prior: f64, reverse: bool) -> Scenario {
    let mut s = raw(Back, 50.);
    s.waves[0].truncate(1);
    s.mechanics.element_profiles.remove(&UnitId(3));
    s.waves[0][0].initial_hp = 1.;
    let mut builds = [build(S2), build_at(A, 131702, Some(0.))];
    if reverse {
        builds.reverse();
    }
    s.install_lineup(
        &builds,
        TeamBuild {
            march_7th_hunt_master: Some(A),
            march_7th_hunt_growth: prior,
            ..Default::default()
        },
    )
    .unwrap();
    s.max_actions = 5;
    s
}
#[test]
fn carry_growth_uses_master_strength_without_recycling_transferred_power() {
    let first = simulate(&wars(0., false), 53).unwrap();
    assert_eq!(first.outcome, Outcome::Victory);
    let prior = march_7th_hunt_growth(&first, M).unwrap();
    close(prior, 8.);
    close(march_7th_hunt_growth(&first, M).unwrap(), 8.);
    assert!(march_7th_hunt_growth(&first, A).is_err());
    let second = simulate(&wars(prior, true), 53).unwrap();
    close(march_7th_hunt_growth(&second, M).unwrap(), 16.);
    assert_eq!(
        format!("{first:?}"),
        format!("{:?}", simulate(&wars(0., true), 53).unwrap())
    );
    let partial = simulate(&setup(raw(Back, 50.), build(S2), 1), 53).unwrap();
    assert!(march_7th_hunt_growth(&partial, M).is_err());
}
#[test]
fn invalid_master_and_nonfinite_growth_roll_back_install() {
    for (id, prior) in [(M, 0.), (F, 0.), (UnitId(99), 0.), (A, -1.), (A, f64::NAN)] {
        let mut s = raw(Back, 50.);
        let before = format!("{s:?}");
        assert!(s
            .install_lineup(
                &[build(S2), build_at(A, 131702, Some(0.))],
                TeamBuild {
                    march_7th_hunt_master: Some(id),
                    march_7th_hunt_growth: prior,
                    ..Default::default()
                }
            )
            .is_err());
        assert_eq!(format!("{s:?}"), before);
    }
}

fn temporary_strength(s: &mut Scenario, owner: UnitId, subject: UnitId, front: bool) {
    use battle_core::modifiers::{CurrencyWarsProperty as CW, Property};
    let property = if front {
        CW::FrontStrengthBonus
    } else {
        CW::BackStrengthBonus
    };
    let buff = timed_status(
        s,
        "strength",
        StatusKind::Buff,
        3,
        &[Property::CurrencyWars(property)],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.triggers.push(Trigger {
        subject: Some(subject.into()),
        ..Trigger::new(owner, BattleEvent::ActionEnd, vec![buff])
    });
}
#[test]
fn master_uses_the_new_back_strength_on_the_very_next_hit() {
    let mut s = setup(raw(Back, 400.), build(S2), 2);
    let steps = [(1, Basic, Some(F)), (1, Basic, Some(F))];
    let control = play(&s, &steps);
    temporary_strength(&mut s, M, A, false);
    let boosted = play(&s, &steps);
    close(loss(&boosted, 0), loss(&control, 0) * (140. + 180.) / 280.);
}
#[test]
fn growth_uses_final_front_strength_without_the_transferred_amount() {
    let mut s = wars(0., false);
    s.waves[0][0].initial_hp = 100.;
    temporary_strength(&mut s, A, M, true);
    let r = simulate(&s, 53).unwrap();
    assert_eq!(r.outcome, Outcome::Victory);
    close(march_7th_hunt_growth(&r, M).unwrap(), 16.);
}
#[test]
fn a_damaging_master_ultimate_counts_once() {
    let mut s = raw(Front, 1.);
    s.mechanics.currency_wars.clear();
    let mut master = build_at(A, 1222, Some(110.));
    master.technique = false;
    s.install_lineup(&[build(BASE), master], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(A)), (1, Ultimate, None)]);
    close(charge(&r), 1.);
}
#[test]
fn defensive_master_doubles_toughness_and_unlocks_fire_weakness_with_trace() {
    for (trace, left) in [(false, 100.), (true, 80.)] {
        let mut s = raw(Front, 1.);
        s.mechanics.currency_wars.clear();
        for foe in &mut s.waves[0] {
            foe.stats.toughness_broken = false;
            s.mechanics.toughness.insert(foe.id, 100.);
            s.mechanics.max_toughness.insert(foe.id, 100.);
            s.mechanics
                .natural_weaknesses
                .insert(foe.id, vec![Element::Fire]);
        }
        let mut b = build(BASE);
        b.traces.b2 = trace;
        b.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        s.install_lineup(&[b, build_at(A, 1222, Some(0.))], TeamBuild::default())
            .unwrap();
        s.max_actions = 2;
        let r = play(&s, &[(0, Skill, Some(A)), (0, Basic, Some(F))]);
        close(state(&r, F).toughness, left);
        close(state(&r, UnitId(3)).toughness, 100.);
        close(loss(&r, 0), 9.);
    }
}

#[test]
fn explicit_and_automatic_master_selection_use_final_equipped_participants() {
    for (explicit, selected) in [(Some(A), A), (None, F)] {
        let mut s = quantum_scene(
            vec![
                (unit(M, 100.), Back),
                (unit(A, 50.), Front),
                (unit(F, 50.), Front),
            ],
            1,
        );
        add_elements(&mut s, &[Element::Imaginary, Element::Fire]);
        for u in &s.allies {
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
        }
        let builds = [
            build(S2),
            build_at(A, 131702, Some(0.)),
            build_at(F, 122202, Some(0.)),
        ];
        let team = TeamBuild {
            march_7th_hunt_master: explicit,
            ..Default::default()
        };
        s.install_lineup_with_equipment(&builds, team, |scene, i| {
            if i == F.index() {
                scene.mechanics.currency_wars[i].front.bonus += 2.;
            }
            Ok(())
        })
        .unwrap();
        s.max_actions = 1;
        let r = simulate(&s, 53).unwrap();
        for id in [A, F] {
            close(state(&r, id).speed, if id == selected { 55. } else { 50. });
        }
    }
}
#[test]
fn an_inactive_slot_cannot_become_master_or_redirect_a_valid_choice() {
    let mut s = quantum_scene(
        vec![
            (unit(M, 100.), Back),
            (unit(A, 80.), Back),
            (unit(F, 50.), Front),
        ],
        1,
    );
    add_elements(&mut s, &[Element::Imaginary]);
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    let builds = [
        build(S2),
        build_at(A, 140202, Some(0.)),
        build_at(F, 131702, Some(0.)),
    ];
    let team = |id| TeamBuild {
        march_7th_hunt_master: Some(id),
        ..Default::default()
    };
    assert!(s.install_lineup(&builds, team(A)).is_err());
    s.install_lineup(&builds, team(F)).unwrap();
    s.max_actions = 1;
    let r = simulate(&s, 53).unwrap();
    close(state(&r, F).speed, 55.);
}

#[test]
fn automatic_teaches_once_then_attacks_and_can_start_at_zero_points() {
    for id in [BASE, S2] {
        for (points, actions, remaining) in [(3, 1, 2), (3, 2, 3), (0, 1, 1)] {
            let mut s = setup(raw(Front, 1.), build(id), actions);
            s.ally_skill_points.initial = points;
            let r = simulate(&s, 53).unwrap();
            assert_eq!(r.ally_skill_points, remaining, "{id} {points} {actions}");
            close(state(&r, A).speed, if points == 0 { 1. } else { 1.1 });
        }
    }
}

#[test]
fn automatic_ultimate_prefers_seventy_percent_health_to_full() {
    let mut b = build(BASE);
    b.initial_energy = Some(110.);
    let mut s = setup(raw(Front, 1.), b, 1);
    let before = s.waves[0][1].stats.max_hp * 0.7;
    s.waves[0][1].initial_hp = before;
    let r = simulate(&s, 53).unwrap();
    close(loss(&r, 0), 0.);
    close(before - state(&r, UnitId(3)).hp, 24.);
}

#[test]
fn fixed_master_without_a_profile_preserves_imaginary_toughness_damage() {
    let mut s = raw(Front, 1.);
    s.mechanics.currency_wars.clear();
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(F, 100.);
    s.mechanics.max_toughness.insert(F, 100.);
    s.mechanics
        .natural_weaknesses
        .insert(F, vec![Element::Imaginary]);
    let mut b = build(BASE);
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(A)), (0, Basic, Some(F))]);
    close(state(&r, F).toughness, 90.);
}
