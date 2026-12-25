//! 万敌 4.8。本体生命上限 1000，普攻、战技和终结技按 6/10/10 级手算。
use super::{build_at, elation_scene, enemy_loss, play};
use crate::common::*;
use battle_core::{
    content::*,
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const BASE: u32 = 1404;
const S2: u32 = 140402;

fn raw(id: u32, row: BattleRow, n: usize) -> Scenario {
    let mut party = vec![(unit("m", 100.), row)];
    if row == Back {
        party.push((unit("a", 10.), Front));
    }
    let mut s = elation_scene(party, n, id == BASE);
    s.ally_skill_points.initial = 0;
    s
}

fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}

fn base(energy: f64) -> CharacterBuild {
    build_at("m", BASE, Some(energy))
}

fn charge(r: &BattleResult) -> f64 {
    state(r, "m").dynamic_values["mydei.charge"]
}

#[test]
fn charge_rejects_legacy_values_before_installation_for_all_forms() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        let mut s = raw(id, row, 1);
        s.mechanics
            .dynamic_values
            .entry("m".into())
            .or_default()
            .insert("mydei.charge".into(), 100.);
        let err = super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(&[build_at("m", id, Some(0.))], TeamBuild::default())
        });
        assert!(err.contains("mydei.charge"), "{err}");
    }
}

#[test]
fn incoming_damage_uses_complete_hp_steps_and_never_boosts_self_cost() {
    for (id, hp, multiplier) in [
        (BASE, 4099., 1.),
        (BASE, 4100., 1.025),
        (BASE, 9000., 2.),
        (S2, 8999., 2.),
        (S2, 9000., 2.15),
        (S2, 59000., 9.5),
    ] {
        let mut s = raw(id, Front, 1);
        s.allies[0].stats.max_hp = hp;
        s.allies[0].initial_hp = hp;
        s.waves[0][0].stats.speed = 120.;
        s.waves[0][0].actions = vec![action(
            "incoming",
            vec![damage(hp * 0.01, Target::AllEnemies)],
        )];
        let mut b = build_at("m", id, Some(0.));
        b.traces.b3 = true;
        let mut s = install(s, b);
        close(charge(&simulate(&s, 42).unwrap()), multiplier);
        s.max_actions = 2;
        let r = play(&s, &[(0, Skill, Some("f0"))]);
        close(charge(&r), multiplier + 49.5);
    }
}

#[test]
fn all_front_star_levels_apply_their_own_amplification_without_changing_the_cost() {
    for (stars, bonus) in [(1, 0.15), (2, 0.30), (3, 0.45), (4, 0.60)] {
        let mut b = build_at("m", S2, Some(0.));
        b.stars = stars;
        let s = install(raw(S2, Front, 1), b);
        let r = play(&s, &[(0, Skill, Some("f0"))]);
        let power = [1.25, 1.75, 2.25, 2.75][usize::from(stars - 1)];
        close(enemy_loss(&r, 0), 900. * power * 2. * (1. + bonus));
        close(state(&r, "m").hp, 500.);
        close(charge(&r), 50.);
    }
}

#[test]
fn zero_sp_allows_current_hp_skill_and_its_damage_uses_max_hp() {
    for (hp, expected) in [(1000., 500.), (300., 150.), (1., 1.)] {
        let mut s = raw(BASE, Front, 4);
        s.allies[0].initial_hp = hp;
        let r = play(&install(s, base(0.)), &[(0, Skill, Some("f1"))]);
        close(state(&r, "m").hp, expected);
        close(charge(&r), (hp - expected) / 10.);
        close(state(&r, "m").energy, 30.);
        assert_eq!(r.ally_skill_points, 0);
        for (i, amount) in [500., 900., 500., 0.].into_iter().enumerate() {
            close(enemy_loss(&r, i), amount);
        }
    }
}

#[test]
fn basic_is_single_target_and_recovers_a_point() {
    let s = install(raw(BASE, Front, 2), base(0.));
    let r = play(&s, &[(0, Basic, Some("f1"))]);
    close(enemy_loss(&r, 0), 0.);
    close(enemy_loss(&r, 1), 500.);
    close(state(&r, "m").hp, 1000.);
    close(state(&r, "m").energy, 20.);
    assert_eq!(r.ally_skill_points, 1);
}

#[test]
fn ultimate_heals_before_blast_and_taunts_only_hit_targets() {
    let mut s = raw(BASE, Front, 3);
    s.allies[0].initial_hp = 400.;
    let r = play(&install(s, base(160.)), &[(0, Ultimate, Some("f0"))]);
    close(state(&r, "m").hp, 600.);
    close(state(&r, "m").energy, 5.);
    close(charge(&r), 20.);
    for (i, amount) in [1600., 1000., 0.].into_iter().enumerate() {
        close(enemy_loss(&r, i), amount);
        assert_eq!(
            state(&r, &format!("f{i}"))
                .modifiers
                .iter()
                .any(|m| m.id.contains("taunt")),
            i < 2
        );
    }
}

#[test]
fn technique_and_self_loss_enter_vendetta_and_force_the_next_turn() {
    let mut b = base(0.);
    b.technique = true;
    let mut s = install(raw(BASE, Front, 1), b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some("f0"))]);
    close(state(&r, "m").max_hp, 1500.);
    close(r.elapsed_av, 100.);
    close(enemy_loss(&r, 0), 800. + 900. + 1500. * 1.1);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn sixth_eidolon_forces_free_opening_at_zero_av() {
    let mut b = base(0.);
    b.eidolons = 6;
    let r = play(&install(raw(BASE, Front, 1), b), &[]);
    close(r.elapsed_av, 0.);
    close(state(&r, "m").max_hp, 1500.);
    close(state(&r, "m").energy, 30.);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn vendetta_does_not_take_the_players_ultimate_away() {
    let mut b = base(160.);
    b.eidolons = 6;
    let s = install(raw(BASE, Front, 3), b);
    let r = play(&s, &[(0, Ultimate, Some("f2"))]);
    close(enemy_loss(&r, 0), 0.);
    assert!(enemy_loss(&r, 2) > enemy_loss(&r, 1));
    close(state(&r, "m").energy, 5.);
}

#[test]
fn lethal_hit_in_vendetta_is_intercepted_and_only_the_trace_keeps_the_state() {
    for keep in [false, true] {
        let mut b = base(0.);
        b.technique = true;
        b.traces.b1 = keep;
        let mut s = raw(BASE, Front, 1);
        s.waves[0][0].stats.speed = 80.;
        s.waves[0][0].actions = vec![action("lethal", vec![damage(2000., Target::AllEnemies)])];
        s.max_av = 126.;
        s.max_actions = 20;
        let r = play(&install(s, b), &[(0, Skill, Some("f0"))]);
        assert!(state(&r, "m").alive);
        close(state(&r, "m").max_hp, if keep { 1500. } else { 1000. });
        if !keep {
            close(charge(&r), 0.);
        }
    }
}

#[test]
fn backline_opens_immediately_and_retains_charge_overflow_after_godslayer() {
    for stars in 1..=4 {
        let mut b = build_at("m", S2, Some(0.));
        b.stars = stars;
        let mut s = install(raw(S2, Back, 1), b);
        // 四星弑王可能在弑神出队前清场。
        s.waves[0][0].stats.max_hp = 1e7;
        s.waves[0][0].initial_hp = 1e7;
        let first = simulate(&s, 42).unwrap();
        close(first.elapsed_av, 0.);
        close(state(&first, "m").max_hp, 1500.);
        close(state(&first, "m").hp, 650.);
        close(charge(&first), 70.);
        // 开场提升上限后仍持有 1000 生命。第四次弑王后首次越过 150 点。
        s.max_actions = 5;
        let r = simulate(&s, 42).unwrap();
        close(charge(&r), 200. * (1. - 0.65_f64.powi(4)) - 150.);
        assert!(state(&r, "m").max_hp > 1500.);
        assert_eq!(r.ally_skill_points, 0);
    }
}

#[test]
fn godslayer_uses_the_ultimate_choice_and_e1_hits_every_enemy_at_the_primary_ratio() {
    for rank in [0, 1] {
        let mut b = base(130.);
        b.eidolons = rank;
        let mut s = install(raw(BASE, Front, 4), b);
        // 用满充能入场，扣一百点进入血仇。弑王回能后由玩家选边缘敌人开大。
        s.mechanics
            .dynamic_values
            .get_mut("m")
            .unwrap()
            .insert("mydei.charge".into(), 200.);
        let cast = |s: &Scenario| {
            let mut session = BattleSession::new(s, 42).unwrap();
            let mut fired = false;
            while let BattleStep::Decision(d) = session.advance().unwrap() {
                assert_eq!(d.point, DecisionPoint::Insert);
                let id = d.id;
                if let Some(op) = d.legal.first().cloned() {
                    assert!(!fired);
                    assert_eq!(s.allies[op.actor].actions[op.action].kind, Ultimate);
                    session.submit_targeted(id, op, "f0").unwrap();
                    fired = true;
                } else {
                    session.submit(id, None).unwrap();
                }
            }
            assert!(fired);
            session.into_result().unwrap()
        };
        s.max_actions = 2;
        let before = cast(&s);
        assert!(charge(&before) >= 150.);
        s.max_actions = 3;
        let after = cast(&s);
        close(after.elapsed_av, before.elapsed_av);
        close(charge(&after), charge(&before) - 150.);
        for (i, ratio) in (if rank == 0 {
            [2.8, 1.68, 0., 0.]
        } else {
            [3.1; 4]
        })
        .into_iter()
        .enumerate()
        {
            close(
                enemy_loss(&after, i) - enemy_loss(&before, i),
                1500. * ratio,
            );
        }
    }
}

#[test]
fn backline_healing_reads_the_fourth_parameter_and_e4_adds_twenty_points() {
    let finish = |rank, incoming| {
        let mut b = build_at("m", S2, Some(0.));
        b.eidolons = rank;
        let mut s = raw(S2, Back, 1);
        s.allies[0].stats.incoming_healing_bonus = incoming;
        s.max_actions = 5;
        let r = simulate(&install(s, b), 42).unwrap();
        let m = state(&r, "m");
        (m.hp, m.max_hp)
    };
    for (rank, ratio) in [(0, 0.70), (3, 0.70), (4, 0.90)] {
        let (unhealed, cap) = finish(rank, -1.);
        let (healed, _) = finish(rank, -0.5);
        close(healed - unhealed, cap * ratio * 0.5);
    }
}

#[test]
fn backline_healing_accumulates_front_heals_and_respects_the_e2_multiplier() {
    for (rank, per_step) in [(0, 15.), (2, 18.)] {
        let run = |amounts: &[f64]| {
            let mut s = raw(S2, Back, 1);
            s.allies[1].stats.max_hp = 10000.;
            s.allies[1].stats.speed = 300.;
            s.allies[1].actions = vec![action(
                "heal",
                amounts
                    .iter()
                    .map(|&flat| Effect::Heal {
                        scale: Scale::Attack,
                        ratio: 0.,
                        flat,
                        target: Target::SelfUnit,
                    })
                    .collect(),
            )];
            let mut b = build_at("m", S2, Some(0.));
            b.eidolons = rank;
            s.max_actions = 2;
            let r = simulate(&install(s, b), 42).unwrap();
            state(&r, "m").hp
        };
        let baseline = run(&[1999.]);
        close(run(&[1999., 1.]) - baseline, per_step);
        close(run(&[3000., 1000.]) - baseline, 2. * per_step);
    }
}

#[test]
fn counter_king_uses_front_members_gear_then_position_not_registration_order() {
    for (active, gear, expected) in [(false, 2, 1), (true, 2, 2), (true, 1, 3)] {
        let mut s = elation_scene(
            vec![
                (unit("m", 100.), Back),
                (unit("a", 90.), Front),
                (unit("b", 80.), Front),
                (unit("c", 70.), Front),
            ],
            1,
            false,
        );
        s.mechanics.ally_positions = vec![BattlePosition::Line { row: Back, slot: 0 }];
        s.mechanics
            .ally_positions
            .extend((0..3).map(|slot| BattlePosition::Line { row: Front, slot }));
        let mut team = TeamBuild::default();
        team.trait_status.push(LineupTrait {
            id: Some(200802),
            members: 3,
            active_threshold: if active { 2 } else { 0 },
        });
        for id in ["m", "b", "c"] {
            team.member_traits.insert(id.into(), vec![200802]);
        }
        let party = [
            ("c", 122102, 2),
            ("b", 110502, gear),
            ("a", 140102, 3),
            ("m", S2, 3),
        ]
        .map(|(owner, id, count)| {
            let mut b = build_at(owner, id, Some(0.));
            b.equipment_ids = vec![353005; count];
            b
        });
        super::add_elements(&mut s, &[battle_core::elements::Element::Ice]);
        s.install_lineup(&party, team).unwrap();
        let r = simulate(&s, 42).unwrap();
        for (i, id) in ["m", "a", "b", "c"].into_iter().enumerate() {
            assert_eq!(
                state(&r, id)
                    .modifiers
                    .iter()
                    .any(|m| m.id == "mydei.power"),
                i == 0 || i == expected
            );
        }
    }
}

#[test]
fn healing_charge_is_capped_per_action_including_overheal() {
    let mut s = elation_scene(
        vec![(unit("m", 100.), Front), (unit("a", 250.), Front)],
        1,
        true,
    );
    s.allies[1].actions = vec![action(
        "double-heal",
        vec![
            Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 1200.,
                target: Target::AllAllies,
            };
            2
        ],
    )];
    let mut b = base(0.);
    b.eidolons = 2;
    let mut s = install(s, b);
    s.mechanics
        .dynamic_values
        .get_mut("m")
        .unwrap()
        .insert("mydei.charge".into(), 100.);
    let initial = charge(&simulate(&s, 42).unwrap());
    for count in [2, 3] {
        s.max_actions = count;
        let r = simulate(&s, 42).unwrap();
        close(charge(&r), initial + 40. * f64::from(count - 1));
    }
}

#[test]
fn three_saves_preserve_vendetta_then_fourth_ends_it_and_fifth_kills() {
    let mut s = raw(BASE, Front, 1);
    s.waves[0][0].stats.speed = 900.;
    s.waves[0][0].actions = vec![action("fatal", vec![damage(5000., Target::AllEnemies)])];
    let mut b = base(0.);
    b.traces.b1 = true;
    let mut s = install(s, b);
    s.mechanics
        .dynamic_values
        .get_mut("m")
        .unwrap()
        .insert("mydei.charge".into(), 100.);
    s.max_actions = 30;
    for hits in 1..=5 {
        s.max_av = f64::from(hits) * 10000. / 900. + 0.01;
        let r = simulate(&s, 42).unwrap();
        let m = state(&r, "m");
        assert_eq!(m.alive, hits < 5);
        close(m.max_hp, if hits <= 3 { 1500. } else { 1000. });
        close(
            m.dynamic_values["mydei.saves"],
            f64::from((3 - hits).max(0)),
        );
    }
}

#[test]
fn lethal_damage_without_vendetta_still_defeats_mydei() {
    let mut s = raw(BASE, Front, 1);
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(2000., Target::AllEnemies)])];
    let r = simulate(&install(s, base(0.)), 42).unwrap();
    assert!(!state(&r, "m").alive);
}

fn mixed(reverse: bool) -> Scenario {
    let mut s = elation_scene(
        vec![(unit("m", 100.), Back), (unit("t", 80.), Front)],
        3,
        false,
    );
    let mut m = build_at("m", S2, Some(0.));
    m.light_cone = Some(LightConeBuild {
        id: LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH,
        superimposition: 1,
    });
    let mut t = build_at("t", 140302, Some(120.));
    t.light_cone = Some(LightConeBuild {
        id: LightConeId::IF_TIME_WERE_A_FLOWER,
        superimposition: 5,
    });
    let mut team = [m, t];
    if reverse {
        team.reverse();
    }
    s.install_lineup(&team, TeamBuild::default()).unwrap();
    s.max_actions = 8;
    s
}

#[test]
fn tribbie_and_mydei_do_not_depend_on_registration_order() {
    let a = simulate(&mixed(false), 42).unwrap();
    let b = simulate(&mixed(true), 42).unwrap();
    assert_eq!(a.actions, 8);
    for id in ["t", "m", "f0", "f1", "f2"] {
        close(state(&a, id).hp, state(&b, id).hp);
        close(state(&a, id).energy, state(&b, id).energy);
        assert_eq!(state(&a, id).dynamic_values, state(&b, id).dynamic_values);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn mixed_replay_preserves_vendetta_and_rocket_state() {
    let s = mixed(false);
    let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let run = |s: &Scenario| serde_json::to_value(simulate(s, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&restored));
}

/// 叠影一扣 300 点后战技再扣 2350 点，只有叠影五用例的光锥自身扣血超过 500。
#[test]
fn mydei_and_flame_of_blood_separate_the_two_hp_costs() {
    for (rank, hp, remaining, gain, damage) in [
        (1, 5_000., 2_350., 53., 5_850.),
        (5, 10_000., 4_600., 54., 18_000.),
    ] {
        let mut s = raw(BASE, Front, 1);
        s.allies[0].stats.max_hp = hp;
        s.allies[0].initial_hp = hp;
        s.waves[0][0].stats.max_hp = 100_000.;
        s.waves[0][0].initial_hp = 100_000.;
        let mut b = base(0.);
        b.light_cone = Some(LightConeBuild {
            id: LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH,
            superimposition: rank,
        });
        let s = install(s, b);
        let result = play(&s, &[(0, Skill, Some("f0"))]);
        close(state(&result, "m").hp, remaining);
        close(charge(&result), gain);
        close(100_000. - state(&result, "f0").hp, damage);
        close(state(&result, "m").dynamic_values["lc.23039.active"], 0.);
    }
}

/// 光锥晚于角色绑定。冲突时整队回滚，不能留下万敌的六个变量和监听器。
#[test]
fn mydei_rejects_an_occupied_light_cone_key_without_partial_installation() {
    let mut scene = raw(BASE, Front, 1);
    scene
        .mechanics
        .dynamic_values
        .entry("m".into())
        .or_default()
        .insert("lc.23039.active".into(), 7.);
    let mut b = base(0.);
    b.light_cone = Some(LightConeBuild {
        id: LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH,
        superimposition: 1,
    });
    let error = super::rejected_install(&mut scene, |s| {
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
    });
    assert!(error.contains("lc.23039.active"), "{error}");
    let values = &scene.mechanics.dynamic_values["m"];
    assert_eq!(values.len(), 1);
    close(values["lc.23039.active"], 7.);
}
