//! 049 托帕&账账。攻击力 10，账账速度 80，固定敌人血量并关闭暴击与幸运一击。
use super::{add_elements, build_at, play, quantum_scene, target_loss};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const TOPAZ: UnitId = UnitId(0);
const PEER: UnitId = UnitId(1);
const FIRST: UnitId = UnitId(2);
const MID: UnitId = UnitId(3);
const LAST: UnitId = UnitId(4);
const BASE: u32 = 1112;
const S2: u32 = 111202;

fn raw(row: BattleRow, enemies: usize, speed: f64) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(TOPAZ, speed), row), (unit(PEER, 1.), Front)],
        enemies,
    );
    add_elements(&mut s, &[Element::Fire]);
    s.ally_skill_points.initial = 3;
    s
}

fn install(mut s: Scenario, b: CharacterBuild, actions: u32) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.max_actions = actions;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}

fn build(id: u32, energy: f64) -> CharacterBuild {
    build_at(TOPAZ, id, Some(energy))
}

#[test]
fn basic_needs_the_first_trace_to_count_as_a_follow_up() {
    for enabled in [false, true] {
        let mut b = build(BASE, 0.);
        b.traces.b1 = enabled;
        let s = install(raw(Front, 1, 400.), b, 1);
        let r = play(&s, &[(0, Basic, Some(FIRST))]);
        close(target_loss(&r, FIRST), if enabled { 15. } else { 10. });
        close(
            r.summon_axes[0].remaining_distance,
            if enabled { 3000. } else { 8000. },
        );
        close(state(&r, TOPAZ).energy, 20.);
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn skill_moves_the_mark_before_damage_and_advances_once_for_all_hits() {
    let s = install(raw(Front, 3, 400.), build(BASE, 0.), 1);
    for target in [FIRST, MID, LAST] {
        let r = play(&s, &[(0, Skill, Some(target))]);
        for id in [FIRST, MID, LAST] {
            close(target_loss(&r, id), if target == id { 22.5 } else { 0. });
        }
        close(state(&r, TOPAZ).energy, 30.);
        close(r.summon_axes[0].remaining_distance, 3000.);
        assert_eq!(r.ally_skill_points, 2);
    }
}

#[test]
fn numby_turn_cannot_advance_itself_and_technique_refunds_once() {
    for actions in [1, 2] {
        let mut b = build(BASE, 0.);
        b.technique = true;
        let s = install(raw(Front, 1, 10.), b, actions);
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 125. * f64::from(actions));
        close(target_loss(&r, FIRST), 22.5 * f64::from(actions));
        close(state(&r, TOPAZ).energy, 60.);
        assert_eq!(r.ally_skill_points, 3);
        assert_eq!(r.summon_axes[0].owner, TOPAZ);
    }
}

#[test]
fn enhanced_skill_advances_as_both_skill_and_follow_up_and_spends_one_charge() {
    let mut b = build(BASE, 130.);
    b.traces.b3 = true;
    let s = install(raw(Front, 1, 400.), b, 3);
    let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(FIRST))]);
    close(r.elapsed_av, 25.);
    close(target_loss(&r, FIRST), 2. * 30. * 1.5);
    close(state(&r, TOPAZ).energy, 5. + 30. + 2. * 10.);
    close(state(&r, TOPAZ).dynamic_values[&"topaz.charges".into()], 0.);
    let mut continued = s;
    continued.max_actions = 4;
    let r = play(
        &continued,
        &[
            (0, Ultimate, None),
            (0, Skill, Some(FIRST)),
            (0, Basic, Some(FIRST)),
        ],
    );
    close(r.elapsed_av, 50.);
    close(r.summon_axes[0].remaining_distance, 8000.);
}

#[test]
fn second_eidolon_refunds_energy_on_numby_turns() {
    for rank in [0, 1, 2] {
        let mut b = build(BASE, 0.);
        b.eidolons = rank;
        let s = install(raw(Front, 1, 10.), b, 2);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, TOPAZ).energy, if rank == 2 { 10. } else { 0. });
    }
}

#[test]
fn numby_leaves_when_topaz_falls() {
    let mut s = raw(Front, 1, 10.);
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("fatal", vec![damage(2000., Target::AllEnemies)])];
    let r = simulate(&install(s, build(BASE, 0.), 1), 42).unwrap();
    assert!(!r.summon_axes[0].present);
    close(target_loss(&r, FIRST), 0.);
}

#[test]
fn s2_back_has_independent_summon_speed_and_free_blast_skill() {
    for stars in 1..=4 {
        let i = usize::from(stars - 1);
        let mut b = build(S2, 0.);
        b.stars = stars;
        let s = install(raw(Back, 2, 400.), b, 1);
        let r = simulate(&s, 42).unwrap();
        close(r.summon_axes[0].speed, [120., 180., 240., 300.][i]);
        close(r.elapsed_av, 25. / [1.6, 2., 2.4, 2.8][i]);
        assert_eq!(r.ally_skill_points, 3);
        assert!(target_loss(&r, FIRST) > 0. && target_loss(&r, MID) > 0.);
    }
}

#[test]
fn front_enhancement_splashes_only_to_neighbours() {
    for stars in 1..=4 {
        let mut b = build(S2, 130.);
        b.stars = stars;
        let s = install(raw(Front, 3, 400.), b, 2);
        let r = play(&s, &[(0, Ultimate, None), (0, Skill, Some(FIRST))]);
        let i = usize::from(stars - 1);
        close(r.summon_axes[0].speed, 80.);
        close(target_loss(&r, LAST), 0.);
        close(
            target_loss(&r, FIRST) / target_loss(&r, MID),
            8. * (1.5 + [0.2, 0.3, 0.4, 0.5][i]),
        );
    }
}

#[test]
fn seeded_auto_and_replay_cover_each_rank_and_both_rows() {
    for (id, row, max) in [(BASE, Front, 1), (S2, Front, 4), (S2, Back, 4)] {
        for stars in 1..=max {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new(TOPAZ, id);
                b.stars = stars;
                b.eidolons = rank;
                let s = install(raw(row, 3, 100.), b, 18);
                let r = simulate(&s, 42).unwrap();
                assert!([FIRST, MID, LAST]
                    .iter()
                    .any(|&id| target_loss(&r, id) > 0.));
                #[cfg(feature = "diagnostics")]
                {
                    let copy: Scenario =
                        serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
                    let again = simulate(&copy, 42).unwrap();
                    assert_eq!(
                        serde_json::to_value(r).unwrap(),
                        serde_json::to_value(again).unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn an_ally_follow_up_advances_numby_once_even_if_the_marked_target_dies() {
    for lethal in [false, true] {
        let mut s = raw(Front, 1, 10.);
        s.allies[1].stats.speed = 400.;
        let mut extra = action("peer.extra", vec![damage(1., Target::AllEnemies); 3]);
        extra.kind = ActionKind::FollowUp;
        s.allies[1].actions = vec![
            action(
                "peer.trigger",
                vec![Effect::Request {
                    kind: RequestKind::FollowUp,
                    action: Some("peer.extra".into()),
                    target: Target::SelfUnit,
                }],
            ),
            extra,
        ];
        if lethal {
            s.waves[0][0].initial_hp = 4.;
        }
        let r = simulate(&install(s, build(BASE, 0.), 2), 42).unwrap();
        close(r.summon_axes[0].remaining_distance, 3000.);
        assert_eq!(state(&r, FIRST).alive, !lethal);
    }
}

#[test]
fn a_new_debtor_is_selected_after_the_marked_enemy_dies() {
    let mut s = raw(Front, 2, 100.);
    s.waves[0][0].initial_hp = 1.;
    let s = install(s, build(BASE, 0.), 2);
    let r = play(&s, &[(0, Skill, Some(FIRST))]);
    assert!(!state(&r, FIRST).alive);
    close(target_loss(&r, MID), 22.5);
}

#[test]
fn numby_and_topaz_skill_both_feed_aventurine_without_double_counting() {
    for reverse in [false, true] {
        let mut s = raw(Front, 1, 100.);
        s.mechanics.currency_wars.clear();
        add_elements(&mut s, &[Element::Imaginary]);
        let mut av = build_at(PEER, 1304, Some(0.));
        av.traces.b2 = true;
        av.traces.b3 = true;
        s.allies[1].stats.defense = 1000.;
        s.mechanics.base_defense.insert(PEER, 1000.);
        let mut team = [build(BASE, 0.), av];
        if reverse {
            team.reverse();
        }
        s.install_lineup_with_fixed_allies(&team, TeamBuild::default())
            .unwrap();
        s.max_actions = 2;
        let r = play(&s, &[(0, Skill, Some(FIRST))]);
        close(
            state(&r, PEER).dynamic_values[&"aventurine.points".into()],
            2.,
        );
        close(target_loss(&r, FIRST), 45.);
    }
}

#[test]
fn enforced_stacks_per_attack_and_resets_when_the_mark_moves() {
    let mut b = build(BASE, 0.);
    b.eidolons = 1;
    let s = install(raw(Front, 2, 400.), b, 2);
    for next in [FIRST, MID] {
        let r = play(&s, &[(0, Skill, Some(FIRST)), (0, Skill, Some(next))]);
        for id in [FIRST, MID] {
            let stack = |key| {
                state(&r, id)
                    .modifiers
                    .iter()
                    .find(|m| m.id == key)
                    .map_or(0, |m| m.stacks)
            };
            assert_eq!(stack("topaz.debt"), u32::from(next == id));
            assert_eq!(
                stack("topaz.enforced"),
                if next != id {
                    0
                } else if next == FIRST {
                    2
                } else {
                    1
                }
            );
        }
    }
}

#[test]
fn fire_weakness_bonus_depends_on_target_not_damage_element_alone() {
    let mut b = build(BASE, 0.);
    b.traces.b2 = true;
    let mut s = raw(Front, 2, 400.);
    s.mechanics
        .natural_weaknesses
        .insert(MID, vec![Element::Fire]);
    let s = install(s, b, 1);
    for (id, ratio) in [(FIRST, 1.), (MID, 1.15)] {
        let r = play(&s, &[(0, Basic, Some(id))]);
        close(target_loss(&r, id), 10. * ratio);
    }
}

#[test]
fn sixth_eidolon_adds_exactly_one_charge() {
    for rank in [5, 6] {
        let mut b = build(BASE, 130.);
        b.eidolons = rank;
        let s = install(raw(Front, 1, 400.), b, 1);
        let r = play(&s, &[(0, Ultimate, None)]);
        close(
            state(&r, TOPAZ).dynamic_values[&"topaz.charges".into()],
            if rank == 6 { 3. } else { 2. },
        );
    }
}

#[test]
fn fourth_eidolon_advances_topaz_when_numby_takes_a_turn() {
    for rank in [3, 4] {
        let mut b = build(BASE, 0.);
        b.eidolons = rank;
        let s = install(raw(Front, 1, 10.), b, 1);
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, TOPAZ).remaining_distance,
            10000. - 125. * 10. - if rank == 4 { 2000. } else { 0. },
        );
    }
}

#[test]
fn back_second_eidolon_increases_numby_speed_without_accelerating_topaz() {
    for rank in [1, 2] {
        let mut b = build(S2, 0.);
        b.eidolons = rank;
        let s = install(raw(Back, 1, 10.), b, 1);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, TOPAZ).speed, 16.);
        close(r.elapsed_av, 10000. / if rank == 2 { 144. } else { 120. });
    }
}

#[test]
fn first_eidolon_applies_crit_damage_once_per_attack_before_its_first_hit() {
    let mut s = raw(Front, 1, 400.);
    s.allies[0].stats.crit_rate = 1.;
    let mut b = build(BASE, 0.);
    b.eidolons = 1;
    let s = install(s, b, 2);
    let r = play(&s, &[(0, Skill, Some(FIRST)), (0, Skill, Some(FIRST))]);
    close(target_loss(&r, FIRST), 22.5 * (2.25 + 2.5));
}

#[test]
fn s2_back_skill_and_numby_use_the_same_star_table_for_both_targets() {
    for stars in 1..=4 {
        let i = usize::from(stars - 1);
        let attack = 25. * [1., 1.8, 2.8, 4.][i];
        for speed in [10., 400.] {
            let mut b = build(S2, 0.);
            b.stars = stars;
            let s = install(raw(Back, 2, speed), b, 1);
            let r = simulate(&s, 42).unwrap();
            let a = target_loss(&r, FIRST);
            let b = target_loss(&r, MID);
            close(
                a.max(b),
                attack * [2.4, 3., 4.32, 6.72][i] * (1.5 + [0.2, 0.3, 0.4, 0.5][i]),
            );
            close(a.min(b), attack * [1.6, 2., 2.88, 4.48][i]);
        }
    }
}

#[test]
fn fire_weakness_and_debt_are_independent_when_the_enemy_is_not_marked() {
    let mut b = build(BASE, 0.);
    b.traces.b1 = true;
    b.traces.b2 = true;
    let mut s = raw(Front, 2, 400.);
    s.mechanics
        .natural_weaknesses
        .insert(MID, vec![Element::Fire]);
    let s = install(s, b, 2);
    let r = play(&s, &[(0, Skill, Some(FIRST)), (0, Basic, Some(MID))]);
    close(target_loss(&r, FIRST), 22.5);
    close(target_loss(&r, MID), 11.5);
    close(r.summon_axes[0].remaining_distance, 1000.);
}

#[test]
fn an_untargetable_last_enemy_keeps_debt_until_a_replacement_exists() {
    let mut b = build(BASE, 0.);
    b.eidolons = 1;
    let mut s = raw(Front, 1, 400.);
    s.allies[1].stats.speed = 350.;
    let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::AllEnemies, None);
    s.mechanics.register_trigger(Trigger {
        subject: Some(TOPAZ.into()),
        ..Trigger::new(TOPAZ, BattleEvent::ActionEnd, vec![hide])
    });
    let r = play(
        &install(s, b, 2),
        &[(0, Skill, Some(FIRST)), (1, Basic, None)],
    );
    for name in ["topaz.debt", "topaz.enforced"] {
        assert!(state(&r, FIRST).modifiers.iter().any(|m| m.id == name));
    }
}

#[test]
fn automatic_points_and_enemy_health_are_compared_before_debt_bonus() {
    for id in [BASE, S2] {
        for (points, hp, left) in [(1, 1., 2), (2, 1., 1), (2, 0.1, 3), (3, 0.1, 2)] {
            let mut s = raw(Front, 1, 400.);
            s.ally_skill_points.initial = points;
            s.waves[0][0].initial_hp = hp * s.waves[0][0].stats.max_hp;
            let r = simulate(&install(s, build(id, 0.), 1), 42).unwrap();
            assert_eq!(r.ally_skill_points, left);
        }
    }
}
