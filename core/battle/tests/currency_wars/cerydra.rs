//! 058 刻律德菈。按施放、命中和结算分别核对军功、爵位与奇袭。
use super::{add_elements, build_at, elation_scene, enemy_loss as loss, play};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const C: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const B: UnitId = UnitId(2);
const E: UnitId = UnitId(3);
const F: UnitId = UnitId(4);
const BASE: u32 = 1412;
const S2: u32 = 141202;
fn build(id: u32) -> CharacterBuild {
    build_at(C, id, Some(0.))
}
fn strike(kind: ActionKind) -> Action {
    let mut a = action(
        "strike",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.,
            flat: 0.,
            hits: 1,
            can_crit: true,
            target: Target::AbilityTarget,
        }],
    );
    a.kind = kind;
    a.sp_cost = u8::from(kind == Skill);
    a.sp_gain = u8::from(kind == Basic);
    a.energy_gain = 20.;
    a
}
fn raw(id: u32, row: BattleRow) -> Scenario {
    let mut s = elation_scene(
        vec![
            (unit(C, 100.), row),
            (unit(A, 80.), Front),
            (unit(B, 1.), Front),
        ],
        2,
        id == BASE,
    );
    add_elements(&mut s, &[Element::Wind]);
    s.ally_skill_points.initial = 4;
    s.allies[1].actions = vec![strike(Basic), strike(Skill)];
    s.allies[2].actions = vec![strike(Basic)];
    s.max_actions = 2;
    s
}
fn setup(mut s: Scenario, b: CharacterBuild, t: TeamBuild) -> Scenario {
    s.install_lineup_with_fixed_allies(&[b], t).unwrap();
    s
}
fn base(s: Scenario, b: CharacterBuild) -> Scenario {
    setup(s, b, TeamBuild::default())
}
#[test]
fn basic_hits_one_enemy_and_recovers_resources() {
    let mut s = raw(BASE, Front);
    s.max_actions = 1;
    let r = play(&base(s, build(BASE)), &[(0, Basic, Some(F))]);
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 10.);
    close(state(&r, C).energy, 20.);
    assert_eq!(r.ally_skill_points, 5);
}
#[test]
fn third_eidolon_adds_one_basic_level_independent_of_skill_level() {
    for (rank, expected) in [(2, 5.), (3, 6.)] {
        let mut b = build(BASE);
        b.eidolons = rank;
        b.levels.basic = 1;
        b.levels.skill = 5;
        let mut s = raw(BASE, Front);
        s.max_actions = 1;
        let r = play(&base(s, b), &[(0, Basic, Some(E))]);
        close(loss(&r, 0), expected);
    }
}

#[test]
fn level_seven_ultimate_uses_the_growth_breakpoint_and_only_hits_the_other_enemy_once() {
    let mut b = build(BASE);
    b.levels.ultimate = 7;
    b.levels.talent = 1;
    b.initial_energy = Some(130.);
    let mut s = raw(BASE, Front);
    s.max_actions = 1;
    let r = play(&base(s, b), &[(0, Ultimate, None)]);
    let direct = loss(&r, 0).min(loss(&r, 1));
    close(direct, 11.8 * 2.04);
    close(loss(&r, 0) + loss(&r, 1) - 2. * direct, 11.8 * 0.30);
}

#[test]
fn merit_supplies_flat_attack_and_a_separate_wind_hit_on_the_chosen_enemy() {
    let s = base(raw(BASE, Front), build(BASE));
    let r = play(&s, &[(0, Skill, Some(A)), (1, Basic, Some(F))]);
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 10. + 2.4 + 6.);
    close(state(&r, C).energy, 30.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn a_non_holder_gets_no_flat_attack_or_following_damage() {
    let s = base(raw(BASE, Front), build(BASE));
    let r = play(&s, &[(0, Skill, Some(B)), (1, Basic, Some(E))]);
    close(loss(&r, 0), 10.);
}
#[test]
fn multi_hit_does_not_multiply_the_after_attack_trigger() {
    let mut s = raw(BASE, Front);
    s.allies[1].actions[0].effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 2.,
        hits: 4,
        can_crit: false,
        target: Target::AbilityTarget,
    }];
    let r = play(
        &base(s, build(BASE)),
        &[(0, Skill, Some(A)), (1, Basic, Some(F))],
    );
    close(loss(&r, 1), 8. + 6.);
}
#[test]
fn first_eidolon_restores_energy_to_the_selected_ally_only() {
    let mut b = build(BASE);
    b.eidolons = 1;
    let mut s = raw(BASE, Front);
    s.max_actions = 1;
    let r = play(&base(s, b), &[(0, Skill, Some(B))]);
    close(state(&r, A).energy, 0.);
    close(state(&r, B).energy, 2.);
}
#[test]
fn technique_respects_the_selected_holder_and_spends_no_point() {
    let mut b = build(BASE);
    b.technique = true;
    let mut s = raw(BASE, Front);
    s.max_actions = 2;
    set_speed(&mut s, 0, 1.);
    s.ally_skill_points.initial = 0;
    let s = setup(
        s,
        b,
        TeamBuild {
            cerydra_target: Some(A),
            ..Default::default()
        },
    );
    let r = play(&s, &[(1, Basic, Some(E))]);
    close(state(&r, C).energy, 30.);
    close(loss(&r, 0), 18.4);
    assert_eq!(r.ally_skill_points, 1);
}
#[test]
fn ordinary_ultimate_deals_wind_damage_to_every_enemy() {
    let mut b = build(BASE);
    b.initial_energy = Some(130.);
    let mut s = raw(BASE, Front);
    s.max_actions = 1;
    let r = play(&base(s, b), &[(0, Ultimate, None)]);
    close(state(&r, C).energy, 5.);
    close(loss(&r, 0) + loss(&r, 1), 12.4 * (2. * 2.4 + 0.6));
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn backline_form_on_the_front_uses_the_normal_kit() {
    let s = setup(raw(S2, Front), build(S2), TeamBuild::default());
    let r = play(&s, &[(0, Skill, Some(A)), (1, Basic, Some(E))]);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, C).energy, 30.);
}

fn set_speed(s: &mut Scenario, i: usize, speed: f64) {
    s.allies[i].stats.speed = speed;
    s.mechanics.base_speed.insert(UnitId(i), speed);
}
fn prepare(n: u32) -> Scenario {
    let mut s = raw(BASE, Front);
    s.ally_skill_points.maximum = 10;
    s.ally_skill_points.initial = 10;
    set_speed(&mut s, 1, 100. / (f64::from(n) + 0.5));
    s.max_actions = 25;
    s.max_av = 100. * (f64::from(n) + 0.8);
    s
}
fn promoted(n: u32, kind: ActionKind) -> BattleResult {
    let s = base(prepare(n), build(BASE));
    let mut cmds = vec![(0, Skill, Some(A)); n as usize];
    cmds.push((1, kind, Some(F)));
    play(&s, &cmds)
}
#[test]
fn fifth_charge_does_not_copy_the_cast_that_promotes_the_holder() {
    let r = promoted(5, Skill);
    close(loss(&r, 1), 12.4 * 1.1 + 6.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn promoted_enemy_skill_copies_once_and_spends_only_one_point() {
    let r = promoted(6, Skill);
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 12.4 * (1.1 + 1.) + 2. * 6.);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn base_merit_does_not_copy_basic_attacks() {
    let r = promoted(6, Basic);
    close(loss(&r, 1), 18.4);
    assert_eq!(r.ally_skill_points, 5);
}
#[test]
fn changing_the_holder_removes_the_old_bonus_and_prevents_a_copy() {
    let mut s = prepare(7);
    set_speed(&mut s, 1, 1.);
    set_speed(&mut s, 2, 100. / 7.5);
    s.allies[2].actions = vec![strike(Skill)];
    let mut cmds = vec![(0, Skill, Some(A)); 6];
    cmds.extend([(0, Skill, Some(B)), (2, Skill, Some(E))]);
    let r = play(&base(s, build(BASE)), &cmds);
    close(loss(&r, 0), 18.4);
}
#[test]
fn third_trace_accelerates_only_the_pair_and_restores_energy_on_ally_cast() {
    let mut b = build(BASE);
    b.traces.b3 = true;
    let r = play(
        &base(raw(BASE, Front), b),
        &[(0, Skill, Some(A)), (1, Basic, Some(E))],
    );
    close(state(&r, C).speed, 120.);
    close(state(&r, A).speed, 100.);
    close(state(&r, B).speed, 1.);
    close(state(&r, C).energy, 35.);
}
#[test]
fn only_the_current_merit_holder_restores_the_casters_energy() {
    for id in [BASE, S2] {
        for (enabled, holder, kind, expected) in [
            (false, A, Skill, 30.),
            (true, B, Basic, 30.),
            (true, A, Skill, 35.),
            (true, A, Basic, 35.),
        ] {
            let mut b = build(id);
            b.traces.b3 = enabled;
            let r = play(
                &base(raw(id, Front), b),
                &[(0, Skill, Some(holder)), (1, kind, Some(E))],
            );
            close(state(&r, C).energy, expected);
            close(state(&r, A).energy, 20.);
        }
    }
}

#[test]
fn a_copied_skill_and_its_original_each_restore_energy_but_charge_only_once() {
    let mut b = build(BASE);
    b.traces.b3 = true;
    b.initial_energy = Some(10.);
    let mut s = prepare(4);
    set_speed(&mut s, 1, 10.);
    s.max_actions = 7;
    let mut steps = vec![(0, Skill, Some(A)); 4];
    steps.extend([(0, Ultimate, None), (1, Skill, Some(E))]);
    let r = play(&base(s, b), &steps);
    close(state(&r, C).energy, 15.);
    close(charge(&r), 1.);
}

fn prefer_a() -> TeamBuild {
    let mut team = TeamBuild::default();
    team.scores.insert(
        A,
        AllyScore {
            carry_weight: 1.,
            ..Default::default()
        },
    );
    team
}

#[test]
fn backline_merit_uses_the_rightmost_front_ally_only_on_tied_scores() {
    for (team, expected, other) in [(TeamBuild::default(), B, A), (prefer_a(), A, B)] {
        let mut s = raw(S2, Back);
        s.max_actions = 1;
        let r = simulate(&setup(s, build(S2), team), 42).unwrap();
        assert!(marked(&r, expected, "cerydra.merit"));
        assert!(!marked(&r, other, "cerydra.merit"));
    }
}
#[test]
fn backline_merit_never_installs_the_frontline_energy_listener() {
    let mut b = build(S2);
    b.traces.b3 = true;
    let mut s = raw(S2, Back);
    s.max_actions = 2;
    set_speed(&mut s, 1, 100.);
    let r = play(&setup(s, b, prefer_a()), &[(1, Basic, Some(E))]);
    assert!(marked(&r, A, "cerydra.merit"));
    close(state(&r, C).energy, 0.);
}
#[test]
fn critical_conversion_has_a_threshold_and_a_cap() {
    for (attack, extra) in [(2000., 0.), (2100., 0.18), (4000., 3.6), (4100., 3.6)] {
        let mut s = raw(BASE, Front);
        s.allies[0].stats.attack = attack;
        s.mechanics.base_attack.insert(C, attack);
        s.max_actions = 1;
        let mut b = build(BASE);
        b.traces.b1 = true;
        b.traces.b2 = true;
        let r = play(&base(s, b), &[(0, Basic, Some(E))]);
        close(loss(&r, 0), attack * (2. + extra));
    }
}
#[test]
fn rank_four_increases_the_ultimate_multiplier_without_doubling_talent_damage() {
    let fire = |rank| {
        let mut b = build(BASE);
        b.eidolons = rank;
        b.initial_energy = Some(130.);
        let mut s = raw(BASE, Front);
        s.max_actions = 1;
        let r = play(&base(s, b), &[(0, Ultimate, None)]);
        loss(&r, 0).min(loss(&r, 1))
    };
    close(fire(4), 2. * fire(3));
}
#[test]
fn backline_stars_set_speed_combo_and_leave_skill_points_available() {
    for (stars, speed, combo) in [
        (1, 160., 0.15),
        (2, 200., 0.2),
        (3, 240., 0.3),
        (4, 280., 0.4),
    ] {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(S2, Back);
        s.max_actions = 1;
        let s = setup(s, b, TeamBuild::default());
        let r = simulate(&s, 42).unwrap();
        close(state(&r, C).speed, speed);
        close(
            state(&r, C).dynamic_values[&CURRENCY_WARS_BASE_COMBO_RATE.into()],
            combo,
        );
        assert!(r.ally_skill_points >= 4);
    }
}
#[test]
fn invalid_stars_leave_the_lineup_reusable() {
    for stars in [0, 5] {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(S2, Back);
        super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        });
        s.install_lineup_with_fixed_allies(&[build(S2)], TeamBuild::default())
            .unwrap();
    }
}

fn charge(r: &BattleResult) -> f64 {
    state(r, C).dynamic_values[&"cerydra.charge".into()]
}
fn marked(r: &BattleResult, id: UnitId, name: &str) -> bool {
    state(r, id).modifiers.iter().any(|m| m.id == name)
}
#[test]
fn promotion_consumes_six_keeps_overflow_and_only_the_original_recharges() {
    for n in [6, 7, 8, 9] {
        let r = promoted(n, Skill);
        close(charge(&r), f64::from(n.min(8) - 5));
        assert!(marked(&r, A, "cerydra.merit"));
        assert!(!marked(&r, A, "cerydra.peerage"));
    }
}
#[test]
fn a_primed_non_enemy_skill_does_not_copy_or_spend_peerage() {
    let mut s = prepare(6);
    let mut support = strike(Skill);
    support.effects = vec![Effect::Energy {
        amount: 5.,
        target: Target::AbilityTarget,
    }];
    s.allies[1].actions = vec![support];
    s.mechanics
        .ally_target_actions
        .entry(A)
        .or_default()
        .insert("strike".into());
    let mut cmds = vec![(0, Skill, Some(A)); 6];
    cmds.push((1, Skill, Some(B)));
    let r = play(&base(s, build(BASE)), &cmds);
    close(charge(&r), 7.);
    close(state(&r, B).energy, 5.);
    assert!(marked(&r, A, "cerydra.peerage"));
}
#[test]
fn twenty_following_hits_are_counted_per_attack_and_ultimate_refills_the_budget() {
    let mut s = raw(BASE, Front);
    set_speed(&mut s, 0, 1.);
    set_speed(&mut s, 1, 500.);
    let mut b = build(BASE);
    b.technique = true;
    b.initial_energy = Some(100.);
    let s = setup(
        s,
        b,
        TeamBuild {
            cerydra_target: Some(A),
            ..Default::default()
        },
    );
    let mut cmds = vec![(1, Basic, Some(E)); 21];
    let mut s = s;
    s.max_actions = 22;
    s.max_av = 500.;
    let r = play(&s, &cmds);
    close(loss(&r, 0), 21. * 12.4 + 20. * 6.);
    close(state(&r, C).dynamic_values[&"cerydra.remaining".into()], 0.);
    cmds.extend([(0, Ultimate, None), (1, Basic, Some(E))]);
    s.max_actions = 24;
    let after = play(&s, &cmds);
    close(
        state(&after, C).dynamic_values[&"cerydra.remaining".into()],
        19.,
    );
}
#[test]
fn technique_rejects_an_enemy_as_its_holder_before_installation() {
    let mut b = build(BASE);
    b.technique = true;
    let mut s = raw(BASE, Front);
    super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(
            &[b],
            TeamBuild {
                cerydra_target: Some(E),
                ..Default::default()
            },
        )
    });
}
#[test]
fn backing_the_same_unit_charges_one_then_three_per_skill() {
    for (actions, expected) in [(1, 1.), (2, 4.), (3, 7.), (4, 8.)] {
        let mut s = raw(S2, Back);
        set_speed(&mut s, 1, 1.);
        s.max_actions = actions;
        let s = setup(s, build(S2), TeamBuild::default());
        let r = simulate(&s, 42).unwrap();
        close(charge(&r), expected);
    }
}
#[test]
fn attack_transfer_reads_the_provider_not_the_holder() {
    let mut s = raw(BASE, Front);
    s.allies[0].stats.attack = 100.;
    s.mechanics.base_attack.insert(C, 100.);
    let r = play(
        &base(s, build(BASE)),
        &[(0, Skill, Some(A)), (1, Basic, Some(E))],
    );
    close(loss(&r, 0), 10. + 24. + 60.);
}

fn real_ally(n: u32, id: u32) -> Scenario {
    let mut s = prepare(n);
    s.allies[1].actions = vec![idle()];
    s.waves[0].truncate(1);
    s.mechanics.element_profiles.remove(&F);
    s.mechanics
        .natural_weaknesses
        .insert(E, Element::ALL.to_vec());
    let friend = build_at(A, id, Some(0.));
    s.install_lineup_with_fixed_allies(&[friend, build(BASE)], TeamBuild::default())
        .unwrap();
    s
}
#[test]
fn disclosed_anaxa_skill_and_its_copy_each_trigger_one_extra_skill() {
    let s = real_ally(6, 1405);
    let mut cmds = vec![(0, Skill, Some(A)); 6];
    cmds.push((1, Skill, Some(E)));
    let r = play(&s, &cmds);
    close(state(&r, A).energy, 120.);
    close(
        state(&r, C).dynamic_values[&"cerydra.remaining".into()],
        16.,
    );
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn anaxa_basic_can_promote_and_copy_the_following_extra_skill() {
    let s = real_ally(5, 1405);
    let mut cmds = vec![(0, Skill, Some(A)); 5];
    cmds.push((1, Basic, Some(E)));
    let r = play(&s, &cmds);
    close(state(&r, A).energy, 110.);
    close(
        state(&r, C).dynamic_values[&"cerydra.remaining".into()],
        16.,
    );
    assert_eq!(r.ally_skill_points, 6);
}
#[test]
fn copied_standoff_is_non_damaging_but_blocks_a_second_skill() {
    let s = real_ally(6, 1315);
    let mut cmds = vec![(0, Skill, Some(A)); 6];
    cmds.extend([(1, Skill, Some(E)), (1, Basic, Some(E))]);
    let r = play(&s, &cmds);
    assert_eq!(r.ally_skill_points, 4);
    close(charge(&r), 1.);
    close(state(&r, A).energy, 30.);
    assert!(marked(&r, A, "boothill/duel"));
}
#[test]
fn copied_attack_keeps_the_primary_until_it_dies_and_retargets_the_original() {
    let mut s = prepare(6);
    s.waves[0][1].initial_hp = 10.;
    let mut cmds = vec![(0, Skill, Some(A)); 6];
    cmds.push((1, Skill, Some(F)));
    let r = play(&base(s, build(BASE)), &cmds);
    close(state(&r, F).hp, 0.);
    close(loss(&r, 0), 18.4);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn backend_only_copies_native_combo_basics() {
    for (id, energy) in [(140502, 40.), (1405, 20.), (131502, 20.)] {
        let mut s = raw(S2, Back);
        set_speed(&mut s, 1, 45.);
        s.max_av = 235.;
        s.max_actions = 12;
        s.allies[1].actions = vec![idle()];
        s.waves[0].truncate(1);
        s.mechanics.element_profiles.remove(&F);
        s.mechanics
            .natural_weaknesses
            .insert(E, vec![Element::Wind]);
        s.install_lineup_with_fixed_allies(&[build(S2), build_at(A, id, Some(0.))], prefer_a())
            .unwrap();
        let r = play(&s, &[(1, Basic, Some(E))]);
        close(state(&r, A).energy, energy);
    }
}

#[test]
fn transformed_holder_only_copies_meteor_and_spends_scourge_once() {
    use battle_core::{decision::DecisionPoint, engine::BattleSession};
    for (choice, expected) in [("phainon.guard", 7.), ("phainon.rain", 1.)] {
        let mut s = real_ally(6, 1408);
        s.mechanics.resources.get_mut(&A).unwrap().initial = 15.;
        s.max_actions = 30;
        s.max_av = 2000.;
        let form = &s.mechanics.transformations[&A];
        let mut session = BattleSession::new(&s, 42).unwrap();
        let mut grants = 0;
        loop {
            let d = super::next_decision(&mut session);
            if d.point == DecisionPoint::Insert {
                if grants == 6 {
                    let op = d.legal.iter().find(|op| op.actor == 1).unwrap().clone();
                    session.submit(d.id, Some(op)).unwrap();
                    break;
                }
                session.submit(d.id, None).unwrap();
            } else {
                let op = d
                    .legal
                    .iter()
                    .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Skill)
                    .unwrap()
                    .clone();
                session.submit_targeted(d.id, op, A).unwrap();
                grants += 1;
            }
        }
        let d = super::next_decision(&mut session);
        let op = d
            .legal
            .iter()
            .find(|op| form.entity_actions[op.action].id == choice)
            .unwrap()
            .clone();
        session.submit(d.id, Some(op)).unwrap();
        let next = super::next_decision(&mut session);
        close(
            super::observed(&next, C).dynamic_values[&"cerydra.charge".into()],
            expected,
        );
        if choice == "phainon.rain" {
            close(
                super::observed(&next, form.entity_id).dynamic_values[&"phainon.scourge".into()],
                0.,
            );
            close(
                super::observed(&next, C).dynamic_values[&"cerydra.remaining".into()],
                18.,
            );
        }
    }
}
#[test]
fn height_adds_only_to_the_holders_crit_damage() {
    let fire = |height| {
        let mut s = raw(S2, Back);
        let mut b = build(S2);
        b.extra_height = height;
        set_speed(&mut s, 1, 90.);
        s.allies[1].stats.crit_rate = 1.;
        let r = play(&setup(s, b, prefer_a()), &[(1, Basic, Some(F))]);
        loss(&r, 1)
    };
    close(fire(2) - fire(0), 12. * 0.30);
}
#[test]
fn a_copy_uses_the_last_available_action_without_starting_the_original() {
    let mut s = prepare(6);
    s.max_actions = 7;
    let mut cmds = vec![(0, Skill, Some(A)); 6];
    cmds.push((1, Skill, Some(F)));
    let r = play(&base(s, build(BASE)), &cmds);
    assert_eq!(r.actions, 7);
    close(loss(&r, 1), 12.4 * 1.1 + 6.);
}
#[test]
fn inactive_ally_cannot_receive_the_opening_skill() {
    let mut s = raw(S2, Front);
    s.mechanics.currency_wars[1].row = Back;
    s.allies[1].actions = vec![idle()];
    let mut b = build(S2);
    b.technique = true;
    super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(
            &[b, build_at(A, 131502, Some(0.))],
            TeamBuild {
                cerydra_target: Some(A),
                ..Default::default()
            },
        )
    });
}

#[test]
fn losing_either_member_ends_merit_and_clears_charge() {
    for dead in [C, A] {
        let mut s = raw(BASE, Front);
        s.allies[dead.index()].initial_hp = 1.;
        s.waves[0][0].stats.speed = 90.;
        s.waves[0][0].actions = vec![action("wipe", vec![damage(5., Target::AllEnemies)])];
        let r = play(&base(s, build(BASE)), &[(0, Skill, Some(A))]);
        assert!(!state(&r, dead).alive);
        assert!(!marked(&r, A, "cerydra.merit"));
        close(charge(&r), 0.);
    }
}
#[test]
fn high_eidolons_scale_holder_and_source_separately() {
    for (rank, atk, pen, ratio) in [
        (2, 12.4, 1., 0.6),
        (5, 12.52, 1., 0.66),
        (6, 12.52, 1.2, 3.66),
    ] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let r = play(
            &base(raw(BASE, Front), b),
            &[(0, Skill, Some(A)), (1, Basic, Some(E))],
        );
        close(loss(&r, 0), (atk * 1.4 + 10. * ratio * 2.6) * pen);
    }
}
#[test]
fn promotion_removes_control_before_the_next_cast() {
    use battle_core::{
        expression::Expression,
        modifiers::{ModifierDefinition, StackMode},
    };
    let mut s = prepare(6);
    s.mechanics.modifier_definitions.insert(
        "bind".into(),
        ModifierDefinition {
            max_stacks: 1,
            stack_mode: StackMode::ReplaceBySource,
            properties: vec![],
            lifetime: None,
        },
    );
    s.mechanics.status_rules.insert(
        "bind".into(),
        StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: None,
        },
    );
    s.mechanics.register_trigger(Trigger::new(
        A,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "bind".into(),
            target: Target::SelfUnit,
            stacks: Expression::Constant { value: 1. },
        }],
    ));
    for (n, present) in [(5, true), (6, false)] {
        let mut template = s.clone();
        template.max_actions = n;
        let r = play(
            &base(template, build(BASE)),
            &vec![(0, Skill, Some(A)); n as usize],
        );
        assert_eq!(marked(&r, A, "bind"), present);
    }
}

#[test]
fn backline_slot_priority_checks_the_active_threshold() {
    for (threshold, expected) in [(0, B), (1, B), (2, A)] {
        let mut team = TeamBuild::default();
        team.scores.insert(
            B,
            AllyScore {
                carry_weight: 50.,
                ..Default::default()
            },
        );
        team.trait_status = vec![LineupTrait {
            id: Some(200402),
            members: 2,
            active_threshold: threshold,
        }];
        let mut s = raw(S2, Back);
        s.max_actions = 1;
        let r = simulate(&setup(s, build(S2), team), 42).unwrap();
        assert!(
            marked(&r, expected, "cerydra.merit"),
            "threshold {threshold}"
        );
        assert_eq!(r.ally_skill_points, 4);
    }
}
#[test]
fn backline_retains_its_own_merit_when_the_power_gap_is_smaller_than_the_refresh_score() {
    let mut team = TeamBuild::default();
    for (id, weight) in [(A, 49995.), (B, 50005.)] {
        team.scores.insert(
            id,
            AllyScore {
                carry_weight: weight,
                ..Default::default()
            },
        );
    }
    let mut s = raw(S2, Back);
    s.max_actions = 1;
    let mut s = setup(s, build(S2), team);
    s.mechanics.register_trigger(Trigger::new(
        C,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "cerydra.merit".into(),
            target: Target::AllyLowestHp,
            stacks: battle_core::expression::Expression::Constant { value: 1. },
        }],
    ));
    s.allies[1].initial_hp = 900.;
    let r = simulate(&s, 42).unwrap();
    assert!(marked(&r, A, "cerydra.merit"));
    assert!(!marked(&r, B, "cerydra.merit"));
}
