//! 050 景元。攻击力 10、敌人零防御，分别观察神君的行动轴和实际伤害。
use super::{add_elements, build_at, play, quantum_scene, target_loss};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const OWNER: UnitId = UnitId(0);
const PEER: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);
const BASE: u32 = 1204;
const S2: u32 = 120402;

fn raw(row: BattleRow, enemies: usize, speed: f64) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(OWNER, speed), row), (unit(PEER, 1.), Front)],
        enemies,
    );
    add_elements(&mut s, &[Element::Thunder]);
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s
}

fn build(id: u32, energy: f64) -> CharacterBuild {
    build_at(OWNER, id, Some(energy))
}

fn install(mut s: Scenario, b: CharacterBuild, actions: u32) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s.max_actions = actions;
    s
}

#[test]
fn basic_targets_one_without_accelerating_the_lord() {
    let s = install(raw(Front, 2, 100.), build(BASE, 0.), 1);
    let r = play(&s, &[(0, Basic, Some(UnitId(3)))]);
    close(target_loss(&r, FOE), 0.);
    close(target_loss(&r, UnitId(3)), 10.);
    close(state(&r, OWNER).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
    close(r.summon_axes[0].speed, 60.);
    close(r.summon_axes[0].remaining_distance, 4000.);
}

#[test]
fn skill_changes_speed_without_resetting_distance_then_lord_consumes_five_hits() {
    let s = install(raw(Front, 1, 100.), build(BASE, 0.), 2);
    let r = play(&s, &[(0, Skill, None)]);
    close(r.elapsed_av, 100. + 4000. / 80.);
    close(target_loss(&r, FOE), 10. + 5. * 6.6);
    close(state(&r, OWNER).energy, 30.);
    close(r.summon_axes[0].speed, 60.);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn ultimate_adds_three_hits_before_the_first_natural_turn() {
    let s = install(raw(Front, 1, 10.), build(BASE, 130.), 2);
    let r = play(&s, &[(0, Ultimate, None)]);
    close(r.elapsed_av, 10000. / 90.);
    close(state(&r, OWNER).energy, 5.);
    close(target_loss(&r, FOE), 20. + 6. * 6.6);
}

#[test]
fn technique_and_skill_and_ultimate_stop_at_ten_hits() {
    let mut b = build(BASE, 130.);
    b.technique = true;
    let s = install(raw(Front, 1, 180.), b, 3);
    let r = play(&s, &[(0, Ultimate, None), (0, Skill, None)]);
    close(target_loss(&r, FOE), 30. + 10. * 6.6);
    close(r.summon_axes[0].speed, 60.);
}

#[test]
fn splash_is_relative_to_each_random_hit_and_first_rank_adds_a_quarter() {
    for rank in [0, 1] {
        let mut b = build(BASE, 0.);
        b.eidolons = rank;
        let s = install(raw(Front, 2, 10.), b, 1);
        let mut patterns = std::collections::BTreeSet::new();
        for seed in 0..32 {
            let r = simulate(&s, seed).unwrap();
            let first = target_loss(&r, FOE);
            let second = target_loss(&r, UnitId(3));
            close(first + second, 3. * 6.6 * (1.25 + 0.25 * f64::from(rank)));
            patterns.insert((first * 100.).round() as i64);
        }
        assert!(patterns.len() >= 3);
    }
}

#[test]
fn fourth_rank_refunds_per_primary_hit_even_with_splash() {
    for n in [1, 3] {
        let mut b = build(BASE, 0.);
        b.eidolons = 4;
        let s = install(raw(Front, n, 10.), b, 1);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, OWNER).energy, 6.);
    }
}

#[test]
fn sixth_rank_vulnerability_starts_after_the_hit_and_ends_with_the_attack() {
    let mut b = build(BASE, 0.);
    b.eidolons = 6;
    let s = install(raw(Front, 1, 10.), b, 2);
    let r = simulate(&s, 42).unwrap();
    close(target_loss(&r, FOE), 2. * 7.26 * (1. + 1.12 + 1.24));
}

#[test]
fn trace_needs_six_hits_for_the_crit_damage_bonus() {
    for (technique, hits) in [(false, 3.), (true, 6.)] {
        let mut b = build(BASE, 0.);
        b.technique = technique;
        b.traces.b1 = true;
        let mut s = raw(Front, 1, 10.);
        s.allies[0].stats.crit_rate = 1.;
        let r = simulate(&install(s, b, 1), 42).unwrap();
        close(
            target_loss(&r, FOE),
            hits * 6.6 * if technique { 2.25 } else { 2. },
        );
    }
}

#[test]
fn defeated_owner_removes_the_lord() {
    let mut s = raw(Front, 1, 10.);
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("fatal", vec![damage(2000., Target::AllEnemies)])];
    let r = simulate(&install(s, build(BASE, 0.), 1), 42).unwrap();
    assert!(!r.summon_axes[0].present);
}

#[test]
fn s2_lord_opens_at_star_speed_refunds_one_point_and_advances_its_owner() {
    for row in [Front, Back] {
        for stars in 1..=4 {
            let mut b = build(S2, 0.);
            b.stars = stars;
            let i = usize::from(stars - 1);
            let s = install(raw(row, 1, 10.), b, 1);
            let r = simulate(&s, 42).unwrap();
            let speed = [120., 180., 240., 300.][i];
            close(r.elapsed_av, 10000. / speed);
            close(r.summon_axes[0].speed, speed);
            close(
                state(&r, OWNER).remaining_distance,
                5000. - state(&r, OWNER).speed * r.elapsed_av,
            );
            assert_eq!(r.ally_skill_points, 4);
        }
    }
}

#[test]
fn s2_skill_and_passive_both_add_hits_while_the_back_skill_is_free() {
    for row in [Front, Back] {
        let s = install(raw(row, 1, 400.), build(S2, 0.), 1);
        let r = simulate(&s, 42).unwrap();
        close(r.summon_axes[0].speed, 120. + 4. * 20.);
        assert_eq!(r.ally_skill_points, if row == Front { 2 } else { 3 });
        close(state(&r, OWNER).energy, 30.);
    }
}

#[test]
fn s2_ultimate_adds_six_hits_in_both_rows() {
    for row in [Front, Back] {
        let s = install(raw(row, 1, 10.), build(S2, 130.), 1);
        let r = simulate(&s, 42).unwrap();
        close(r.summon_axes[0].speed, 120. + 6. * 20.);
        close(state(&r, OWNER).energy, 5.);
    }
}

#[test]
fn ex_rank_is_independent_of_normal_eidolons_in_s2() {
    for rank in [0, 6] {
        for extra in [false, true] {
            let mut b = build(S2, 0.);
            b.eidolons = rank;
            b.ex_rank = extra;
            let s = install(raw(Front, 1, 400.), b, 1);
            let r = play(&s, &[(0, Skill, None)]);
            close(r.summon_axes[0].speed, if extra { 320. } else { 200. });
        }
    }
}

#[test]
fn fixed_seed_runs_replay_all_star_and_eidolon_combinations() {
    for (id, row, max) in [(BASE, Front, 1), (S2, Front, 4), (S2, Back, 4)] {
        for stars in 1..=max {
            for rank in 0..=6 {
                for ex in [false, true] {
                    if ex && id == BASE {
                        continue;
                    }
                    let mut b = CharacterBuild::new(OWNER, id);
                    b.stars = stars;
                    b.eidolons = rank;
                    b.ex_rank = ex;
                    let s = install(raw(row, 3, 100.), b, 16);
                    let r = simulate(&s, 42).unwrap();
                    assert!(target_loss(&r, FOE) > 0.);
                    #[cfg(feature = "diagnostics")]
                    {
                        let restored: Scenario =
                            serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
                        assert_eq!(
                            serde_json::to_value(r).unwrap(),
                            serde_json::to_value(simulate(&restored, 42).unwrap()).unwrap()
                        );
                    }
                }
            }
        }
    }
}

fn mixed(
    roles: &[(u32, BattleRow)],
    reverse: bool,
    stale: bool,
    members: Option<usize>,
) -> Scenario {
    let mut s = super::elation_scene(
        roles
            .iter()
            .enumerate()
            .map(|(i, &(_, row))| (unit(UnitId(i), 100. + i as f64), row))
            .collect(),
        3,
        false,
    );
    add_elements(
        &mut s,
        &[Element::Wind, Element::Ice, Element::Thunder, Element::Fire],
    );
    for f in &mut s.waves[0] {
        f.initial_hp = 1e9;
        f.stats.max_hp = 1e9;
        f.stats.speed = 80.;
        f.actions = vec![action("sweep", vec![damage(5., Target::AllEnemies)])];
    }
    let mut builds: Vec<_> = roles
        .iter()
        .enumerate()
        .map(|(i, &(id, _))| CharacterBuild::new(UnitId(i), id))
        .collect();
    if reverse {
        builds.reverse();
    }
    let mut team = if roles.iter().any(|&(id, _)| id == 150502) {
        super::elation_team(120.)
    } else {
        TeamBuild::default()
    };
    team.level_base_attack = 100.;
    if stale {
        s.mechanics.trait_status.push(LineupTrait {
            id: Some(200602),
            members: 7,
            active_threshold: 6,
        });
    }
    if let Some(n) = members {
        team.trait_status.push(LineupTrait {
            id: Some(200602),
            members: n,
            active_threshold: n as _,
        });
    }
    let traits = team.trait_status.clone();
    s.install_lineup_with_fixed_allies(&builds, team).unwrap();
    assert_eq!(s.mechanics.trait_status, traits);
    s.max_actions = 45;
    s
}

#[test]
fn fiftieth_character_replays_front_and_back_mixes_with_reversed_registration_and_stale_traits() {
    for roles in [
        [
            (150502, Front),
            (151202, Front),
            (100402, Front),
            (111202, Front),
            (120402, Back),
        ],
        [
            (150502, Back),
            (151202, Back),
            (100402, Back),
            (111202, Back),
            (120402, Front),
        ],
        [
            (130802, Front),
            (141502, Front),
            (120402, Front),
            (131302, Front),
            (111202, Back),
        ],
        [
            (131002, Front),
            (140102, Front),
            (140402, Back),
            (141002, Back),
            (120402, Front),
        ],
    ] {
        for members in [None, Some(0), Some(2)] {
            let clean = mixed(&roles, false, false, members);
            let reversed = mixed(&roles, true, false, members);
            let dirty = mixed(&roles, false, true, members);
            for seed in [1, 42, 123] {
                let r = simulate(&clean, seed).unwrap();
                assert_eq!(r.actions, 45);
                assert!(state(&r, UnitId(5)).hp < 1e9);
                for s in [&reversed, &dirty] {
                    assert_eq!(
                        format!("{r:?}"),
                        format!("{:?}", simulate(s, seed).unwrap())
                    );
                }
            }
        }
    }
}

#[test]
fn only_front_s2_resists_control_and_keeps_the_lords_turn() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        let mut s = raw(row, 1, 5.);
        let stun = timed_status(
            &mut s,
            "stun",
            StatusKind::Control,
            2,
            &[battle_core::modifiers::Property::Restrict(
                Permission::Action,
            )],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics.register_trigger_at(
            100,
            Trigger::new(OWNER, BattleEvent::BattleStart, vec![stun]),
        );
        s.max_av = 180.;
        let r = simulate(&install(s, build(id, 0.), 1), 42).unwrap();
        assert_eq!(target_loss(&r, FOE) > 0., id == S2 && row == Front);
    }
}

#[test]
fn s2_resumes_only_unused_hits_in_the_next_wave() {
    for row in [Front, Back] {
        let mut s = raw(row, 1, 5.);
        let mut wave = s.waves[0].clone();
        wave[0].id = UnitId(3);
        let profile = s.mechanics.element_profiles[&FOE].clone();
        s.mechanics.element_profiles.insert(UnitId(3), profile);
        s.waves[0][0].initial_hp = 1.;
        s.waves.push(wave);
        let r = simulate(&install(s, build(S2, 0.), 2), 42).unwrap();
        close(r.elapsed_av, 10000. / 120.);
        close(
            target_loss(&r, UnitId(3)),
            2. * 20. * if row == Front { 1.2 } else { 2. },
        );
        assert_eq!(r.ally_skill_points, if row == Front { 5 } else { 4 });
    }
}

#[test]
fn summon_trait_counts_numbys_turn_but_not_topaz_using_her_skill() {
    for active in [false, true] {
        for cast in [false, true] {
            let mut s = raw(Front, 1, 5.);
            add_elements(&mut s, &[Element::Fire]);
            s.mechanics.currency_wars[1].row = Back;
            s.allies[1].stats.speed = if cast { 400. } else { 5. };
            let mut team = TeamBuild::default();
            if active {
                team.trait_status.push(LineupTrait {
                    id: Some(200602),
                    members: 2,
                    active_threshold: 2,
                });
            }
            let mut topaz = build_at(PEER, 111202, Some(0.));
            topaz.stars = 2;
            s.install_lineup(&[build(S2, 0.), topaz], team).unwrap();
            let r = simulate(&s, 42).unwrap();
            let lord = r.summon_axes.iter().find(|a| a.owner == OWNER).unwrap();
            close(lord.speed, if active && !cast { 140. } else { 120. });
        }
    }
}

#[test]
fn base_ex_rank_enhances_the_skill_without_requiring_six_eidolons() {
    let mut b = build(BASE, 0.);
    b.ex_rank = true;
    let r = play(&install(raw(Front, 1, 400.), b, 1), &[(0, Skill, None)]);
    close(r.summon_axes[0].speed, 140.);
    close(target_loss(&r, FOE), 34.);
}

#[test]
fn s2_resumes_unused_hits_on_each_queue_refill() {
    for row in [Front, Back] {
        for count in [2, 3] {
            let mut s = raw(row, count, 5.);
            s.mechanics.queue_capacity = Some(1);
            s.max_av = 100.;
            for foe in &mut s.waves[0][..count - 1] {
                foe.initial_hp = 1.;
            }
            let r = simulate(&install(s, build(S2, 0.), count as u32), 42).unwrap();
            close(
                target_loss(&r, UnitId(count + 1)),
                (4 - count) as f64 * 20. * if row == Front { 1.2 } else { 2. },
            );
            close(r.elapsed_av, 10000. / 120.);
            assert_eq!(r.ally_skill_points, if row == Front { 5 } else { 4 });
        }
    }
}

#[test]
fn s2_resumes_once_per_batch_when_two_enemies_arrive_together() {
    for row in [Front, Back] {
        let mut s = raw(row, 4, 5.);
        s.mechanics.queue_capacity = Some(2);
        s.max_av = 100.;
        for foe in &mut s.waves[0][..2] {
            foe.initial_hp = 1.;
        }
        // 前台两次拉条会使景元立即行动。后台保留额外窗口以捕获重复入队。
        let limit = if row == Front { 2 } else { 4 };
        let r = simulate(&install(s, build(S2, 0.), limit), 42).unwrap();
        let loss = target_loss(&r, UnitId(4)) + target_loss(&r, UnitId(5));
        close(loss, 2. * 1.5 * 20. * if row == Front { 1.2 } else { 2. });
        assert_eq!(r.actions, 2);
        assert_eq!(r.ally_skill_points, if row == Front { 5 } else { 4 });
    }
}

#[test]
fn another_refill_before_the_lord_resumes_does_not_queue_a_fresh_attack() {
    for count in [3, 4] {
        let mut s = raw(Back, count, 5.);
        s.mechanics.queue_capacity = Some(1);
        s.max_av = 100.;
        for foe in &mut s.waves[0][..count - 1] {
            foe.initial_hp = 1.;
        }
        let mut arrival = Trigger::new(
            PEER,
            BattleEvent::EnemyReinforced,
            vec![damage(1000., Target::AllEnemies)],
        );
        arrival.uses = (count - 2) as u32;
        s.mechanics.triggers.push(arrival);
        let r = simulate(&install(s, build(S2, 0.), 5), 42).unwrap();
        close(target_loss(&r, UnitId(count + 1)), 80.);
        assert_eq!(r.actions, 2);
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn skill_priority_precedes_count_score_but_respects_reserve() {
    for id in [BASE, S2] {
        for (priority, reserve, left) in [(true, false, 0), (false, false, 2), (true, true, 2)] {
            let mut s = raw(Front, 1, 400.);
            s.ally_skill_points.initial = 1;
            s.waves[0][0].initial_hp = 0.1 * s.waves[0][0].stats.max_hp;
            if reserve {
                s.mechanics
                    .auto_profiles
                    .entry(PEER)
                    .or_default()
                    .tags
                    .insert(AutoTag::AlwaysNeedsPoint);
            }
            let mut s = install(s, build(id, 0.), 1);
            if !priority {
                s.mechanics
                    .auto_profiles
                    .get_mut(&OWNER)
                    .unwrap()
                    .tags
                    .remove(&AutoTag::PreferSkill);
            }
            assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, left);
        }
    }
}
