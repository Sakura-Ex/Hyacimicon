//! 035 欢愉开拓者。基础欢愉伤害 100、攻击 10，关闭暴击与幸运一击。
use super::{
    elation_build, elation_scene, elation_team, enemy_loss, next_decision, play, play_steps,
};
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const TRAILBLAZER: UnitId = UnitId(0);

const BASE: u32 = 8009;
const S2: u32 = 800902;
fn build(id: u32) -> CharacterBuild {
    elation_build(TRAILBLAZER, id)
}
fn solo(b: CharacterBuild, row: BattleRow, n: usize, speed: f64) -> Scenario {
    let mut s = elation_scene(
        vec![(unit(TRAILBLAZER, 100.), row), (unit(UnitId(1), 1.), Front)],
        n,
        b.id != S2,
    );
    s.install_lineup_with_fixed_allies(&[b], elation_team(speed))
        .unwrap();
    s
}
#[test]
fn both_avatars_share_attack_income_and_manual_choices_are_isolated() {
    for id in [BASE, 8010] {
        let s = solo(build(id), Front, 3, 1.);
        #[cfg(feature = "diagnostics")]
        let mut b = BattleSession::with_trace(&s, 42, true).unwrap();
        #[cfg(not(feature = "diagnostics"))]
        let mut b = BattleSession::new(&s, 42).unwrap();
        let _ = next_decision(&mut b);
        let f = b.fork().unwrap();
        let skill = play_steps(&s, b, &[(0, Skill, None)]);
        let basic = play_steps(&s, f, &[(0, Basic, Some(UnitId(3)))]);
        assert_eq!((basic.ally_skill_points, skill.ally_skill_points), (4, 2));
        close(state(&basic, TRAILBLAZER).energy, 30.);
        close(state(&skill, TRAILBLAZER).energy, 40.);
        close(enemy_loss(&basic, 0), 0.);
        close(enemy_loss(&basic, 1), 10.);
        close(enemy_loss(&basic, 2), 0.);
        for i in 0..3 {
            close(enemy_loss(&skill, i), enemy_loss(&skill, 0));
        }
        assert!(enemy_loss(&skill, 0) > 6.);
        #[cfg(feature = "diagnostics")]
        for result in [&basic, &skill] {
            close(
                result
                    .events
                    .iter()
                    .rev()
                    .find(|e| e.kind == "punchlines")
                    .unwrap()
                    .amount
                    .unwrap(),
                4.,
            );
        }
    }
}

#[test]
fn moment_bounces_eight_times_then_divides_the_last_hit_among_survivors() {
    for n in [1, 3, 5] {
        let s = solo(build(BASE), Front, n, 500.);
        let r = simulate(&s, 42).unwrap();
        let factor = 1. + 5. / 241.;
        let total: f64 = (0..n).map(|i| enemy_loss(&r, i)).sum();
        close(total, 220. * factor);
        let mut hits = 0.;
        for i in 0..n {
            let bounces = (enemy_loss(&r, i) / factor - 60. / n as f64) / 20.;
            close(bounces, bounces.round());
            hits += bounces.round();
        }
        close(hits, 8.);
    }
}

#[test]
fn a_non_elation_target_advances_half_an_action_and_trace_refunds_one_point() {
    for trace in [true, false] {
        let mut b = build(BASE);
        b.initial_energy = Some(160.);
        b.traces.b2 = trace;
        let mut s = solo(b, Front, 1, 1.);
        s.allies[1].stats.speed = 100.;
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, Some(UnitId(1))), (1, Basic, None)]);
        close(r.elapsed_av, 50.);
        close(state(&r, TRAILBLAZER).energy, 5.);
        assert_eq!(r.ally_skill_points, if trace { 4 } else { 3 });
        close(enemy_loss(&r, 0), 0.);
    }
}

#[test]
fn self_ultimate_invokes_only_the_selected_elation_skill_at_twenty_points() {
    let mut b = build(BASE);
    b.initial_energy = Some(160.);
    let mut s = solo(b, Front, 2, 1.);
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, Some(TRAILBLAZER))]);
    close(r.elapsed_av, 0.);
    close(
        enemy_loss(&r, 0) + enemy_loss(&r, 1),
        220. * (1. + 100. / 260.),
    );
    #[cfg(feature = "diagnostics")]
    assert!(!r.events.iter().any(|e| e.kind == "aha_moment_start"));
}

#[test]
fn s2_front_and_back_one_to_three_stars_apply_team_passive_to_non_elation_ally() {
    for row in [Front, Back] {
        for (stars, expected) in [(1, 12.), (2, 14.), (3, 18.)] {
            let mut b = build(S2);
            b.stars = stars;
            let mut s = solo(b, row, 1, 1.);
            s.allies[1].stats.speed = 1000.;
            s.allies[1].actions = vec![action("hit", vec![damage(10., Target::AllEnemies)])];
            let r = simulate(&s, 42).unwrap();
            close(enemy_loss(&r, 0), expected);
        }
    }
}
#[test]
fn mixed_ashveil_and_trailblazer_replay_without_install_order_dependence() {
    for row in [Front, Back] {
        for rank in 0..=6 {
            let run = |reverse| {
                let mut s = elation_scene(
                    vec![
                        (unit(TRAILBLAZER, 100.), row),
                        (unit(UnitId(1), 110.), Front),
                    ],
                    3,
                    false,
                );
                let mut tb = build(S2);
                tb.eidolons = rank;
                tb.stars = rank % 3 + 1;
                let mut wolf = super::build_at(UnitId(1), 150402, Some(90.));
                wolf.eidolons = rank;
                let mut builds = [tb, wolf];
                if reverse {
                    builds.reverse();
                }
                s.install_lineup(&builds, elation_team(130.)).unwrap();
                s.max_actions = 30;
                let r = simulate(&s, 42).unwrap();
                assert!(enemy_loss(&r, 0) > 0.);
                #[cfg(feature = "diagnostics")]
                {
                    let data = serde_json::to_vec(&s).unwrap();
                    let copy = battle_core::diagnostics::ScenarioFile::from_slice(&data).unwrap();
                    assert_eq!(
                        serde_json::to_value(&r).unwrap(),
                        serde_json::to_value(simulate(&copy.battle, 42).unwrap()).unwrap()
                    );
                }
                format!("{r:?}")
            };
            assert_eq!(run(false), run(true));
        }
    }
}

fn broadcast(locked: bool) -> Scenario {
    let mut b = build(S2);
    b.initial_energy = Some(160.);
    let mut s = elation_scene(
        vec![
            (unit(TRAILBLAZER, 100.), Front),
            (unit(UnitId(1), 90.), Front),
        ],
        2,
        false,
    );
    let mut effects = vec![damage(10., Target::AllEnemies)];
    if locked {
        let mut stop = damage_mark(&mut s, "lock", 0.);
        if let Effect::AddModifier { target, .. } = &mut stop {
            *target = Target::SelfUnit;
        }
        effects.push(stop);
        s.mechanics
            .action_modifier_requirements
            .entry(UnitId(1))
            .or_default()
            .insert("special".into(), ("lock".into(), false));
    }
    let mut ult = action("special", effects);
    ult.kind = Ultimate;
    ult.energy_cost = 100.;
    ult.energy_gain = 5.;
    s.allies[1].actions = vec![
        action("ordinary", vec![damage(1., Target::AllEnemies)]),
        ult,
    ];
    s.allies[1].initial_energy = 100.;
    s.install_lineup_with_fixed_allies(&[b], elation_team(1.))
        .unwrap();
    s.max_actions = 3;
    s
}

#[test]
fn broadcast_replays_once_without_spending_again_or_advancing_time() {
    let s = broadcast(false);
    let r = play(&s, &[(0, Ultimate, Some(UnitId(1))), (1, Ultimate, None)]);
    close(r.elapsed_av, 0.);
    close(state(&r, UnitId(1)).energy, 10.);
    for i in 0..2 {
        close(enemy_loss(&r, i), 24.);
    }
}

#[test]
fn broadcast_grants_an_extra_turn_when_the_original_ultimate_locks_itself() {
    let s = broadcast(true);
    let r = play(
        &s,
        &[
            (0, Ultimate, Some(UnitId(1))),
            (1, Ultimate, None),
            (1, Basic, None),
        ],
    );
    close(r.elapsed_av, 0.);
    close(state(&r, UnitId(1)).energy, 5.);
    for i in 0..2 {
        close(enemy_loss(&r, i), 13.2);
    }
}

#[test]
fn enhanced_manifold_selects_only_the_backline_passive() {
    use battle_core::expression::Expression;
    for variant in [151112, 151122, 151132] {
        for (row, rank, bonus) in [(Front, 2, 0.2), (Back, 1, 0.2), (Back, 2, 0.3)] {
            let mut s = elation_scene(
                vec![
                    (unit(TRAILBLAZER, 90.), row),
                    (unit(UnitId(1), 100.), Front),
                ],
                1,
                false,
            );
            let mut aha = elation_build(UnitId(1), variant);
            aha.eidolons = rank;
            s.install_lineup(&[build(S2), aha], elation_team(1.))
                .unwrap();
            let definition =
                &s.mechanics.modifier_definitions["trailblazer_elation/promoted_crit_damage"];
            let Expression::Constant { value } = definition.properties[0].value else {
                panic!("expected fixed bonus")
            };
            close(value, bonus);
        }
    }
}

#[test]
fn back_acts_without_a_manual_decision_and_uses_star_speed() {
    for (stars, speed) in [(1, 160.), (2, 200.), (3, 240.)] {
        let mut b = build(S2);
        b.stars = stars;
        let s = solo(b, Back, 3, 1.);
        let r = play(&s, &[]);
        close(r.elapsed_av, 10000. / speed);
        assert_eq!(r.ally_skill_points, 3);
        assert!(enemy_loss(&r, 0) > 0.);
        for i in 1..3 {
            close(enemy_loss(&r, i), enemy_loss(&r, 0));
        }
    }
}

#[test]
fn front_basic_grants_star_specific_punchlines_and_keeps_a_single_target() {
    for stars in 1..=3 {
        let mut b = build(S2);
        b.stars = stars;
        let s = solo(b, Front, 2, 1.);
        let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
        close(enemy_loss(&r, 1), 0.);
        close(state(&r, TRAILBLAZER).energy, 30.);
        #[cfg(feature = "diagnostics")]
        close(
            r.events
                .iter()
                .rev()
                .find(|e| e.kind == "punchlines")
                .unwrap()
                .amount
                .unwrap(),
            [4., 5., 7.][usize::from(stars - 1)],
        );
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn promoted_aha_uses_only_the_preceding_trailblazer_performance_for_true_damage() {
    for (promoted, extra) in [(false, 0.), (true, 0.), (true, 70.)] {
        let mut s = elation_scene(
            vec![
                (unit(TRAILBLAZER, 100.), Front),
                (unit(UnitId(1), 90.), Front),
            ],
            2,
            false,
        );
        let mut tb = build(S2);
        tb.initial_energy = Some(160.);
        let aha = elation_build(UnitId(1), 151122);
        s.install_lineup(&[tb, aha], elation_team(1.)).unwrap();
        if promoted {
            s.mechanics.triggers.push(Trigger::new(
                TRAILBLAZER,
                BattleEvent::BattleStart,
                vec![Effect::GainBanger { amount: extra }],
            ));
            let effect = war_buff(&mut s, AHA_MANIFOLD, &[]);
            s.mechanics.triggers.push(Trigger::new(
                UnitId(1),
                BattleEvent::BattleStart,
                vec![effect],
            ));
        }
        s.max_actions = if promoted { 3 } else { 2 };
        let r = play(&s, &[(0, Ultimate, Some(UnitId(1)))]);
        close(r.elapsed_av, 0.);
        let hits = |id: UnitId| {
            r.events
                .iter()
                .filter(|e| e.kind == "damage" && e.actor == EventId::Unit(id))
                .map(|e| e.amount.unwrap())
                .collect::<Vec<_>>()
        };
        let opening = hits(TRAILBLAZER);
        let finale = hits(UnitId(1));
        if promoted {
            assert_eq!(opening.len(), 10);
            let points = (20.0_f64 + extra).max(30.);
            let total = opening.iter().sum::<f64>();
            // 一星前台强度 150，独立修正 50%，天赋欢愉度 20%，升格三倍。
            close(
                total,
                220. * 1.5 * 1.5 * 3. * 1.2 * (1. + 5. * points / (240. + points)),
            );
            assert_eq!(finale.len(), 4, "{finale:?}");
            for amount in &finale[2..] {
                close(*amount, opening.iter().sum::<f64>() * 0.2 / 2.);
            }
        } else {
            assert!(opening.is_empty());
            assert_eq!(finale.len(), 2);
        }
    }
}

#[test]
fn attack_conversion_counts_only_completed_two_hundred_point_intervals() {
    let damage = |attack| {
        let mut s = elation_scene(vec![(unit(TRAILBLAZER, 100.), Front)], 1, true);
        s.allies[0].stats.attack = attack;
        s.mechanics.base_attack.insert(TRAILBLAZER, attack);
        let mut b = build(BASE);
        b.traces.b1 = true;
        s.install_lineup(&[b], elation_team(500.)).unwrap();
        enemy_loss(&simulate(&s, 42).unwrap(), 0)
    };
    let base = damage(1000.);
    for (attack, multiplier) in [
        (1199., 1.),
        (1200., 1.1),
        (1399., 1.1),
        (1400., 1.2),
        (2200., 1.6),
        (3000., 1.6),
    ] {
        close(damage(attack), base * multiplier);
    }
}

#[test]
fn technique_has_one_shared_roll_for_the_whole_party() {
    let mut b = build(BASE);
    b.technique = true;
    let s = solo(b, Front, 1, 1.);
    let mut seen = [false; 2];
    for seed in 0..32 {
        let r = simulate(&s, seed).unwrap();
        let buffs = |id| {
            ["trailblazer_elation/small", "trailblazer_elation/big"]
                .map(|name| state(&r, id).modifiers.iter().any(|m| m.id == name))
        };
        let marks = buffs(TRAILBLAZER);
        assert_ne!(marks[0], marks[1]);
        assert_eq!(marks, buffs(UnitId(1)));
        seen[usize::from(marks[1])] = true;
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn front_and_back_punchline_gain_is_per_attack_not_per_enemy() {
    for row in [Front, Back] {
        for (stars, amount) in [(1, 3.), (2, 4.), (3, 6.)] {
            let mut b = build(S2);
            b.stars = stars;
            let mut s = solo(b, row, 4, if row == Front { 90. } else { 145. });
            s.max_actions = 2;
            let r = play(
                &s,
                if row == Front {
                    &[(0, Skill, None)]
                } else {
                    &[]
                },
            );
            #[cfg(feature = "diagnostics")]
            close(
                r.events
                    .iter()
                    .find(|e| e.kind == "aha_moment_start")
                    .unwrap()
                    .amount
                    .unwrap(),
                if row == Front { 1. + amount } else { 4. },
            );
            assert!(enemy_loss(&r, 0) > amount);
        }
    }
}

#[test]
fn self_ultimate_uses_each_rank_bonus_and_consumes_the_ready_echo() {
    for (rank, base, bonus) in [
        (0, 220., 1.),
        (1, 220., 1.),
        (2, 220., 1.12),
        (4, 231., 1.12 * 1.1),
        (6, 242., 1.12 * 1.1),
    ] {
        let mut b = build(BASE);
        b.eidolons = rank;
        b.initial_energy = Some(120.);
        let mut s = solo(b, Front, 1, 1.);
        s.max_actions = 3;
        let r = play(&s, &[(0, Skill, None), (0, Ultimate, Some(TRAILBLAZER))]);
        let skill = play(
            &{
                let mut one = s.clone();
                one.max_actions = 1;
                one
            },
            &[(0, Skill, None)],
        );
        close(
            enemy_loss(&r, 0) - enemy_loss(&skill, 0),
            base * bonus * (1. + 100. / 260.),
        );
        assert!(!state(&r, TRAILBLAZER)
            .modifiers
            .iter()
            .any(|m| m.id == "trailblazer_elation/echo"));
        close(state(&r, TRAILBLAZER).energy, 20.);
        #[cfg(feature = "diagnostics")]
        {
            let last = r
                .events
                .iter()
                .rev()
                .find(|e| e.kind == "banger" && e.actor == EventId::Unit(TRAILBLAZER))
                .unwrap()
                .amount
                .unwrap();
            close(last, if rank == 0 { 50. } else { 52. });
        }
    }
}

#[test]
fn auto_checks_advanced_reserve_after_the_two_point_threshold() {
    for id in [BASE, 8010, S2] {
        let mut s = solo(build(id), Front, 1, 1.);
        assert_eq!(s.mechanics.ultimate_priority[&TRAILBLAZER], 20);
        s.ally_skill_points.initial = 2;
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 1);
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AdvancedReserve);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 3);
    }
}
#[test]
fn auto_ultimate_compares_output_tags_and_adds_the_season_draw() {
    for (id, row, recipient) in [
        (BASE, Front, 2),
        (8010, Front, 2),
        (S2, Front, 1),
        (S2, Back, 1),
    ] {
        let mut b = build(id);
        b.initial_energy = Some(160.);
        let mut other = unit(UnitId(2), 1.);
        // 两个本体用相反的攻击力顺序，400 分并列时都应选后一个。
        other.stats.attack = if id == 8010 { 1. } else { 100. };
        let mut s = elation_scene(
            vec![
                (unit(TRAILBLAZER, 100.), row),
                (unit(UnitId(1), 1.), Front),
                (other, Front),
            ],
            1,
            id != S2,
        );
        let mut team = elation_team(1.);
        for (target, weight) in [(1, 1.), (2, 0.)] {
            team.scores.insert(
                UnitId(target),
                AllyScore {
                    damage_carry: 100.,
                    carry_weight: weight,
                    ..Default::default()
                },
            );
        }
        s.install_lineup_with_fixed_allies(&[b], team).unwrap();
        assert_eq!(
            s.mechanics.ultimate_priority[&TRAILBLAZER],
            if row == Back { 10 } else { 20 }
        );
        let r = simulate(&s, 42).unwrap();
        assert!(
            state(&r, UnitId(recipient))
                .modifiers
                .iter()
                .any(|m| m.id == "trailblazer_elation/crit_damage"),
            "{id} {row:?}"
        );
    }
}
#[test]
fn automatic_elation_ultimate_prefers_the_later_tied_carry_across_formations() {
    for (caster, first, last) in [(2, 0, 1), (0, 1, 3), (2, 1, 3)] {
        for high_attack in [first, last] {
            let party = (0..4)
                .map(|i| {
                    let mut u = unit(UnitId(i), if i == caster { 100. } else { 1. });
                    if i == high_attack {
                        u.stats.attack = 100.;
                    }
                    (u, Front)
                })
                .collect();
            let mut s = elation_scene(party, 1, true);
            let mut b = elation_build(UnitId(caster), BASE);
            b.initial_energy = Some(160.);
            let mut team = elation_team(1.);
            for i in [first, last] {
                team.scores.insert(
                    UnitId(i),
                    AllyScore {
                        damage_carry: 100.,
                        ..Default::default()
                    },
                );
            }
            s.install_lineup_with_fixed_allies(&[b], team).unwrap();
            let r = simulate(&s, 42).unwrap();
            assert!(state(&r, UnitId(last))
                .modifiers
                .iter()
                .any(|m| m.id == "trailblazer_elation/crit_damage"));
        }
    }
}

#[test]
fn automatic_reserves_the_last_skill_point_but_manual_can_spend_it() {
    let mut s = solo(build(BASE), Front, 2, 1.);
    s.ally_skill_points.initial = 1;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 2);
    let manual = play(&s, &[(0, Skill, None)]);
    assert_eq!(manual.ally_skill_points, 0);
    assert!(enemy_loss(&manual, 1) > 0.);
}

#[test]
fn promoted_pair_continues_on_a_fresh_wave_after_the_first_target_dies() {
    let mut s = elation_scene(
        vec![
            (unit(TRAILBLAZER, 100.), Front),
            (unit(UnitId(1), 90.), Front),
        ],
        2,
        false,
    );
    let next = s.waves[0].pop().unwrap();
    s.waves[0][0].initial_hp = 1.;
    s.waves.push(vec![next]);
    let mut tb = build(S2);
    tb.initial_energy = Some(160.);
    s.install_lineup(&[tb, elation_build(UnitId(1), 151122)], elation_team(1.))
        .unwrap();
    let effect = war_buff(&mut s, AHA_MANIFOLD, &[]);
    s.mechanics.triggers.push(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![effect],
    ));
    s.max_actions = 3;
    let r = play(&s, &[(0, Ultimate, Some(UnitId(1)))]);
    close(state(&r, UnitId(2)).hp, 0.);
    close(r.elapsed_av, 0.);
    assert!(enemy_loss(&r, 1) > 0.);
}
