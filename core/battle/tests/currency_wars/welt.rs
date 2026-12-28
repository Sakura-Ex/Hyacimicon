//! 048 瓦尔特。攻击力 10、零暴击，用确定命中或抵抗分开测直接伤害和减速附伤。
use super::{add_elements, build_at, play, quantum_scene, target_loss};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*, modifiers::Property};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const OWNER: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);
const SECOND: UnitId = UnitId(3);
const BASE: u32 = 1004;
const S2: u32 = 100402;

fn build(id: u32, energy: f64) -> CharacterBuild {
    build_at(OWNER, id, Some(energy))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(vec![(unit(OWNER, 100.), row), (unit(ALLY, 1.), Front)], n);
    add_elements(&mut s, &[Element::Imaginary]);
    s.ally_skill_points.initial = 3;
    for u in s.allies.iter().chain(s.waves[0].iter()) {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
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
fn odds(s: &mut Scenario, hit: bool) {
    let (prop, target) = if hit {
        (Property::EffectHit, Target::AllAllies)
    } else {
        (Property::EffectRes, Target::AllEnemies)
    };
    let effect = timed_status(s, "odds", StatusKind::Buff, 5, &[prop], None, target).unwrap();
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![effect]));
}

#[test]
fn basic_hits_only_the_selected_enemy_and_restores_one_point() {
    let s = install(raw(Front, 2), build(BASE, 0.));
    let r = play(&s, &[(0, Basic, Some(SECOND))]);
    close(target_loss(&r, FOE), 0.);
    close(target_loss(&r, SECOND), 10.);
    close(state(&r, OWNER).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}

#[test]
fn resisted_skill_keeps_the_selected_hit_four_bounces_and_one_six_energy_gain_per_segment() {
    for n in [1, 3] {
        let mut s = install(raw(Front, n), build(BASE, 0.));
        odds(&mut s, false);
        let r = play(&s, &[(0, Skill, None)]);
        let total: f64 = (2..2 + n).map(|i| target_loss(&r, UnitId(i))).sum();
        close(total, 7.2 * 5.);
        close(state(&r, OWNER).energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
        for i in 2..2 + n {
            close(state(&r, UnitId(i)).speed, 1.);
        }
    }
}

#[test]
fn one_enemy_can_be_slowed_repeatedly_without_stacking_the_speed_penalty() {
    let mut s = install(raw(Front, 1), build(BASE, 0.));
    odds(&mut s, true);
    let r = play(&s, &[(0, Skill, None)]);
    close(state(&r, FOE).speed, 0.9);
    close(state(&r, OWNER).energy, 30.);
    close(target_loss(&r, FOE), 86.);
}

#[test]
fn ultimate_applies_weightlessness_only_after_its_own_attack() {
    let s = install(raw(Front, 2), build(BASE, 120.));
    let r = play(&s, &[(0, Ultimate, None)]);
    for id in [FOE, SECOND] {
        close(state(&r, id).remaining_distance, 11200.);
        close(state(&r, id).speed, 0.85);
        close(target_loss(&r, id), 15.);
    }
    close(state(&r, OWNER).energy, 5.);
}

#[test]
fn followup_groups_delay_each_weightless_enemy_at_most_eight_times() {
    for (groups, turns) in [(1, 1), (8, 1), (9, 1), (1, 9)] {
        let mut s = raw(Front, 2);
        s.allies[1].stats.speed = 2000.;
        let group = vec![
            damage(1., Target::AllEnemies),
            damage(1., Target::AllEnemies),
            Effect::AttackFinish,
        ];
        s.allies[1].actions = vec![action(
            "multi",
            (0..groups).flat_map(|_| group.clone()).collect(),
        )];
        let mut s = install(s, build(BASE, 120.));
        s.max_actions = 1 + turns;
        let r = simulate(&s, 42).unwrap();
        for id in [FOE, SECOND] {
            close(
                state(&r, id).remaining_distance,
                11200. - 0.85 * 5. * turns as f64 + 400. * (groups * turns).min(8) as f64,
            );
        }
    }
}

#[test]
fn technique_delays_all_targets_before_the_first_normal_turn() {
    let mut b = build(BASE, 0.);
    b.technique = true;
    let s = install(raw(Front, 2), b);
    let r = play(&s, &[(0, Basic, Some(FOE))]);
    close(
        state(&r, SECOND).remaining_distance,
        12000. - 0.9 * r.elapsed_av,
    );
    close(state(&r, SECOND).speed, 0.9);
}

#[test]
fn s2_stars_keep_front_and_back_skill_costs_and_scaling_separate() {
    for row in [Front, Back] {
        for stars in 1..=4 {
            let mut b = build(S2, 0.);
            b.stars = stars;
            let mut s = install(raw(row, 1), b);
            odds(&mut s, false);
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.ally_skill_points, if row == Front { 2 } else { 3 });
            let i = usize::from(stars - 1);
            let panel = 10. * 2.5 * [1., 1.6, 2.2, 2.8][i];
            let skill = [1., 1.25, 1.8, 2.8][i];
            close(
                target_loss(&r, FOE),
                panel * skill * if row == Front { 0.72 * 5. } else { 5. + 1.2 },
            );
            close(state(&r, OWNER).energy, 30.);
            close(
                r.elapsed_av,
                100. / if row == Front {
                    1.
                } else {
                    [1.6, 2., 2.4, 2.8][i]
                },
            );
        }
    }
}

#[test]
fn automatic_forms_and_diagnostic_roundtrips_cover_all_stars_and_ranks() {
    for (id, row, max) in [(BASE, Front, 1), (S2, Front, 4), (S2, Back, 4)] {
        for stars in 1..=max {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new(OWNER, id);
                b.stars = stars;
                b.eidolons = rank;
                let mut s = raw(row, 3);
                s.allies[1].stats.speed = 91.;
                s.allies[1].actions = vec![action("peer", vec![damage(1., Target::AllEnemies)])];
                let mut s = install(s, b);
                s.max_actions = 18;
                let r = simulate(&s, 42).unwrap();
                assert!(target_loss(&r, FOE) > 0.);
                #[cfg(feature = "diagnostics")]
                {
                    let restored: Scenario =
                        serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
                    let replay = simulate(&restored, 42).unwrap();
                    assert_eq!(
                        serde_json::to_value(r).unwrap(),
                        serde_json::to_value(replay).unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn first_eidolon_triggers_once_and_second_refunds_per_slowed_hit() {
    for rank in 0..=2 {
        let mut b = build(BASE, 120.);
        b.eidolons = rank;
        let mut s = install(raw(Front, 1), b);
        odds(&mut s, true);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(FOE))]);
        close(
            target_loss(&r, FOE),
            15. + 86. + if rank >= 1 { 0.4 * 15. } else { 0. },
        );
        close(
            state(&r, OWNER).energy,
            35. + if rank == 2 { 5. * 3. } else { 0. },
        );
    }
}

#[test]
fn opening_energy_and_bonus_skill_hit_apply_once() {
    let mut b = build(BASE, 0.);
    b.traces.b1 = true;
    b.traces.b2 = true;
    let mut s = install(raw(Front, 1), b);
    odds(&mut s, false);
    let r = play(&s, &[(0, Skill, Some(FOE))]);
    close(target_loss(&r, FOE), 7.2 * (5. + 1.2));
    close(state(&r, OWNER).energy, 60.);
}

#[test]
fn back_second_eidolon_refunds_once_even_with_multiple_enemies() {
    let mut b = build(S2, 0.);
    b.eidolons = 2;
    let mut s = install(raw(Back, 3), b);
    odds(&mut s, true);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, OWNER).energy, 42.);
}

#[test]
fn technique_slow_spreads_only_the_s2_talent_to_the_other_enemy() {
    for (id, attack, other) in [(BASE, 10., 0.), (S2, 25., 25.)] {
        let mut b = build(id, 0.);
        b.technique = true;
        let mut s = raw(Front, 2);
        s.mechanics.base_speed.clear();
        let s = install(s, b);
        let r = play(&s, &[(0, Basic, Some(FOE))]);
        close(target_loss(&r, FOE), 2. * attack);
        close(target_loss(&r, SECOND), other);
    }
}

#[test]
fn resisted_imprisonment_preserves_weightlessness_without_its_initial_delay() {
    let mut s = install(raw(Front, 1), build(BASE, 120.));
    odds(&mut s, false);
    let r = play(&s, &[(0, Ultimate, None)]);
    close(state(&r, FOE).remaining_distance, 10000.);
    close(state(&r, FOE).speed, 0.95);
}

#[test]
fn fourth_eidolon_increases_damage_only_after_weightlessness() {
    let mut losses = Vec::new();
    for rank in [3, 4] {
        let mut b = build(BASE, 120.);
        b.eidolons = rank;
        let mut s = install(raw(Front, 1), b);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Basic, Some(FOE))]);
        losses.push(target_loss(&r, FOE) - 15.);
    }
    close(losses[1], losses[0] * 1.3);
}

#[test]
fn sixth_eidolon_adds_crit_damage_only_to_direct_skill_and_ultimate_hits_on_slowed_targets() {
    for (kind, ratio) in [(Basic, 0.), (Skill, 5. * 0.792), (Ultimate, 1.62)] {
        let mut losses = Vec::new();
        for rank in [5, 6] {
            let mut b = build(BASE, 120.);
            b.technique = true;
            b.eidolons = rank;
            let mut s = raw(Front, 1);
            s.allies[0].stats.crit_rate = 1.;
            let s = install(s, b);
            let r = play(&s, &[(0, kind, (kind != Ultimate).then_some(FOE))]);
            losses.push(target_loss(&r, FOE));
        }
        close(losses[1] - losses[0], 10. * ratio * 0.6);
    }
}

#[test]
fn dpt_weight_changes_the_one_point_decision_for_both_front_forms() {
    for id in [BASE, S2] {
        for (ratio, expected) in [(0., 2), (1., 0)] {
            let mut s = raw(Front, 1);
            s.ally_skill_points.initial = 1;
            s.waves[0][0].initial_hp = s.waves[0][0].stats.max_hp * 0.6;
            s.mechanics.enemy_dpt_ratio.insert(FOE, ratio);
            let s = install(s, build(id, 0.));
            assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, expected);
        }
    }
}
