//! 星期日。用固定暴击和固定伤害区分单体、全队及召唤物增益。
use super::{build_at, elation_scene, enemy_loss, play};
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const SUNDAY: UnitId = UnitId(0);
const ALLY_A: UnitId = UnitId(1);
const ALLY_B: UnitId = UnitId(2);
const GARMENTMAKER: UnitId = UnitId(4);

const BASE: u32 = 1313;
const S2: u32 = 131302;

#[test]
fn sunday_light_cone_keeps_the_supplied_panel_and_validates_rank() {
    let mut b = super::definition(build(S2, 0.), &raw(S2, Back).allies[0]);
    assert_eq!(b.light_cone, None);
    for superimposition in 0..=6 {
        b.light_cone = Some(LightConeBuild {
            id: LightConeId::A_GROUNDED_ASCENT,
            superimposition,
        });
        let mut s = raw(S2, Back);
        for panel in &mut s.mechanics.currency_wars {
            panel.independent_multiplier = 0.06;
        }
        let result = s.install_units_with_fixed_allies(
            &[(0, b.clone())],
            TeamBuild::default(),
            super::panel_cones(),
        );
        if matches!(superimposition, 0 | 6) {
            assert!(result.unwrap_err().contains("superimposition"));
        } else {
            result.unwrap();
            for panel in &s.mechanics.currency_wars {
                close(panel.independent_multiplier, 0.06);
            }
        }
    }
}
fn raw(id: u32, row: BattleRow) -> Scenario {
    raw_with_allies(id, row, true)
}

fn raw_with_allies(id: u32, row: BattleRow, include_second: bool) -> Scenario {
    let mut party = vec![(unit(SUNDAY, 100.), row), (unit(ALLY_A, 50.), Front)];
    if include_second {
        party.push((unit(ALLY_B, 60.), Front));
    }
    let mut s = elation_scene(party, 1, id == BASE);
    for u in &mut s.allies[1..] {
        u.actions = vec![action(
            "hit",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 100.,
                hits: 1,
                can_crit: true,
                target: Target::AllEnemies,
            }],
        )];
        u.stats.crit_rate = 1.;
    }
    s
}
fn build(id: u32, energy: f64) -> CharacterBuild {
    build_at(SUNDAY, id, Some(energy))
}
fn installed(mut s: Scenario, b: CharacterBuild) -> Scenario {
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
#[test]
fn skilled_ally_moves_immediately_and_the_technique_adds_to_the_first_buff() {
    for technique in [false, true] {
        let mut b = build(BASE, 0.);
        b.technique = technique;
        let mut s = installed(raw(BASE, Front), b);
        s.max_actions = 2;
        let r = play(&s, &[(0, Skill, Some(ALLY_A)), (1, Basic, None)]);
        close(r.elapsed_av, 100.);
        close(enemy_loss(&r, 0), if technique { 360. } else { 260. });
        close(state(&r, SUNDAY).energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
    }
}
#[test]
fn base_ultimate_restores_a_fraction_or_trace_floor_and_only_buffs_the_recipient() {
    for (cap, trace, gain) in [(100., false, 20.), (100., true, 40.), (300., true, 60.)] {
        let mut s = raw(BASE, Front);
        s.allies[1].max_energy = cap;
        s.allies[0].stats.speed = 1.;
        let mut b = build(BASE, 130.);
        b.traces.b1 = trace;
        let mut s = installed(s, b);
        s.max_actions = 3;
        let r = play(
            &s,
            &[
                (0, Ultimate, Some(ALLY_A)),
                (2, Basic, None),
                (1, Basic, None),
            ],
        );
        close(state(&r, ALLY_A).energy, gain);
        close(state(&r, SUNDAY).energy, 5.);
        close(enemy_loss(&r, 0), 200. + 242.);
    }
}
#[test]
fn blessed_skill_refunds_after_payment_and_e2_restores_two_once() {
    for rank in [0, 2] {
        let mut s = raw(BASE, Front);
        s.ally_skill_points.initial = 1;
        let mut b = build(BASE, 130.);
        b.eidolons = rank;
        let mut s = installed(s, b);
        s.max_actions = 3;
        let r = play(
            &s,
            &[
                (0, Ultimate, Some(ALLY_A)),
                (0, Skill, Some(ALLY_A)),
                (1, Basic, None),
            ],
        );
        assert_eq!(r.ally_skill_points, if rank == 0 { 1 } else { 3 });
        close(enemy_loss(&r, 0), 242. * if rank == 0 { 1.3 } else { 1.6 });
    }
}
#[test]
fn opening_trace_and_rank_four_have_separate_energy_timings() {
    for rank in 0..=6 {
        let mut b = build(BASE, 0.);
        b.eidolons = rank;
        b.traces.b2 = true;
        let s = installed(raw(BASE, Front), b);
        let r = play(&s, &[(0, Basic, Some(UnitId(3)))]);
        close(state(&r, SUNDAY).energy, if rank >= 4 { 53. } else { 45. });
        close(enemy_loss(&r, 0), if rank >= 3 { 11. } else { 10. });
    }
}
#[test]
fn s2_front_shares_crit_damage_but_only_speeds_the_chosen_ally() {
    for (star, cd, speed) in [
        (1, 0.36, 0.2),
        (2, 0.46, 0.26),
        (3, 0.56, 0.32),
        (4, 0.66, 0.38),
    ] {
        let mut s = raw(S2, Front);
        s.allies[0].stats.speed = 1.;
        s.allies[2].stats.speed = 55.;
        let mut b = build(S2, 130.);
        b.stars = star;
        let mut s = installed(s, b);
        s.max_actions = 3;
        let r = play(
            &s,
            &[
                (0, Ultimate, Some(ALLY_A)),
                (1, Basic, None),
                (2, Basic, None),
            ],
        );
        close(state(&r, ALLY_A).energy, 20.);
        close(enemy_loss(&r, 0), 200. * (2. + cd));
        close(r.elapsed_av, 10000. / 55.);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, Some(ALLY_A)), (1, Basic, None)]);
        close(r.elapsed_av, 10000. / (50. * (1. + speed)));
    }
}
#[test]
fn cast_target_is_local_to_the_session_fork() {
    let s = installed(raw(BASE, Front), build(BASE, 130.));
    let mut session = BattleSession::new(&s, 42).unwrap();
    super::next_decision(&mut session);
    let fork = session.fork().unwrap();
    for (branch, target, other) in [(fork, ALLY_A, ALLY_B), (session, ALLY_B, ALLY_A)] {
        let r = super::play_steps(&s, branch, &[(0, Ultimate, Some(target))]);
        close(state(&r, target).energy, 20.);
        close(state(&r, other).energy, 0.);
    }
}
#[test]
fn skill_pulls_owner_before_their_traditional_summon_and_buffs_both() {
    let mut s = raw(BASE, Front);
    let mut strike = action("assist", vec![damage(100., Target::AllEnemies)]);
    strike.kind = ActionKind::FollowUp;
    s.mechanics.controlled_summons.insert("drone".into(), true);
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "drone".into(),
        owner: ALLY_A,
        speed: 1.,
        action: strike,
    });
    for rank in [0, 1] {
        let mut b = build(BASE, 0.);
        b.eidolons = rank;
        let mut scenario = s.clone();
        if rank == 1 {
            scenario.waves[0][0].stats.defense = 210.;
        }
        let owner = if rank == 1 { 360. / 1.84 } else { 360. };
        let summon = if rank == 1 { 180. / 1.60 } else { 180. };
        let mut s = installed(scenario, b);
        s.max_actions = 2;
        let r = play(&s, &[(0, Skill, Some(ALLY_A)), (1, Basic, None)]);
        close(enemy_loss(&r, 0), owner);
        s.max_actions = 3;
        let r = play(&s, &[(0, Skill, Some(ALLY_A)), (1, Basic, None)]);
        close(r.elapsed_av, 100.);
        close(enemy_loss(&r, 0), owner + summon);
    }
}
#[test]
fn backline_auto_ultimate_has_its_own_energy_floor() {
    for stars in 1..=4 {
        let s = raw_with_allies(S2, Back, false);
        let mut b = build(S2, 130.);
        b.stars = stars;
        let s = installed(s, b);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, ALLY_A).energy, 40.);
        close(state(&r, SUNDAY).energy, 5.);
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn harmony_recipients_receive_the_buff_without_being_pulled() {
    let mut s = raw(BASE, Front);
    s.allies[1].actions = vec![idle()];
    let robin = build_at(ALLY_A, 1309, Some(0.));
    s.install_lineup_with_fixed_allies(&[build(BASE, 0.), robin], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(ALLY_A)), (2, Basic, None)]);
    close(r.elapsed_av, 10000. / 60.);
    assert!(!state(&r, ALLY_A).modifiers.is_empty());
}
#[test]
fn blessing_moves_while_the_second_eidolon_refund_is_once_per_battle() {
    let mut s = raw(BASE, Front);
    s.ally_skill_points.initial = 1;
    let mut b = build(BASE, 130.);
    b.eidolons = 2;
    s.allies[0].stats.speed = 1.;
    s.allies[2].actions[0].effects.push(Effect::Energy {
        target: Target::AllAllies,
        amount: 130.,
    });
    let mut s = installed(s, b);
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Ultimate, Some(ALLY_A)),
            (2, Basic, None),
            (0, Ultimate, Some(ALLY_B)),
            (1, Basic, None),
        ],
    );
    close(enemy_loss(&r, 0), 400.);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn blessing_expires_on_the_third_sunday_turn_start() {
    for (speed, expected) in [(35., 242.), (30., 200.)] {
        let mut s = raw(BASE, Front);
        s.allies[1].stats.speed = speed;
        s.allies[2].stats.speed = 1.;
        let mut s = installed(s, build(BASE, 130.));
        let turns = if speed > 33. { 2 } else { 3 };
        s.max_actions = turns + 2;
        let mut steps = vec![(0, Ultimate, Some(ALLY_A))];
        steps.extend(vec![(0, Basic, Some(UnitId(3))); turns as usize]);
        steps.push((1, Basic, None));
        let r = play(&s, &steps);
        close(enemy_loss(&r, 0), expected + 10. * f64::from(turns));
    }
}
#[test]
fn sixth_eidolon_turns_excess_crit_rate_into_crit_damage() {
    let mut b = build(BASE, 130.);
    b.eidolons = 6;
    let mut s = installed(raw(BASE, Front), b);
    s.allies[0].stats.speed = 1.;
    s.allies[2].stats.speed = 1.;
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, Some(ALLY_A)), (1, Basic, None)]);
    let a = state(&r, ALLY_A);
    assert!(a.alive);
    close(
        enemy_loss(&r, 0),
        100. * 1.3 * (2. + 0.336 + 0.128 + 2. * 0.22),
    );
}
#[test]
fn mixed_backline_pam_and_front_sunday_are_registration_order_independent() {
    let run = |reverse: bool| {
        let mut s = raw(S2, Front);
        s.allies[2].actions = vec![idle()];
        s.allies[2].stats.speed = 100.;
        s.mechanics.base_speed.insert(ALLY_B, 100.);
        s.allies[2].stats.crit_rate = 0.;
        s.mechanics.currency_wars[2].row = Back;
        let mut party = [build(S2, 130.), build_at(ALLY_B, 604202, Some(0.))];
        if reverse {
            party.reverse();
        }
        s.install_lineup_with_fixed_allies(&party, TeamBuild::default())
            .unwrap();
        s.max_actions = 2;
        play(&s, &[(0, Ultimate, Some(ALLY_A))])
    };
    let a = run(false);
    let b = run(true);
    for r in [&a, &b] {
        close(
            state(r, ALLY_B).dynamic_values[&"pam.record_damage".into()],
            enemy_loss(r, 0) * 0.3,
        );
        close(state(r, ALLY_A).energy, 20.);
        assert!(enemy_loss(r, 0) > 0.);
    }
    close(enemy_loss(&a, 0), enemy_loss(&b, 0));
    close(a.elapsed_av, b.elapsed_av);
}

#[test]
fn own_ultimate_restores_energy_without_stealing_an_allies_blessing() {
    let mut s = raw(BASE, Front);
    s.allies[0].stats.speed = 1.;
    s.allies[2].actions[0].effects.push(Effect::Energy {
        target: Target::AllAllies,
        amount: 130.,
    });
    let mut s = installed(s, build(BASE, 130.));
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Ultimate, Some(ALLY_A)),
            (2, Basic, None),
            (0, Ultimate, Some(SUNDAY)),
            (1, Basic, None),
        ],
    );
    close(state(&r, SUNDAY).energy, 31.);
    close(enemy_loss(&r, 0), 442.);
}
#[test]
fn cleanse_trace_removes_the_newest_debuff_only_from_the_selected_ally() {
    let mut s = raw(BASE, Front);
    let curses = ["older", "newer"].map(|name| {
        timed_status(
            &mut s,
            name,
            StatusKind::Debuff,
            10,
            &[],
            None,
            Target::AllEnemies,
        )
        .unwrap()
    });
    s.waves[0][0].stats.speed = 150.;
    s.waves[0][0].actions = vec![action("curse", curses.to_vec())];
    let mut b = build(BASE, 0.);
    b.traces.b3 = true;
    let mut s = installed(s, b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(ALLY_A))]);
    let has = |id: UnitId, key: &str| {
        state(&r, id)
            .modifiers
            .iter()
            .any(|m| m.id == format!("cw/status/{key}"))
    };
    assert!(
        has(ALLY_A, "older") && !has(ALLY_A, "newer"),
        "{:?}",
        state(&r, ALLY_A).modifiers
    );
    assert!(has(ALLY_B, "older") && has(ALLY_B, "newer"));
}
#[test]
fn s2_records_permanent_combo_separately_from_lucky_hits() {
    for row in [Front, Back] {
        for (star, rate) in [(1, 0.15), (2, 0.2), (3, 0.3), (4, 0.4)] {
            let mut b = build(S2, 0.);
            b.stars = star;
            let s = installed(raw(S2, row), b);
            close(
                s.mechanics.dynamic_values[&SUNDAY][&CURRENCY_WARS_BASE_COMBO_RATE.into()],
                rate,
            );
            close(s.mechanics.currency_wars[0].lucky_hit_rate, 0.);
        }
    }
}
#[test]
fn a_late_garmentmaker_does_not_copy_an_existing_blessing() {
    let mut s = raw(BASE, Front);
    super::add_elements(&mut s, &[battle_core::elements::Element::Thunder]);
    s.allies[0].stats.speed = 1.;
    s.allies[1].stats.speed = 120.;
    s.allies[1].max_energy = 350.;
    s.allies[1].stats.crit_rate = 0.;
    s.allies[1].actions = vec![idle()];
    let a = CharacterBuild::new(ALLY_A, 1402);
    s.install_lineup_with_fixed_allies(&[build(BASE, 130.), a], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, Some(ALLY_A)), (1, Skill, None)]);
    let sprite = state(&r, GARMENTMAKER);
    assert!(sprite.alive);
    assert!(state(&r, ALLY_A)
        .modifiers
        .iter()
        .any(|m| m.id.contains("sunday")));
    assert!(!sprite.modifiers.iter().any(|m| m.id.contains("sunday")));
}

#[test]
fn an_energy_grant_never_fills_acherons_special_resource() {
    let mut s = raw(BASE, Front);
    super::add_elements(&mut s, &[battle_core::elements::Element::Thunder]);
    let mut b = build(BASE, 130.);
    b.traces.b1 = true;
    s.allies[1].actions = vec![idle()];
    s.install_lineup_with_fixed_allies(&[b, build_at(ALLY_A, 1308, None)], TeamBuild::default())
        .unwrap();
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut session);
    let before = super::observed(&d, ALLY_A).ultimate_resource.unwrap();
    let r = super::play_steps(&s, session, &[(0, Ultimate, Some(ALLY_A))]);
    assert_eq!(state(&r, ALLY_A).ultimate_resource, Some(before));
    close(state(&r, ALLY_A).energy, 0.);
}
#[test]
fn permanent_combo_does_not_make_a_backline_skill_spend_points() {
    for (star, speed) in [(1, 100.), (2, 125.), (3, 150.), (4, 175.)] {
        let s = raw_with_allies(S2, Back, false);
        let mut b = build(S2, 0.);
        b.stars = star;
        let s = installed(s, b);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, SUNDAY).energy, 30.);
        close(r.elapsed_av, 10000. / speed);
        assert_eq!(r.ally_skill_points, 3);
    }
}
#[test]
fn s2_speed_also_advances_the_active_traditional_summon() {
    let mut s = raw(S2, Front);
    for u in &mut s.allies {
        u.stats.speed = 1.;
        s.mechanics.base_speed.insert(u.id, 1.);
    }
    let mut strike = action("assist", vec![damage(100., Target::AllEnemies)]);
    strike.kind = ActionKind::FollowUp;
    s.mechanics.controlled_summons.insert("drone".into(), true);
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "drone".into(),
        owner: ALLY_A,
        speed: 100.,
        action: strike,
    });
    let mut s = installed(s, build(S2, 130.));
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, Some(ALLY_A))]);
    close(r.elapsed_av, 10000. / 120.);
    close(enemy_loss(&r, 0), 100.);
}
#[test]
fn falling_in_battle_removes_the_blessing_before_the_allies_next_hit() {
    let mut s = raw(BASE, Front);
    s.allies[0].stats.speed = 1.;
    s.allies[0].initial_hp = 1.;
    s.allies[2].stats.speed = 1.;
    s.waves[0][0].stats.speed = 75.;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(50., Target::AllEnemies)])];
    let mut s = installed(s, build(BASE, 130.));
    s.max_actions = 3;
    let r = play(&s, &[(0, Ultimate, Some(ALLY_A)), (1, Basic, None)]);
    assert!(!state(&r, SUNDAY).alive);
    close(enemy_loss(&r, 0), 200.);
}

#[test]
fn s2_fills_missing_speed_bases_after_assembly_without_overwriting_a_supplied_base() {
    let mut s = raw(S2, Front);
    s.mechanics.base_speed.clear();
    s.mechanics.base_speed.insert(ALLY_A, 40.);
    let s = installed(s, build(S2, 130.));
    close(s.mechanics.base_speed[&ALLY_A], 40.);
    close(s.mechanics.base_speed[&ALLY_B], 60.);
    for (id, speed) in [(ALLY_A, 58.), (ALLY_B, 72.)] {
        let r = play(&s, &[(0, Ultimate, Some(id))]);
        close(state(&r, id).speed, speed);
    }
}

#[test]
fn backline_cannot_target_another_backliner_even_with_the_highest_carry_score() {
    for energy in [0., 130.] {
        let mut s = raw(S2, Back);
        s.mechanics.currency_wars[2].row = Back;
        let mut team = TeamBuild::default();
        for (id, score) in [(ALLY_B, 1000.), (ALLY_A, 1.)] {
            team.scores.insert(
                id,
                AllyScore {
                    damage_carry: score,
                    carry_weight: score,
                    ..Default::default()
                },
            );
        }
        s.install_lineup_with_fixed_allies(&[build(S2, energy)], team)
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        let target = state(&r, ALLY_A);
        if energy > 0. {
            close(target.energy, 40.);
            close(state(&r, ALLY_B).energy, 0.);
        } else {
            assert!(target
                .modifiers
                .iter()
                .any(|m| m.id == "sunday.skill_damage"));
            assert!(!state(&r, ALLY_B)
                .modifiers
                .iter()
                .any(|m| m.id == "sunday.skill_damage"));
        }
    }
}
#[test]
fn automatic_front_skips_full_energy_and_uses_a_refunded_skill() {
    let mut s = raw(BASE, Front);
    s.allies[1].initial_energy = 100.;
    s.ally_skill_points.initial = 1;
    let mut team = TeamBuild::default();
    team.scores.insert(
        ALLY_A,
        AllyScore {
            damage_carry: 999.,
            ..Default::default()
        },
    );
    s.install_lineup_with_fixed_allies(&[build(BASE, 130.)], team)
        .unwrap();
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY_B).energy, 20.);
    assert_eq!(r.ally_skill_points, 1);
    close(enemy_loss(&r, 0), 0.);
}
#[cfg(feature = "diagnostics")]
#[test]
fn replay_retains_automatic_targeting_and_the_shared_blessing() {
    let mut s = installed(raw(S2, Back), build(S2, 130.));
    s.max_actions = 7;
    let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let run = |s: &Scenario| serde_json::to_value(simulate(s, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&restored));
}

#[test]
fn a_summon_present_at_cast_gets_speed_and_a_later_one_only_gets_the_aura() {
    for present in [false, true] {
        let mut s = raw(S2, Front);
        super::add_elements(&mut s, &[battle_core::elements::Element::Thunder]);
        s.allies[0].stats.speed = 1.;
        s.allies[1].stats.speed = 120.;
        s.mechanics.base_speed.insert(ALLY_A, 120.);
        s.allies[1].max_energy = 350.;
        s.allies[1].stats.crit_rate = 0.;
        s.allies[1].actions = vec![idle()];
        let mut a = CharacterBuild::new(ALLY_A, 140202);
        a.initial_energy = Some(1.);
        s.install_lineup_with_fixed_allies(&[build(S2, 130.), a], TeamBuild::default())
            .unwrap();
        s.max_actions = 2;
        let mut steps = [(0, Ultimate, Some(ALLY_A)), (1, Skill, None)];
        if present {
            steps.reverse();
        }
        let r = play(&s, &steps);
        let sprite = state(&r, GARMENTMAKER);
        assert!(sprite.alive);
        assert!(
            sprite.modifiers.iter().any(|m| m.id == "sunday.team_crit"),
            "{:?}",
            sprite.modifiers
        );
        assert_eq!(
            sprite.modifiers.iter().any(|m| m.id == "sunday.blessed"),
            present
        );
        close(sprite.speed, 42. * if present { 1.2 } else { 1. });
    }
}
#[test]
fn six_eidolon_talent_caps_at_three_and_converts_excess_only_once() {
    let mut b = build(BASE, 130.);
    b.eidolons = 6;
    let mut s = raw(BASE, Front);
    s.allies[2].stats.speed = 1.;
    s.allies[1].stats.speed = 1.;
    let mut s = installed(s, b);
    s.max_actions = 7;
    let mut steps = vec![(0, Ultimate, Some(ALLY_A))];
    for _ in 0..3 {
        steps.extend([(0, Skill, Some(ALLY_A)), (1, Basic, None)]);
    }
    let r = play(&s, &steps);
    let a = state(&r, ALLY_A);
    assert_eq!(
        a.modifiers
            .iter()
            .find(|m| m.id == "sunday.talent")
            .unwrap()
            .stacks,
        3
    );
    // 第三次出手时蒙福刚好过期，天赋仍叠三层。
    let first = 100. * 1.63 * (2. + 0.464 + 0.88);
    let second = 100. * 1.63 * (2. + 0.464 + 1.32);
    let third = 100. * 1.33 * (2. + 1.32);
    close(enemy_loss(&r, 0), first + second + third);
}

#[test]
fn automatic_first_skill_works_before_blessing_but_respects_last_point_reserve() {
    for id in [BASE, S2] {
        for reserve in [false, true] {
            let mut s = raw(id, Front);
            s.ally_skill_points.initial = 1;
            if reserve {
                s.mechanics
                    .auto_profiles
                    .entry(ALLY_A)
                    .or_default()
                    .tags
                    .insert(AutoTag::AlwaysNeedsPoint);
            }
            let r = simulate(&installed(s, build(id, 0.)), 42).unwrap();
            assert_eq!(r.ally_skill_points, if reserve { 2 } else { 0 });
        }
    }
}

#[test]
fn full_carry_holds_energy_until_the_best_eligible_target_has_room() {
    let mut s = raw(BASE, Front);
    s.allies[1].initial_energy = 100.;
    let mut team = TeamBuild::default();
    for (id, damage_carry) in [(ALLY_A, 100.), (ALLY_B, 1.)] {
        team.scores.insert(
            id,
            AllyScore {
                damage_carry,
                ..Default::default()
            },
        );
    }
    s.install_lineup_with_fixed_allies(&[build(BASE, 130.)], team)
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, SUNDAY).energy, 130.);
    close(state(&r, ALLY_B).energy, 0.);
}
