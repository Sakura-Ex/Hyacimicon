//! 知更鸟。用固定伤害拆分咏叹调、协奏附伤和攻击回能。
use super::{build_at, elation_scene, enemy_loss, play};
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;
const S2: u32 = 130902;
const BASE: u32 = 1309;

const ROBIN: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);

fn raw(base: bool) -> Scenario {
    with_enemies(base, 3)
}

fn with_enemies(base: bool, enemies: usize) -> Scenario {
    let mut s = elation_scene(
        vec![(unit(ROBIN, 100.), Front), (unit(ALLY, 10.), Front)],
        enemies,
        base,
    );
    s.allies[1].actions = vec![action(
        "sweep",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(25., Target::AllEnemies),
                damage(75., Target::AllEnemies),
            ],
        }],
    )];
    s
}
fn make(id: u32, star: u8, rank: u8, energy: f64) -> Scenario {
    let mut s = raw(id == BASE);
    let mut b = build_at(ROBIN, id, Some(energy));
    b.stars = star;
    b.eidolons = rank;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}

#[test]
fn s2_aria_is_active_before_the_first_turn_without_casting_a_skill() {
    for (id, star, bonus) in [
        (BASE, 1, 0.),
        (S2, 1, 0.5),
        (S2, 2, 0.7),
        (S2, 3, 0.9),
        (S2, 4, 1.1),
    ] {
        let mut s = make(id, star, 0, 0.);
        s.allies[1].stats.speed = 125.;
        let r = simulate(&s, 42).unwrap();
        for i in 0..3 {
            close(enemy_loss(&r, i), 100. * (1. + bonus));
        }
        assert_eq!(r.ally_skill_points, 3);
        close(state(&r, ROBIN).energy, 2.);
    }
}

#[test]
fn base_skill_refreshes_without_stacking_and_does_not_count_as_an_attack() {
    let mut s = make(BASE, 1, 0, 0.);
    s.allies[1].stats.speed = 45.;
    s.max_actions = 3;
    let r = play(&s, &[(0, Skill, None), (0, Skill, None), (1, Basic, None)]);
    close(enemy_loss(&r, 0), 150.);
    close(state(&r, ROBIN).energy, 62.);
    assert_eq!(r.ally_skill_points, 1);
}

#[test]
fn basic_and_technique_energy_and_first_turn_trace() {
    for rank in 0..=6 {
        let mut s = raw(true);
        let mut b = build_at(ROBIN, BASE, Some(0.));
        b.technique = true;
        b.eidolons = rank;
        b.traces.b1 = true;
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        let r = play(&s, &[(0, Basic, Some(UnitId(4)))]);
        close(enemy_loss(&r, 2), if rank >= 5 { 11. } else { 10. });
        close(enemy_loss(&r, 0), 0.);
        close(r.elapsed_av, 75.);
        close(state(&r, ROBIN).energy, if rank >= 2 { 28. } else { 27. });
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn concerto_pulls_teammates_then_returns_robin_at_speed_ninety() {
    for id in [BASE, S2] {
        let mut s = make(id, 1, 0, 160.);
        s.max_actions = 3;
        let r = play(
            &s,
            &[(0, Ultimate, None), (1, Basic, None), (0, Skill, None)],
        );
        close(r.elapsed_av, 10000. / 90.);
        close(state(&r, ROBIN).energy, if id == BASE { 37. } else { 39. });
        assert_eq!(r.ally_skill_points, 2);
    }
}

#[test]
fn one_multihit_area_attack_grants_one_fixed_crit_on_a_single_victim() {
    for (id, star, attack, ratio, bonus, energy) in [
        (BASE, 1, 10. + 2.28 + 200., 1.2, 0., 7.),
        (S2, 1, 10. + 1.8 + 160., 1.2, 0.5, 9.),
        (S2, 2, 10. + 2.52 + 224., 1.5, 0.7, 9.5),
        (S2, 3, 10. + 3.24 + 288., 2.16, 0.9, 10.),
        (S2, 4, 10. + 3.96 + 352., 3.36, 1.1, 10.5),
    ] {
        let mut s = make(id, star, 0, 160.);
        s.max_actions = 2;
        for cd in [0., 5.] {
            s.allies[0].stats.crit_damage = cd;
            let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
            close(r.elapsed_av, 0.);
            close(state(&r, ROBIN).energy, energy);
            let mut losses = [0, 1, 2].map(|i| enemy_loss(&r, i));
            losses.sort_by(f64::total_cmp);
            close(losses[0], 100. * (1. + bonus));
            close(losses[1], losses[0]);
            let strength = if id == BASE {
                1.
            } else {
                [1.25, 2., 2.75, 3.5][usize::from(star - 1)]
            };
            close(
                losses[2],
                (100. + attack * ratio * 2.5 * strength) * (1. + bonus),
            );
        }
    }
}

#[test]
fn an_idle_ally_gives_no_concerto_damage_or_energy() {
    let mut s = make(S2, 1, 0, 160.);
    s.allies[1].actions = vec![idle()];
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
    close(state(&r, ROBIN).energy, 5.);
    close(enemy_loss(&r, 0), 0.);
}

#[test]
fn extra_energy_cannot_reopen_the_ultimate_until_the_countdown_and_forks_agree() {
    let mut s = make(S2, 1, 0, 160.);
    s.max_actions = 3;
    s.allies[1].actions[0].effects.insert(
        0,
        Effect::Energy {
            amount: 160.,
            target: Target::AllAllies,
        },
    );
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut session);
    let op = d
        .legal
        .iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap()
        .clone();
    session.submit(d.id, Some(op)).unwrap();
    let d = super::next_decision(&mut session);
    assert!(d.legal.iter().all(|op| op.actor == 1));
    let fork = session.fork().unwrap();
    for session in [fork, session] {
        let r = super::play_steps(
            &s,
            session,
            &[(1, Basic, None), (0, Basic, Some(UnitId(3)))],
        );
        close(r.elapsed_av, 10000. / 99.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn fourth_ten_replay_with_both_front_choices_in_either_registration_order() {
    use battle_core::elements::Element;
    use BattleRow::Back;
    for alternate in [false, true] {
        let roles = [
            (ROBIN, S2, Front),
            (UnitId(1), 130602, Front),
            (UnitId(2), 122002, Front),
            (UnitId(3), 122102, if alternate { Back } else { Front }),
            (UnitId(4), 132102, if alternate { Front } else { Back }),
            (UnitId(5), 121102, Back),
            (UnitId(6), 140602, Back),
            (UnitId(7), 110502, Back),
            (UnitId(8), 140702, Back),
            (UnitId(9), 800902, Back),
        ];
        let make = |reverse| {
            let mut s = elation_scene(
                roles
                    .iter()
                    .map(|&(id, _, row)| (unit(id, 100.), row))
                    .collect(),
                3,
                false,
            );
            super::add_elements(&mut s, &Element::ALL);
            for u in &mut s.allies {
                u.stats.max_hp = 10000.;
                u.initial_hp = 10000.;
            }
            for f in &mut s.waves[0] {
                f.initial_hp = 1e9;
                f.stats.max_hp = 1e9;
                f.stats.speed = 110.;
                f.actions = vec![action("slam", vec![damage(300., Target::AllEnemies)])];
                f.stats.toughness_broken = false;
                s.mechanics.toughness.insert(f.id, 500.);
                s.mechanics.max_toughness.insert(f.id, 500.);
                s.mechanics
                    .natural_weaknesses
                    .insert(f.id, vec![Element::Wind, Element::Physical, Element::Fire]);
            }
            let mut builds = roles.map(|(id, num, _)| CharacterBuild::new(id, num));
            builds[0].initial_energy = Some(160.);
            builds[4].break_damage = Some(BreakDamage {
                level_multiplier: 100.,
                stance_unit: 10.,
                break_effect: 0.,
            });
            if reverse {
                builds.reverse();
            }
            let mut team = super::elation_team(90.);
            team.level_base_attack = 100.;
            s.install_lineup(&builds, team).unwrap();
            s.max_actions = 60;
            s
        };
        let scene = make(false);
        let other: Scenario =
            serde_json::from_slice(&serde_json::to_vec(&make(true)).unwrap()).unwrap();
        for seed in [1, 42, 123] {
            let a = simulate(&scene, seed).unwrap();
            let b = simulate(&other, seed).unwrap();
            assert_eq!(a.actions, 60);
            assert!(a.elapsed_av > 0.);
            assert!(
                serde_json::to_value(&a).unwrap() == serde_json::to_value(&b).unwrap(),
                "formation {alternate} seed {seed}"
            );
        }
    }
}

#[test]
fn full_energy_accelerates_the_remaining_distance_after_each_attack() {
    for (stars, ratio) in [(1, 0.10), (2, 0.15), (3, 0.20), (4, 0.25)] {
        let mut s = make(S2, stars, 0, 160.);
        // 先用不造成伤害的效果补满能量，第一击发生在 0 AV。
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions[0].effects.insert(
            0,
            Effect::Energy {
                amount: 160.,
                target: Target::AllAllies,
            },
        );
        s.max_actions = 20;
        s.max_av = 110.;
        // 开大拉条会使第一击提前到零，后续以 50 AV 间隔追加层数。
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        let op = d
            .legal
            .iter()
            .find(|op| s.allies[op.actor].actions[op.action].kind == Ultimate)
            .unwrap()
            .clone();
        session.submit(d.id, Some(op)).unwrap();
        for _ in 0..2 {
            let d = super::next_decision(&mut session);
            let basic = d.legal.iter().find(|op| op.actor == 1).unwrap().clone();
            session.submit(d.id, Some(basic)).unwrap();
        }
        let d = super::next_decision(&mut session);
        let due = 50. + (10000. - 50. * 90. * (1. + ratio)) / (90. * (1. + 2. * ratio));
        close(d.observation.now, due);
        assert!(d.legal.iter().any(|op| op.actor == 0));
    }
}

#[test]
fn e6_only_enhances_the_first_eight_attacks_in_one_concerto() {
    let mut s = make(BASE, 1, 6, 160.);
    for count in [1, 8, 9] {
        s.allies[1].actions[0].effects = vec![
            Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies)]
            };
            count
        ];
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
        let total = (0..3).map(|i| enemy_loss(&r, i)).sum::<f64>();
        let extra = (10. + 10. * 0.2432 + 230.) * 1.296 * 1.24;
        let enhanced = count.min(8) as f64;
        close(
            total,
            (count as f64) * 3. * 1.24 + extra * (7. * enhanced + 2.5 * (count as f64 - enhanced)),
        );
        close(
            state(&r, ROBIN).dynamic_values[&"robin.enhanced".into()],
            8. - enhanced,
        );
    }
}

#[test]
fn an_enemy_control_attempt_during_concerto_skips_only_the_singer() {
    let mut s = make(BASE, 1, 0, 160.);
    let lock = restrict_turn(&mut s, "lock", Permission::Action, Target::AllEnemies, None);
    s.waves[0][0].stats.speed = 150.;
    s.waves[0][0].actions = vec![action("control", vec![lock])];
    s.max_actions = 3;
    let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
    for (id, locked) in [(ALLY, true), (ROBIN, false)] {
        assert_eq!(
            state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id.ends_with("/lock")),
            locked
        );
    }
}

#[test]
fn filling_with_the_s2_refund_does_not_retroactively_accelerate_the_same_hit() {
    let mut s = make(S2, 1, 0, 160.);
    s.max_actions = 3;
    s.allies[1].actions[0].effects.insert(
        0,
        Effect::Energy {
            amount: 152.,
            target: Target::AllAllies,
        },
    );
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (1, Basic, None),
            (0, Basic, Some(UnitId(3))),
        ],
    );
    close(state(&r, ROBIN).energy, 160.);
    close(r.elapsed_av, 10000. / 90.);
}

#[test]
fn aria_expires_on_the_third_robin_turn_and_auto_renews_it() {
    let mut s = make(S2, 1, 0, 0.);
    s.max_actions = 3;
    let manual = play(&s, &[(0, Basic, Some(UnitId(2))); 3]);
    assert!(!state(&manual, ALLY)
        .modifiers
        .iter()
        .any(|m| m.id == "robin.damage"));
    let auto = simulate(&s, 42).unwrap();
    assert_eq!(auto.ally_skill_points, 4);
    assert!(state(&auto, ALLY)
        .modifiers
        .iter()
        .any(|m| m.id == "robin.damage"));
}

#[test]
fn a_benched_front_only_singer_provides_no_opening_buff() {
    let mut s = raw(false);
    s.mechanics.currency_wars[0].row = BattleRow::Back;
    s.allies[1].stats.speed = 80.;
    s.install_lineup_with_fixed_allies(&[build_at(ROBIN, S2, None)], TeamBuild::default())
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(enemy_loss(&r, 0), 100.);
}

#[test]
fn technique_is_once_each_wave_but_advancement_is_only_at_battle_start() {
    let mut s = with_enemies(true, 2);
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 1.;
    let mut b = build_at(ROBIN, BASE, Some(0.));
    b.technique = true;
    b.traces.b1 = true;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(
        &s,
        &[(0, Basic, Some(UnitId(2))), (0, Basic, Some(UnitId(3)))],
    );
    close(state(&r, ROBIN).energy, 54.);
    close(r.elapsed_av, 175.);
}

#[test]
fn robin_and_xueyi_preserve_karma_and_concerto_across_reversed_registration() {
    use battle_core::elements::Element;
    let make = |reverse: bool| {
        let mut s = elation_scene(
            vec![(unit(ROBIN, 100.), Front), (unit(UnitId(1), 90.), Front)],
            1,
            false,
        );
        let foe = &mut s.waves[0][0];
        foe.stats.toughness_broken = false;
        s.mechanics.toughness.insert(foe.id, 500.);
        s.mechanics.max_toughness.insert(foe.id, 500.);
        s.mechanics
            .natural_weaknesses
            .insert(foe.id, vec![Element::Quantum, Element::Physical]);
        let mut x = build_at(UnitId(1), 121402, Some(0.));
        x.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        let mut party = [build_at(ROBIN, S2, Some(160.)), x];
        if reverse {
            party.reverse();
        }
        s.install_lineup(&party, TeamBuild::default()).unwrap();
        s.max_actions = 2;
        play(&s, &[(0, Ultimate, None), (1, Basic, Some(UnitId(2)))])
    };
    let a = make(false);
    let b = make(true);
    for r in [&a, &b] {
        close(
            state(r, UnitId(1)).dynamic_values[&"xueyi.karma".into()],
            1.,
        );
        close(state(r, ROBIN).energy, 9.);
        close(state(r, UnitId(2)).toughness, 490.);
    }
    close(enemy_loss(&a, 0), enemy_loss(&b, 0));
}

#[test]
fn automatic_aria_respects_reserve_and_opening_state() {
    for (id, reserve, expected) in [(BASE, true, 2), (BASE, false, 0), (S2, false, 2)] {
        let mut s = raw(id == BASE);
        s.ally_skill_points.initial = 1;
        if reserve {
            s.mechanics
                .auto_profiles
                .entry(ALLY)
                .or_default()
                .tags
                .insert(AutoTag::AlwaysNeedsPoint);
        }
        s.install_lineup_with_fixed_allies(&[build_at(ROBIN, id, Some(0.))], TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, expected);
    }
}
