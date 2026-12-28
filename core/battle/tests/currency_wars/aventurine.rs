//! 020 砂金。防御 1000、无暴击无减免的普通形态用于手算，S2 独立检查站位。
use super::enemy_loss as loss;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
fn build(id: u32) -> CharacterBuild {
    super::build_at(UnitId(3), id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    raw_in_order(row, n, false)
}

fn raw_in_order(row: BattleRow, n: usize, aventurine_first: bool) -> Scenario {
    let (av, peer) = if aventurine_first {
        (UnitId(0), UnitId(3))
    } else {
        (UnitId(3), UnitId(0))
    };
    let mut party = vec![
        (unit(peer, 1.), Front),
        (unit(UnitId(1), 1.), Front),
        (unit(UnitId(2), 1.), Front),
        (unit(av, 100.), row),
    ];
    if aventurine_first {
        party.swap(0, 3);
    }
    let mut s = quantum_scene(party, n);
    super::add_elements(&mut s, &[Element::Imaginary, Element::Wind]);
    s.allies[av.index()].stats.defense = 1000.;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
    }
    s.ally_skill_points.initial = 3;
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1304 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn blind(r: &BattleResult) -> f64 {
    state(r, UnitId(3))
        .dynamic_values
        .get(&"aventurine.points".into())
        .copied()
        .unwrap_or(0.)
}
fn slam(s: &mut Scenario, amount: f64, hits: usize) {
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 500.;
    foe.actions = vec![action(
        "slam",
        vec![Effect::AttackInstance {
            effects: vec![damage(amount, Target::AllEnemies); hits],
        }],
    )];
}
#[test]
fn normal_and_ultimate_shields_use_the_same_skill_level() {
    for (rank, shield) in [(0, 298.), (3, 298.), (5, 390.)] {
        let mut b = build(1304);
        b.eidolons = rank;
        b.levels.skill = 2;
        b.levels.ultimate = 7;
        b.levels.talent = 1;
        b.initial_energy = Some(110.);
        let scene = install(raw(Front, 1), b);
        let skill = play(&scene, &[(3, Skill, None)]);
        let ult = play(&scene, &[(3, Ultimate, Some(UnitId(4)))]);
        close(state(&skill, UnitId(1)).shield, shield);
        close(
            state(&ult, UnitId(1)).shield,
            if rank == 0 { 0. } else { shield },
        );
    }
}

#[test]
fn basic_uses_defense_and_selects_one_enemy() {
    let mut s = raw(Front, 2);
    s.allies[3].stats.attack = 777.;
    let r = play(&install(s, build(1304)), &[(3, Basic, Some(UnitId(5)))]);
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 1000.);
    close(state(&r, UnitId(3)).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn skill_stacks_twice_and_respects_rank_five_levels() {
    for (rank, base) in [(0, 560.), (5, 612.)] {
        let mut b = build(1304);
        b.eidolons = rank;
        let mut s = install(raw(Front, 1), b);
        for count in 1..=3 {
            s.max_actions = count;
            let r = play(&s, &vec![(3, Skill, None); count as usize]);
            for id in [UnitId(0), UnitId(1), UnitId(2), UnitId(3)] {
                close(state(&r, id).shield, base * f64::from(count.min(2)));
            }
            close(state(&r, UnitId(3)).energy, 30. * f64::from(count));
            assert_eq!(u32::from(r.ally_skill_points), 3 - count);
        }
    }
}
#[test]
fn opening_trace_grants_one_skill_shield_and_expires_per_recipient() {
    let mut b = build(1304);
    b.traces.b2 = true;
    let mut s = raw(Front, 1);
    s.allies[0].stats.speed = 450.;
    let mut s = install(s, b);
    for count in [1, 3, 4] {
        s.max_actions = count;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).shield, 560.);
        close(
            state(&r, UnitId(0)).shield,
            if count == 1 { 560. } else { 0. },
        );
    }
}
#[test]
fn multihit_aoe_awards_blind_bet_per_holder_even_when_shield_breaks() {
    for (shielded, amount, hits, expected) in [
        (true, 1., 1, 5.),
        (true, 1., 5, 5.),
        (true, 570., 1, 5.),
        (false, 1., 3, 0.),
    ] {
        let mut b = build(1304);
        b.traces.b2 = shielded;
        let mut s = raw(Front, 1);
        slam(&mut s, amount, hits);
        let r = simulate(&install(s, b), 42).unwrap();
        close(blind(&r), expected);
    }
}
#[test]
fn normal_follow_up_spends_seven_once_and_rank_four_adds_three_hits() {
    for (rank, expected, energy) in [(0, 1750., 7.), (4, 3500., 10.)] {
        let mut b = build(1304);
        b.traces.b2 = true;
        b.eidolons = rank;
        let mut s = raw(Front, 1);
        slam(&mut s, 1., 1);
        s.max_actions = 3;
        let r = simulate(&install(s, b), 42).unwrap();
        close(blind(&r), 3.);
        close(loss(&r, 0), expected);
        close(state(&r, UnitId(3)).energy, energy);
    }
}
#[test]
fn follow_up_tops_up_the_weakest_shield_twice() {
    let mut b = build(1304);
    b.traces.b2 = true;
    b.traces.b3 = true;
    let mut s = raw(Front, 1);
    slam(&mut s, 1., 1);
    s.max_actions = 3;
    s.allies[0].stats.shield_bonus = 0.;
    let r = simulate(&install(s, b), 42).unwrap();
    let mut shields = [UnitId(0), UnitId(1), UnitId(2)].map(|id| state(&r, id).shield);
    shields.sort_by(f64::total_cmp);
    close(shields[0], 726.);
    close(shields[1], 726.);
    close(shields[2], 894.);
}
#[test]
fn ultimate_marks_before_crit_and_e1_grants_a_skill_shield() {
    for rank in [0, 1] {
        let mut b = build(1304);
        b.initial_energy = Some(110.);
        b.eidolons = rank;
        let mut s = raw(Front, 2);
        s.allies[3].stats.crit_rate = 1.;
        let r = play(&install(s, b), &[(3, Ultimate, Some(UnitId(5)))]);
        close(loss(&r, 0), 0.);
        close(loss(&r, 1), 2700. * 2.15);
        close(state(&r, UnitId(0)).shield, 560. * f64::from(rank));
        close(state(&r, UnitId(3)).energy, 5.);
        assert!((1. ..=7.).contains(&blind(&r)));
    }
}
#[test]
fn s2_panel_and_permissions_follow_actual_position() {
    for row in [Front, Back] {
        for (stars, strength) in [(1, 175.), (2, 280.), (3, 500.)] {
            let mut b = build(130402);
            b.stars = stars;
            b.initial_energy = None;
            let s = install(raw(row, 1), b);
            let p = &s.mechanics.currency_wars[3];
            close(p.front.base, strength);
            close(p.back.base, strength);
            close(p.base_correction, 2.);
            assert_eq!(
                s.mechanics.automatic_allies.contains(&UnitId(3)),
                row == Back
            );
            assert_eq!(
                s.allies[3].actions.iter().any(|a| a.kind == Basic),
                row == Front
            );
        }
    }
}
#[test]
fn seeded_replays_cover_all_stars_and_eidolons() {
    for (id, row) in [(1304, Front), (130402, Front), (130402, Back)] {
        for stars in 1..=if id == 1304 { 1 } else { 3 } {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new(UnitId(3), id);
                b.eidolons = rank;
                b.stars = stars;
                let mut s = raw(row, 3);
                s.allies[3].stats.defense = 200.;
                slam(&mut s, 15., 2);
                s.waves[0][0].stats.speed = 160.;
                for foe in &mut s.waves[0] {
                    foe.stats.max_hp = 1e8;
                    foe.initial_hp = 1e8;
                }
                s.max_actions = 24;
                let s = install(s, b);
                let r = simulate(&s, 42).unwrap();
                assert!(r.actions >= 8);
                assert!((0..3).any(|i| state(&r, UnitId(4 + i)).hp < 1e8));
                assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 42).unwrap()));
            }
        }
    }
}

#[test]
fn control_guard_is_individual_and_only_consumed_once() {
    for (id, row) in [(1304, Front), (130402, Back)] {
        let mut b = build(id);
        b.traces.b2 = true;
        let mut s = raw(row, 1);
        let curses = ["first", "second"].map(|id| {
            timed_status(
                &mut s,
                id,
                StatusKind::Control,
                4,
                &[],
                Some(Chance::Fixed(1.)),
                Target::AllEnemies,
            )
            .unwrap()
        });
        s.waves[0][0].stats.speed = 500.;
        s.waves[0][0].actions = vec![action("control", curses.to_vec())];
        let r = simulate(&install(s, b), 42).unwrap();
        for name in [UnitId(0), UnitId(1), UnitId(2), UnitId(3)] {
            let has = |suffix: &str| {
                state(&r, name)
                    .modifiers
                    .iter()
                    .any(|m| m.id.ends_with(suffix))
            };
            let protected = if row == Front {
                name == UnitId(3)
            } else {
                name != UnitId(3)
            };
            assert_eq!(has("first"), !protected, "{id} {name}");
            assert!(has("second"), "{id} {name}");
        }
    }
}

#[test]
fn shielded_followups_are_limited_to_three_between_turns() {
    let mut b = build(1304);
    b.traces.b2 = true;
    b.traces.b3 = true;
    let mut s = raw(Front, 1);
    let mut extra = action("extra", vec![damage(1., Target::AllEnemies); 2]);
    extra.kind = ActionKind::FollowUp;
    s.allies[0].stats.speed = 211.;
    s.allies[0].actions = vec![
        action(
            "trigger",
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("extra".into()),
                target: Target::SelfUnit,
            }],
        ),
        extra,
    ];
    for (i, speed) in [(1, 160.), (2, 145.)] {
        s.allies[i].stats.speed = speed;
        s.allies[i].actions = s.allies[0].actions.clone();
    }
    let mut s = install(s, b);
    for (actions, points) in [(8, 3.), (11, 4.)] {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        close(blind(&r), points);
    }
}

#[test]
fn back_only_counts_shielded_front_allies_and_excludes_its_own_slot() {
    let mut s = raw(Back, 1);
    slam(&mut s, 1., 3);
    let r = simulate(&install(s, build(130402)), 42).unwrap();
    close(blind(&r), 6.);
    close(state(&r, UnitId(3)).shield, 0.);
}

#[test]
fn ordinary_shields_cannot_substitute_for_fortified_wager() {
    let mut s = raw(Front, 1);
    slam(&mut s, 10., 1);
    s.allies[0].stats.speed = 700.;
    s.allies[0].actions = vec![action(
        "other",
        vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 700.,
            max_total: 700.,
            duration_turns: 3,
            target: Target::AllAllies,
        }],
    )];
    s.max_actions = 2;
    let r = simulate(&install(s, build(1304)), 42).unwrap();
    close(blind(&r), 0.);
    close(state(&r, UnitId(0)).shield, 690.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn second_ten_in_both_formations_survive_reversed_registration_and_round_trip() {
    for row in [Front, Back] {
        let other = if row == Back { Front } else { Back };
        let roles = [
            (UnitId(0), 130402, row),
            (UnitId(1), 151302, Front),
            (UnitId(2), 110302, Front),
            (UnitId(3), 120502, Front),
            (UnitId(4), 140302, other),
            (UnitId(5), 121702, Back),
            (UnitId(6), 140902, Back),
            (UnitId(7), 604202, Back),
            (UnitId(8), 121502, Back),
            (UnitId(9), 150702, Back),
        ];
        let make = |reverse: bool| {
            let mut s = quantum_scene(
                roles
                    .iter()
                    .map(|&(owner, _, row)| (unit(owner, 100.), row))
                    .collect(),
                3,
            );
            for u in &mut s.allies {
                u.stats.defense = 100.;
                u.stats.max_hp = 10000.;
                u.initial_hp = 10000.;
                s.mechanics.base_attack.insert(u.id, 10.);
                s.mechanics.base_speed.insert(u.id, 100.);
            }
            for u in &mut s.waves[0] {
                u.stats.speed = 90.;
                u.stats.max_hp = 1e9;
                u.initial_hp = 1e9;
                u.actions = vec![action("hit", vec![damage(50., Target::AllEnemies); 2])];
                s.mechanics.natural_weaknesses.insert(
                    u.id,
                    vec![Element::Imaginary, Element::Wind, Element::Quantum],
                );
            }
            s.ally_skill_points.initial = 3;
            s.max_actions = 60;
            let mut builds = roles.map(|(owner, id, _)| CharacterBuild::new(owner, id));
            if reverse {
                builds.reverse();
            }
            let team = TeamBuild {
                level_base_attack: 100.,
                moment: Some(AhaMoment {
                    speed: 100.,
                    base_damage: 100.,
                    ..Default::default()
                }),
                ..Default::default()
            };
            s.install_lineup(&builds, team).unwrap();
            s
        };
        let s = make(false);
        for key in ["blade.charged", "blade.extra"] {
            assert_eq!(
                s.mechanics.insert_abilities[&UnitId(3)][key].priority,
                InsertAbilityPriority::Attack
            );
        }
        let restored: Scenario =
            serde_json::from_slice(&serde_json::to_vec(&make(true)).unwrap()).unwrap();
        for seed in [1, 42, 123] {
            let r = simulate(&s, seed).unwrap();
            assert_eq!(r.actions, 60);
            let second = simulate(&restored, seed).unwrap();
            assert!(
                serde_json::to_value(&r).unwrap() == serde_json::to_value(&second).unwrap(),
                "{row:?} seed {seed}"
            );
        }
    }
}

#[test]
fn each_star_has_distinct_team_luck_and_shield_cap() {
    for (stars, shield, luck) in [(1, 840., 0.10), (2, 1260., 0.15), (3, 1680., 0.25)] {
        for row in [Front, Back] {
            let mut b = build(130402);
            b.stars = stars;
            let mut s = install(raw(row, 1), b);
            close(s.mechanics.currency_wars[0].lucky_hit_rate, luck);
            close(s.mechanics.currency_wars[3].lucky_hit_rate, luck * 2.);
            if row == Front {
                s.ally_skill_points.initial = 5;
                s.max_actions = 4;
                let r = play(&s, &[(3, Skill, None); 4]);
                close(state(&r, UnitId(0)).shield, 3. * shield);
            } else {
                s.max_actions = 1;
                let r = simulate(&s, 42).unwrap();
                close(state(&r, UnitId(0)).shield, 3. * shield);
                close(state(&r, UnitId(3)).shield, 0.);
                close(state(&r, UnitId(3)).energy, 30.);
            }
        }
    }
}
#[test]
fn each_star_uses_its_own_ultimate_defense_multiplier() {
    for (stars, strength, front, back) in [(1, 1.75, 4., 5.), (2, 2.8, 5., 6.25), (3, 5., 7.2, 9.)]
    {
        for row in [Front, Back] {
            let mut b = build(130402);
            b.stars = stars;
            b.initial_energy = Some(110.);
            let mut s = raw(row, 1);
            s.allies[3].stats.defense = 100.;
            s.allies[3].stats.crit_damage = 0.;
            s.mechanics.currency_wars[3].lucky_hit_damage = 0.;
            let s = install(s, b);
            let r = if row == Front {
                play(&s, &[(3, Ultimate, Some(UnitId(4)))])
            } else {
                simulate(&s, 42).unwrap()
            };
            let base = 100. * strength * 3. * if row == Front { front } else { back };
            let crit = [0.4, 0.6, 1.][usize::from(stars - 1)];
            let ratio = loss(&r, 0) / base;
            assert!(
                (ratio - 1.).abs() < 1e-8 || (row == Back && (ratio - 1. - crit).abs() < 1e-8),
                "{row:?} star {stars} got {ratio}"
            );
            close(state(&r, UnitId(3)).energy, 5.);
        }
    }
}
#[test]
fn winner_is_a_separate_attack_and_does_not_bet_again() {
    for row in [Front, Back] {
        for count in [3, 7] {
            let mut b = build(130402);
            b.initial_energy = Some(110.);
            let mut s = raw(row, count);
            s.allies[3].stats.defense = 100.;
            s.allies[3].stats.crit_damage = 0.;
            let p = &mut s.mechanics.currency_wars[3];
            p.lucky_hit_damage = 0.;
            p.lucky_hit_rate = 3.;
            let mut s = install(s, b);
            let run = |s: &Scenario| {
                if row == Front {
                    play(s, &[(3, Ultimate, Some(UnitId(4)))])
                } else {
                    simulate(s, 42).unwrap()
                }
            };
            let before = run(&s);
            s.max_actions = 2;
            let after = run(&s);
            let target = (0..count).find(|i| loss(&before, *i) > 0.).unwrap();
            let others = (0..count).filter(|i| *i != target);
            for i in others {
                close(loss(&before, i), 0.);
                close(
                    loss(&after, i),
                    100. * 1.75 * 3. * if row == Front { 12. } else { 30. },
                );
            }
            let vars = &state(&after, UnitId(3)).dynamic_values;
            for key in ["aventurine.stake", "aventurine.jackpots"] {
                close(vars.get(&key.into()).copied().unwrap_or(0.), 0.);
            }
        }
    }
}
#[test]
fn misses_exclude_the_previous_roll_and_keep_unspent_stakes() {
    let mut b = build(130402);
    b.initial_energy = Some(110.);
    let mut s = install(raw(Front, 1), b);
    let vars = s.mechanics.dynamic_values.entry(UnitId(3)).or_default();
    vars.insert("aventurine.last_roll".into(), 4.);
    vars.insert("aventurine.stake".into(), 9.);
    let mut rolls = std::collections::BTreeSet::new();
    for seed in 1..=200 {
        let r = simulate(&s, seed).unwrap();
        let vars = &state(&r, UnitId(3)).dynamic_values;
        let roll = vars[&"aventurine.last_roll".into()];
        assert!((1. ..=10.).contains(&roll) && roll != 4.);
        close(vars[&"aventurine.stake".into()], 9. + roll);
        rolls.insert(roll as u32);
    }
    assert_eq!(rolls, [1, 2, 3, 5, 6, 7, 8, 9, 10].into());
}

#[test]
fn fourth_rank_defense_uses_base_stat_before_first_bounce() {
    let mut b = build(1304);
    b.traces.b2 = true;
    b.eidolons = 4;
    let mut s = raw(Front, 1);
    s.mechanics.base_defense.insert(UnitId(3), 500.);
    slam(&mut s, 1., 1);
    s.max_actions = 3;
    let r = simulate(&install(s, b), 42).unwrap();
    close(loss(&r, 0), 10. * 0.25 * (1000. + 0.4 * 500.));
}
#[test]
fn rank_six_counts_shielded_teammates_and_excludes_self() {
    for count in 0..=3 {
        let mut b = build(1304);
        b.eidolons = 6;
        let mut s = raw(Front, 1);
        s.mechanics.opening_ally_shield_percent = (0..4)
            .map(|i| if i < count || i == 3 { 10 } else { 0 })
            .collect();
        let r = play(&install(s, b), &[(3, Basic, Some(UnitId(4)))]);
        close(loss(&r, 0), 1100. * 1.12 * (1. + 0.5 * f64::from(count)));
    }
}
#[test]
fn first_rank_team_crit_bonus_tracks_shield_break() {
    for amount in [1., 600.] {
        let mut b = build(1304);
        b.eidolons = 1;
        b.traces.b2 = true;
        let mut s = raw(Front, 1);
        slam(&mut s, amount, 1);
        s.allies[0].stats.speed = 300.;
        s.allies[0].stats.crit_rate = 1.;
        s.allies[0].actions = vec![action(
            "hit",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.,
                flat: 0.,
                hits: 1,
                can_crit: true,
                target: Target::AllEnemies,
            }],
        )];
        s.max_actions = 2;
        let r = simulate(&install(s, b), 42).unwrap();
        close(loss(&r, 0), if amount == 1. { 22. } else { 20. });
    }
}
#[test]
fn technique_uses_one_of_three_defense_bonuses_on_the_whole_opening_shield() {
    let mut b = build(1304);
    b.technique = true;
    b.traces.b2 = true;
    let mut s = raw(Front, 1);
    s.allies[0].stats.speed = 300.;
    s.mechanics.base_defense.insert(UnitId(3), 500.);
    let s = install(s, b);
    let mut found = [false; 3];
    for seed in 1..=80 {
        let r = simulate(&s, seed).unwrap();
        let amount = state(&r, UnitId(0)).shield;
        let i = [0.24, 0.36, 0.6]
            .iter()
            .position(|bonus| (amount - (320. + 0.24 * (1000. + 500. * bonus))).abs() < 1e-7)
            .expect("unexpected technique shield");
        found[i] = true;
        close(state(&r, UnitId(3)).shield, amount);
    }
    assert!(found.into_iter().all(|seen| seen));
}

#[test]
fn auto_reinforcement_checks_four_points_second_rank_and_reserve() {
    for id in [1304, 130402] {
        for (rank, reserve, left) in [(0, false, 3), (1, false, 3), (2, false, 5), (0, true, 5)] {
            let mut b = build(id);
            b.traces.b2 = true;
            b.eidolons = rank;
            let mut s = install(raw(Front, 1), b);
            s.ally_skill_points.initial = 4;
            if reserve {
                s.mechanics
                    .auto_profiles
                    .entry(UnitId(0))
                    .or_default()
                    .tags
                    .insert(AutoTag::AdvancedReserve);
            }
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.ally_skill_points, left, "{id} {rank} {reserve}");
        }
    }
}

#[test]
fn auto_preserves_points_while_manual_skill_can_reinforce_healthy_shields() {
    let mut b = build(1304);
    b.traces.b2 = true;
    let s = install(raw(Front, 1), b);
    let automatic = simulate(&s, 42).unwrap();
    assert_eq!(automatic.ally_skill_points, 4);
    close(loss(&automatic, 0), 1000.);
    let manual = play(&s, &[(3, Skill, None)]);
    assert_eq!(manual.ally_skill_points, 2);
    close(state(&manual, UnitId(0)).shield, 1120.);
    let missing = simulate(&install(raw(Front, 1), build(1304)), 42).unwrap();
    assert_eq!(missing.ally_skill_points, 2);
    close(state(&missing, UnitId(0)).shield, 560.);
}
#[test]
fn second_rank_backline_reduces_resistance_and_team_rank_bonuses_stack() {
    for (rank, expected) in [(0, 10.), (2, 11.2), (3, 11.2 * 1.03), (5, 11.2 * 1.06)] {
        let mut b = build(130402);
        b.eidolons = rank;
        let mut s = raw(Back, 2);
        s.allies[0].stats.speed = 500.;
        s.allies[0].actions = vec![action("test", vec![damage(10., Target::AllEnemies)])];
        let r = simulate(&install(s, b), 42).unwrap();
        for i in 0..2 {
            close(loss(&r, i), expected);
        }
    }
}
#[test]
fn winning_and_crossing_seven_points_queue_both_followups_once() {
    let mut b = build(130402);
    b.initial_energy = Some(110.);
    let mut s = raw(Front, 2);
    s.allies[3].stats.defense = 10.;
    s.mechanics.currency_wars[3].lucky_hit_rate = 3.;
    s.mechanics.currency_wars[3].lucky_hit_damage = 0.;
    let mut s = install(s, b);
    s.max_actions = 4;
    let mut crossed = false;
    for seed in 1..=120 {
        let r = simulate(&s, seed).unwrap();
        let av = state(&r, UnitId(3));
        if av.dynamic_values[&"aventurine.coin".into()] == 7. {
            crossed = true;
            close(blind(&r), 0.);
            close(av.energy, 12.);
            close(av.dynamic_values[&"aventurine.stake".into()], 0.);
            close(
                loss(&r, 0) + loss(&r, 1),
                10. * 5.25 * (4. + 7. * 0.25 + 2. * 2. * 12.),
            );
            break;
        }
    }
    assert!(crossed);
}

#[test]
fn fourth_five_separate_opening_buffs_shields_and_attacks() {
    for back in [false, true] {
        let row = if back { Back } else { Front };
        let roles = [
            (UnitId(0), 1304, row),
            (UnitId(1), 1513, Front),
            (UnitId(2), 1103, Front),
            (UnitId(3), 1205, row),
            (UnitId(4), 1217, row),
        ];
        let mut s = quantum_scene(
            roles
                .iter()
                .map(|&(id, _, row)| (unit(id, 100.), row))
                .collect(),
            1,
        );
        if !back {
            s.mechanics.currency_wars.clear();
        }
        s.max_av = 1.;
        super::add_elements(
            &mut s,
            &[Element::Wind, Element::Thunder, Element::Imaginary],
        );
        for u in &mut s.allies {
            u.stats.defense = 1000.;
            s.mechanics.base_attack.insert(u.id, 10.);
            s.mechanics.base_speed.insert(u.id, 100.);
        }
        let builds = roles.map(|(id, n, _)| {
            let mut b = CharacterBuild::new(id, if back { n * 100 + 2 } else { n });
            b.technique = !back;
            b.traces.b1 = true;
            b.traces.b2 = true;
            b.traces.b3 = true;
            b
        });
        s.install_lineup(
            &builds,
            TeamBuild {
                level_base_attack: 100.,
                moment: Some(AhaMoment {
                    speed: 100.,
                    base_damage: 100.,
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let m = &s.mechanics;
        let opening =
            |owner: UnitId, at| {
                assert!(
                    m.priority_triggers
                        .get(&at)
                        .is_some_and(|ts| ts.iter().any(|t| t.owner == EventId::Unit(owner)
                            && t.event == BattleEvent::BattleStart)),
                    "{owner} at {at}"
                )
            };
        for id in [UnitId(0), UnitId(2), UnitId(3), UnitId(4)] {
            opening(id, -80);
        }
        opening(UnitId(0), -79);
        if !back {
            for id in [UnitId(1), UnitId(2), UnitId(3)] {
                opening(id, -60);
            }
        }
        let attack = |owner: UnitId, key: &str| {
            assert_eq!(
                m.insert_abilities[&owner][key].priority,
                InsertAbilityPriority::Attack
            )
        };
        attack(UnitId(0), "aventurine.follow_up");
        attack(UnitId(3), "blade.follow");
        if back {
            attack(UnitId(0), "aventurine.winner_takes_all");
        }
        simulate(&s, 42).unwrap();
    }
}

#[test]
fn repeated_techniques_keep_the_best_roll_and_never_stack_bonuses() {
    let make = |uses: u8| {
        let mut b = build(1304);
        b.technique_uses = uses;
        b.traces.b2 = true;
        let mut s = raw(Front, 1);
        s.allies[0].stats.speed = 200.;
        install(s, b)
    };
    let inputs = [1, 2, 3].map(make);
    let mut kept = false;
    for seed in 1..=50 {
        let mut highest = 0.;
        for s in &inputs {
            let r = simulate(s, seed).unwrap();
            let u = state(&r, UnitId(3));
            let roll = u.dynamic_values[&"aventurine.technique_draw".into()];
            let ratio = if roll <= 2. {
                0.24
            } else if roll <= 5. {
                0.36
            } else {
                0.6
            };
            kept |= highest > ratio;
            highest = f64::max(highest, ratio);
            close(u.shield, 320. + 240. * (1. + highest));
        }
    }
    assert!(kept);
}
#[test]
fn repeated_techniques_reject_unsupported_forms_before_install() {
    for (id, row) in [(121702, Front), (130402, Back)] {
        let mut s = raw(row, 1);
        let before = format!("{s:?}");
        let mut b = build(id);
        b.technique_uses = 2;
        assert!(s
            .install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .is_err());
        assert_eq!(before, format!("{s:?}"));
    }
}

#[test]
fn an_opening_defense_aura_reaches_the_garmentmaker_in_both_field_orders() {
    for aventurine_first in [true, false] {
        let (av_id, weaver) = if aventurine_first {
            (UnitId(0), UnitId(3))
        } else {
            (UnitId(3), UnitId(0))
        };
        let mut s = raw_in_order(Front, 1, aventurine_first);
        s.mechanics.currency_wars.clear();
        s.allies[weaver.index()].stats.defense = 400.;
        s.mechanics.base_defense.insert(weaver, 100.);
        let mut av = super::build_at(av_id, 1304, Some(0.));
        av.technique = true;
        av.traces.b2 = true;
        let mut aglaea = CharacterBuild::new(weaver, 1402);
        aglaea.technique = true;
        aglaea.initial_energy = Some(0.);
        s.mechanics.base_defense.insert(av_id, 500.);
        s.install_lineup_with_fixed_allies(&[av, aglaea], TeamBuild::default())
            .unwrap();
        slam(&mut s, 100., 1);
        s.max_actions = 2;
        s.max_av = 25.;
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, UnitId(5)).alive);
        assert!(state(&r, UnitId(5)).shield > 0.);
        close(s.mechanics.base_defense[&UnitId(5)], 0.);
        close(state(&r, UnitId(5)).shield, state(&r, weaver).shield);
        close(s.mechanics.base_defense[&av_id], 500.);
    }
}

#[test]
fn winner_does_not_reuse_last_attacks_group_on_a_phasing_enemy() {
    let mut b = build(130402);
    b.initial_energy = Some(110.);
    let mut s = raw(Back, 4);
    s.allies[3].stats.defense = 100.;
    s.allies[3].stats.crit_damage = 0.;
    s.mechanics.currency_wars[3].lucky_hit_damage = 0.;
    s.mechanics.currency_wars[3].lucky_hit_rate = 3.;
    super::phase_first_enemy(&mut s, 10000., false);
    let mut s = install(s, b);
    // 两个种子都让 f0 在分组补击中转阶段。下一次兑奖只能吃到本次的三段。
    for seed in [9, 19] {
        s.max_actions = 2;
        let r = simulate(&s, seed).unwrap();
        let foe = state(&r, UnitId(4));
        close(foe.hp, 100000.);
        assert!(!foe
            .modifiers
            .iter()
            .any(|m| m.id == "aventurine.final_group"));
        let mut again = s.clone();
        again.max_actions = 3;
        again
            .mechanics
            .dynamic_values
            .entry(UnitId(3))
            .or_default()
            .insert("aventurine.jackpots".into(), 1.);
        let r = simulate(&again, seed).unwrap();
        close(state(&r, UnitId(4)).hp, 80029.);
    }
}

#[test]
fn full_blind_bet_resumes_after_action_end_unlock_without_another_hit() {
    let mut b = build(1304);
    b.traces.b2 = true;
    let mut s = raw(Front, 1);
    slam(&mut s, 1., 1);
    s.waves[0][0].stats.speed = 500.;
    s.max_actions = 10;
    s.max_av = 41.;
    // 第二次受击时凑齐十点，直到伤害和行动结束监听都执行完才解除限制。
    let lock = restrict_turn(
        &mut s,
        "freeze",
        Permission::FollowUp,
        Target::AllEnemies,
        None,
    );
    s.waves[0][0].actions[0].effects.insert(0, lock);
    let mut s = install(s, b);
    s.mechanics.register_trigger(Trigger {
        subject: Some(EventId::Unit(UnitId(4))),
        ..Trigger::new(
            UnitId(4),
            BattleEvent::ActionEnd,
            vec![Effect::RevokeModifier {
                id: "cw/status/freeze".into(),
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(blind(&r), 3.);
    close(loss(&r, 0), 1750.);
}

#[test]
fn resumed_winner_spends_stakes_before_jackpots_and_rechecks_the_remainder() {
    for row in [Front, Back] {
        let mut s = raw(row, 1);
        s.allies[0].stats.speed = 500.;
        s.allies[0].actions = vec![idle()];
        s.allies[3].stats.defense = 100.;
        s.max_av = 21.;
        let mut s = install(s, build(130402));
        let vars = s.mechanics.dynamic_values.entry(UnitId(3)).or_default();
        vars.insert("aventurine.stake".into(), 11.);
        vars.insert("aventurine.jackpots".into(), 1.);
        super::block_follow_until(&mut s, UnitId(3), BattleEvent::BattleStart, None, UnitId(0));
        for (limit, left) in [(2, 1.), (8, 0.)] {
            s.max_actions = limit;
            let r = simulate(&s, 42).unwrap();
            let vars = &state(&r, UnitId(3)).dynamic_values;
            close(vars[&"aventurine.stake".into()], 1.);
            close(vars[&"aventurine.jackpots".into()], left);
            assert_eq!(r.actions, limit.min(3));
        }
    }
}

#[test]
fn reinforcing_in_a_fork_keeps_blind_bet_and_the_original_team_shields() {
    use battle_core::engine::BattleSession;
    let mut b = build(1304);
    b.traces.b2 = true;
    let mut s = raw(Front, 1);
    slam(&mut s, 10., 1);
    s.waves[0][0].stats.speed = 150.;
    s.max_actions = 2;
    let s = install(s, b);
    let mut original = BattleSession::new(&s, 42).unwrap();
    let enemy = super::next_decision(&mut original);
    assert_eq!(enemy.legal.len(), 1);
    original
        .submit(enemy.id, Some(enemy.legal[0].clone()))
        .unwrap();
    let before = super::next_decision(&mut original);
    let branch = original.fork().unwrap();
    let reinforced = super::play_steps(&s, branch, &[(3, Skill, None)]);
    let unchanged = super::play_steps(&s, original, &[(3, Basic, Some(UnitId(4)))]);
    close(super::observed(&before, UnitId(0)).shield, 550.);
    for (result, added) in [(&reinforced, 560.), (&unchanged, 0.)] {
        close(blind(result), 5.);
        for i in 0..4 {
            let id = UnitId(i);
            close(
                state(result, id).shield,
                super::observed(&before, id).shield + added,
            );
        }
    }
}

#[test]
fn basic_applies_rank_two_resistance_loss_before_rank_three_damage() {
    for (rank, expected) in [(1, 500.), (2, 560.), (3, 672.)] {
        let mut s = raw(Front, 2);
        s.allies[3].stats.attack = 123.;
        let mut b = build(1304);
        b.levels.basic = 1;
        b.eidolons = rank;
        let r = play(&install(s, b), &[(3, Basic, Some(UnitId(5)))]);
        close(loss(&r, 0), 0.);
        close(loss(&r, 1), expected);
    }
}
