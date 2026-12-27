//! 047 知更鸟·晴歌。1000 生命、100 速度，固定单个前台队友和两个无防风属性靶。
use super::{add_elements, build_at, next_decision, play, play_steps, quantum_scene, target_loss};
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const OWNER: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);
const BASE: u32 = 1512;
const S2: u32 = 151202;

fn build(id: u32) -> CharacterBuild {
    let mut b = build_at(OWNER, id, Some(0.));
    b.levels.memosprite_skill = 6;
    b.levels.memosprite_talent = 6;
    b
}
fn raw(row: BattleRow) -> Scenario {
    let mut s = quantum_scene(vec![(unit(OWNER, 100.), row), (unit(ALLY, 1.), Front)], 2);
    add_elements(&mut s, &[Element::Wind]);
    s.ally_skill_points.initial = 4;
    for u in &s.allies {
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
fn value(r: &BattleResult, k: &str) -> f64 {
    state(r, OWNER).dynamic_values[&k.into()]
}
fn mood(r: &BattleResult) -> f64 {
    value(r, "robin_sp.atmosphere")
}
fn members(r: &BattleResult) -> f64 {
    value(r, "robin_sp.members")
}
fn held(r: &BattleResult, id: UnitId, key: &str) -> bool {
    state(r, id).modifiers.iter().any(|m| m.id == key)
}

#[test]
fn first_skill_summons_one_band_and_basic_on_a_fork_keeps_it_absent() {
    for id in [BASE, S2] {
        let s = install(raw(Front), build(id));
        let mut fight = BattleSession::new(&s, 42).unwrap();
        let _ = next_decision(&mut fight);
        let fork = fight.fork().unwrap();
        let r = play_steps(&s, fork, &[(0, Skill, None)]);
        close(members(&r), 1.);
        close(mood(&r), 0.);
        close(state(&r, OWNER).energy, 50.);
        assert_eq!(r.ally_skill_points, 3);
        let band = state(&r, s.mechanics.memosprites[0].unit.id);
        close(band.max_hp, 700.);
        close(band.speed, 180.);
        let basic = play_steps(&s, fight, &[(0, Basic, Some(FOE))]);
        close(members(&basic), 0.);
        close(mood(&basic), 1.);
        close(state(&basic, OWNER).energy, 20.);
        assert_eq!(basic.ally_skill_points, 5);
        close(target_loss(&basic, UnitId(3)), 0.);
        if id == BASE {
            close(target_loss(&basic, FOE), 500.);
        }
    }
}

#[test]
fn repeat_skill_unlocks_musicians_without_repeating_summon_energy() {
    let mut s = install(raw(Front), build(BASE));
    for turns in [2, 3] {
        s.max_actions = turns;
        let r = play(&s, &vec![(0, Skill, None); turns as usize]);
        close(members(&r), turns as f64);
        close(state(&r, OWNER).energy, 20. + 30. * turns as f64);
        assert!(mood(&r) >= 6. * (turns - 1) as f64);
        assert_eq!(held(&r, OWNER, "robin_sp.fever"), turns == 3);
    }
}

#[test]
fn attacks_count_once_per_group_even_before_summoning() {
    for (rank, expected) in [(0, 1.), (2, 3.)] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let mut s = raw(Front);
        s.allies[1].stats.speed = 250.;
        s.allies[1].actions = vec![action("two", vec![damage(2., Target::AllEnemies); 2])];
        let r = simulate(&install(s, b), 42).unwrap();
        close(mood(&r), expected);
        close(members(&r), 0.);
    }
}

#[test]
fn guest_advances_and_charges_only_the_chosen_ally() {
    let mut b = build(BASE);
    b.initial_energy = Some(140.);
    let mut s = raw(Front);
    s.allies[1].actions = vec![action("strike", vec![damage(1., Target::AllEnemies)])];
    let mut s = install(s, b);
    let r = play(&s, &[(0, Ultimate, Some(ALLY))]);
    close(state(&r, ALLY).energy, 20.);
    close(state(&r, OWNER).energy, 5.);
    assert!(held(&r, ALLY, "robin_sp.guest"));
    close(state(&r, ALLY).remaining_distance, 0.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(mood(&r), 3.);
}

#[test]
fn back_ultimate_uses_star_ratio_without_spending_a_skill_point() {
    for stars in 1..=4 {
        let mut b = build(S2);
        b.stars = stars;
        b.initial_energy = Some(140.);
        let s = install(raw(Back), b);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, ALLY).energy, 10. + 5. * f64::from(stars));
        assert!(held(&r, ALLY, "robin_sp.guest"));
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn automatic_forms_replay_all_ranks_stars_and_rows() {
    for (id, row, count) in [(BASE, Front, 1), (S2, Front, 4), (S2, Back, 4)] {
        for stars in 1..=count {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new(OWNER, id);
                b.stars = stars;
                b.eidolons = rank;
                let mut s = raw(row);
                s.allies[1].stats.speed = 111.;
                s.allies[1].actions = vec![action("attack", vec![damage(1., Target::AllEnemies)])];
                let mut s = install(s, b);
                s.max_actions = 18;
                let r = simulate(&s, 42).unwrap();
                assert!(target_loss(&r, FOE) > 0.);
                assert!((0.0..=if rank >= 2 { 70. } else { 50. }).contains(&mood(&r)));
                #[cfg(feature = "diagnostics")]
                {
                    let restored: Scenario =
                        serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
                    let again = simulate(&restored, 42).unwrap();
                    assert_eq!(
                        serde_json::to_value(r).unwrap(),
                        serde_json::to_value(again).unwrap()
                    );
                }
            }
        }
    }
}

const SECOND: UnitId = UnitId(2);
fn choices(
    id: u32,
    row: BattleRow,
    weights: [f64; 2],
    caps: [f64; 2],
    energy: [f64; 2],
    speed: [f64; 2],
) -> Scenario {
    let mut b = build(id);
    b.initial_energy = Some(140.);
    let mut s = quantum_scene(
        vec![
            (unit(OWNER, 100.), row),
            (unit(ALLY, speed[0]), Front),
            (unit(SECOND, speed[1]), Front),
        ],
        1,
    );
    add_elements(&mut s, &[Element::Wind]);
    if id == BASE {
        s.mechanics.currency_wars.clear();
    }
    let mut team = TeamBuild::default();
    for (i, u) in [ALLY, SECOND].into_iter().enumerate() {
        s.allies[i + 1].max_energy = caps[i];
        s.allies[i + 1].initial_energy = energy[i];
        team.scores.insert(
            u,
            AllyScore {
                damage_carry: weights[i],
                carry_weight: weights[i],
                ..Default::default()
            },
        );
    }
    s.install_lineup_with_fixed_allies(&[b], team).unwrap();
    s
}
fn guest(s: &Scenario) -> UnitId {
    let r = simulate(s, 42).unwrap();
    let guests: Vec<_> = r
        .units
        .iter()
        .filter(|u| held(&r, u.id, "robin_sp.guest"))
        .map(|u| u.id)
        .collect();
    assert_eq!(guests.len(), 1);
    guests[0]
}
#[test]
fn automatic_charge_weighs_output_energy_and_delay_but_keeps_manual_choice() {
    let s = choices(BASE, Front, [5., 5.], [100.; 2], [100., 0.], [100.; 2]);
    assert_eq!(guest(&s), SECOND);
    let manual = play(&s, &[(0, Ultimate, Some(ALLY))]);
    assert!(held(&manual, ALLY, "robin_sp.guest"));
    assert_eq!(
        guest(&choices(
            BASE,
            Front,
            [100., 5.],
            [100.; 2],
            [100., 0.],
            [100.; 2]
        )),
        ALLY
    );
    assert_eq!(
        guest(&choices(
            BASE,
            Front,
            [5.; 2],
            [100.; 2],
            [0.; 2],
            [200., 80.]
        )),
        SECOND
    );
    assert_eq!(
        guest(&choices(
            BASE,
            Front,
            [100., 1.],
            [0., 100.],
            [0.; 2],
            [100.; 2]
        )),
        SECOND
    );
    assert_eq!(
        guest(&choices(
            BASE,
            Front,
            [5., 100.],
            [0.; 2],
            [0.; 2],
            [100.; 2]
        )),
        SECOND
    );
}
#[test]
fn s2_uses_relative_power_and_avoids_advancing_a_ready_target() {
    for row in [Front, Back] {
        for scale in [1., 100.] {
            let s = choices(
                S2,
                row,
                [scale, 9. * scale],
                [100.; 2],
                [0., 100.],
                [100.; 2],
            );
            assert_eq!(guest(&s), SECOND);
        }
        let mut s = choices(S2, row, [1., 99.], [100.; 2], [0.; 2], [100.; 2]);
        s.mechanics.inactive_turns.insert(SECOND);
        assert_eq!(guest(&s), ALLY);
    }
}
#[test]
fn guest_cannot_pull_another_ally_but_can_still_attack() {
    let mut b = build(BASE);
    b.initial_energy = Some(140.);
    let mut s = raw(Front);
    s.allies[1].actions = vec![action(
        "pull",
        vec![
            Effect::Advance {
                fraction: 1.,
                target: Target::AllAllies,
            },
            damage(1., Target::AllEnemies),
        ],
    )];
    let mut s = install(s, b);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, OWNER).remaining_distance, 10000.);
    close(mood(&r), 3.);
}
#[test]
fn technique_and_repeated_skill_enter_fever_then_the_countdown_releases_the_owner() {
    let mut b = build(BASE);
    b.technique = true;
    let mut s = install(raw(Front), b);
    s.max_actions = 2;
    let first = play(&s, &[(0, Skill, None); 2]);
    assert!(held(&first, OWNER, "robin_sp.fever"));
    close(members(&first), 3.);
    let start = first.elapsed_av;
    close(start, 180.);
    s.max_actions = 20;
    // 第二次战技的治疗也计一次气氛。乐手在首轮倒计时之前攻击一次。
    for (offset, points, energy) in [
        (10., 13., 80.),
        (60., 14., 100.),
        (75., 2., 100.),
        (150., 0., 120.),
    ] {
        s.max_av = start + offset;
        let r = simulate(&s, 42).unwrap();
        close(mood(&r), points);
        close(state(&r, OWNER).energy, energy);
        assert_eq!(held(&r, OWNER, "robin_sp.fever"), points > 0.);
        assert_eq!(held(&r, ALLY, "robin_sp.field"), points > 0.);
        if points == 0. {
            close(members(&r), 0.);
        }
        if offset == 60. {
            close(
                target_loss(&r, FOE),
                700. * 1.5 * (1. + 0.6 + 0.02 * 14. + 0.3) * 1.16,
            );
        }
    }
}

#[test]
fn healing_and_shielding_share_one_grant_and_refresh_each_turn() {
    let mut s = raw(Back);
    s.allies[1].stats.speed = 500.;
    s.allies[0].initial_hp = 500.;
    let target = Target::AllAllies;
    s.allies[1].actions = vec![action(
        "sustain",
        vec![
            Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.,
                flat: 1.,
                target,
            },
            Effect::Shield {
                scale: Scale::Defense,
                ratio: 0.,
                flat: 1.,
                max_total: 10.,
                duration_turns: 2,
                target,
            },
        ],
    )];
    let mut s = install(s, build(S2));
    for n in [1, 2] {
        s.max_actions = n;
        let r = simulate(&s, 42).unwrap();
        close(mood(&r), n as f64);
        close(state(&r, OWNER).energy, 3. * n as f64);
    }
}

#[test]
fn no_skill_points_falls_back_to_basic_and_backline_skill_costs_nothing() {
    for row in [Front, Back] {
        let mut s = raw(row);
        s.ally_skill_points.initial = 0;
        let r = simulate(&install(s, build(S2)), 42).unwrap();
        close(members(&r), if row == Front { 0. } else { 1. });
        assert_eq!(r.ally_skill_points, if row == Front { 1 } else { 0 });
    }
}

#[test]
fn fourth_rank_grants_twelve_once_and_increases_the_bands_speed() {
    let mut b = build(BASE);
    b.eidolons = 4;
    b.technique = true;
    let mut s = install(raw(Front), b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, None); 2]);
    close(mood(&r), 27.);
    let band = state(&r, s.mechanics.memosprites[0].unit.id);
    close(band.speed, 180. * (1.2 + 0.005 * mood(&r)));
}

#[test]
fn first_rank_records_non_true_damage_and_only_spends_half_on_the_highest_hp_enemy() {
    let mut b = build(BASE);
    b.eidolons = 1;
    b.technique = true;
    let mut s = install(raw(Front), b);
    s.waves[0][0].initial_hp -= 100.;
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let hit = target_loss(&r, FOE) - 100.;
    let extra = target_loss(&r, UnitId(3)) - hit;
    assert!(hit > 0.);
    close(extra, 2. * hit * (0.11 + 0.001 * mood(&r)));
    close(value(&r, "robin_sp.record"), hit);
}

#[test]
fn sixth_rank_waits_until_the_chosen_ally_finishes_before_auto_recasting() {
    let mut b = build(BASE);
    b.eidolons = 6;
    b.technique = true;
    b.initial_energy = Some(55.);
    let mut s = install(raw(Front), b);
    for n in [3, 4, 5, 6] {
        s.max_actions = n;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 180.);
        close(state(&r, OWNER).energy, if n <= 4 { 140. } else { 5. });
        close(state(&r, ALLY).energy, if n <= 4 { 21.6 } else { 43.2 });
        close(value(&r, "robin_sp.overflow"), 0.);
        assert!(held(&r, ALLY, "robin_sp.guest"));
    }
}

#[test]
fn sixth_rank_manual_recast_is_available_before_the_guests_next_action() {
    let mut b = build(BASE);
    b.eidolons = 6;
    b.technique = true;
    b.initial_energy = Some(55.);
    let mut s = install(raw(Front), b);
    s.max_actions = 4;
    let recast = |target| {
        play(
            &s,
            &[
                (0, Skill, None),
                (0, Skill, None),
                (0, Ultimate, Some(ALLY)),
                (0, Ultimate, target),
            ],
        )
    };
    let r = recast(Some(ALLY));
    let implicit = recast(None);
    assert_eq!(r.outcome, implicit.outcome);
    assert_eq!(r.actions, implicit.actions);
    close(r.elapsed_av, implicit.elapsed_av);
    for id in [OWNER, ALLY] {
        let (a, b) = (state(&r, id), state(&implicit, id));
        close(a.energy, b.energy);
        close(a.remaining_distance, b.remaining_distance);
    }
    close(value(&implicit, "robin_sp.overflow"), 0.);
    close(state(&r, OWNER).energy, 5.);
    close(value(&r, "robin_sp.overflow"), 0.);
    close(state(&r, ALLY).energy, 43.2);
}

#[test]
fn no_teammate_keeps_the_ultimate_out_of_the_manual_window() {
    let mut b = build(BASE);
    b.initial_energy = Some(140.);
    let mut s = quantum_scene(vec![(unit(OWNER, 100.), Front)], 1);
    add_elements(&mut s, &[Element::Wind]);
    s.ally_skill_points.initial = 1;
    let s = install(s, b);
    let r = play(&s, &[(0, Skill, None)]);
    close(members(&r), 1.);
}

#[test]
fn removing_auto_scoring_preserves_manual_target_legality() {
    for id in [BASE, S2] {
        let mut b = build(id);
        b.initial_energy = Some(140.);
        let mut s = quantum_scene(
            vec![
                (unit(OWNER, 100.), Front),
                (unit(ALLY, 100.), Front),
                (unit(SECOND, 100.), Back),
            ],
            1,
        );
        add_elements(&mut s, &[Element::Wind]);
        let mut s = install(s, b);
        for auto in [true, false] {
            if !auto {
                for rule in s
                    .mechanics
                    .ally_action_rules
                    .get_mut(&OWNER)
                    .unwrap()
                    .values_mut()
                {
                    rule.charge_advance = None;
                    rule.auto_target_lock = None;
                }
                s.mechanics.ally_preferences.clear();
                s.mechanics.ally_target_weights.clear();
            }
            let mut session = BattleSession::new(&s, 42).unwrap();
            let d = next_decision(&mut session);
            let op = d
                .legal
                .iter()
                .find(|o| s.allies[o.actor].actions[o.action].kind == Ultimate)
                .unwrap();
            let legal = session.legal_primary_targets(d.id, op).unwrap();
            assert_eq!(
                legal,
                if id == BASE {
                    vec![ALLY, SECOND]
                } else {
                    vec![ALLY]
                }
            );
        }
    }
}

#[test]
fn shared_trait_doubles_the_matching_branch_at_equal_and_higher_attack() {
    for attack in [10., 11.] {
        for shared in [false, true] {
            let mut s = raw(Front);
            s.allies[0].stats.max_hp = 20000.;
            s.allies[0].initial_hp = 20000.;
            s.allies[1].stats.attack = attack;
            let mut team = TeamBuild::default();
            team.member_traits.insert(OWNER, vec![200602]);
            if shared {
                team.member_traits.insert(ALLY, vec![200602]);
            }
            s.install_lineup_with_fixed_allies(&[build(S2)], team)
                .unwrap();
            let r = simulate(&s, 42).unwrap();
            let status = if attack > 10. {
                "robin_sp.attack"
            } else {
                "robin_sp.chord"
            };
            let bonus = state(&r, ALLY)
                .modifiers
                .iter()
                .find(|m| m.id == status)
                .unwrap();
            assert_eq!(bonus.stacks, if shared { 2 } else { 1 });
        }
    }
}

#[test]
fn sixth_rank_discards_unspent_overflow_when_fever_expires() {
    let mut b = build(BASE);
    b.eidolons = 6;
    b.technique = true;
    b.initial_energy = Some(55.);
    let mut s = install(raw(Front), b);
    s.max_actions = 20;
    let mut overflow_seen = false;
    for tick in 0..=8 {
        s.max_av = 181. + f64::from(tick) * 10000. / 140.;
        let r = play(&s, &[(0, Skill, None), (0, Skill, None)]);
        let overflow = value(&r, "robin_sp.overflow");
        if !held(&r, OWNER, "robin_sp.fever") {
            assert!(overflow_seen);
            close(overflow, 0.);
            return;
        }
        overflow_seen |= overflow > 0.;
    }
    panic!("Fever did not expire after eight countdowns");
}

#[test]
fn back_musician_does_not_generate_frontline_atmosphere() {
    let mut s = install(raw(Back), build(S2));
    s.max_actions = 3;
    let before = simulate(&s, 42).unwrap();
    s.max_actions = 4;
    let after = simulate(&s, 42).unwrap();
    close(members(&before), 3.);
    close(mood(&before), 12.);
    assert!(target_loss(&after, FOE) > target_loss(&before, FOE));
    close(mood(&after), mood(&before));
}

#[test]
fn auto_spending_respects_last_point_when_the_ally_needs_it() {
    for id in [BASE, S2] {
        let mut s = raw(Front);
        s.ally_skill_points.initial = 1;
        s.mechanics
            .auto_profiles
            .entry(ALLY)
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let s = install(s, build(id));
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 2);
    }
}
