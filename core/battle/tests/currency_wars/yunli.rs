//! 云璃。攻击力 10，默认关闭暴击、幸运一击和行迹。
use super::{add_elements, build_at, enemy_loss, play, quantum_scene};
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const YUNLI: UnitId = UnitId(0);

const BASE: u32 = 1221;
const S2: u32 = 122102;
fn build(id: u32) -> CharacterBuild {
    build_at(YUNLI, id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(YUNLI, 100.), row), (unit(UnitId(1), 1.), Front)],
        n,
    );
    s.ally_skill_points.initial = 2;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
    }
    add_elements(&mut s, &[Element::Imaginary, Element::Physical]);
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
fn attack(s: &mut Scenario, i: usize, effects: Vec<Effect>) {
    let f = &mut s.waves[0][i];
    f.stats.speed = 200.;
    f.actions = vec![action("incoming", effects)];
    s.max_actions = 30;
    s.max_av = 51.;
}
fn sum(r: &BattleResult, n: usize) -> f64 {
    (0..n).map(|i| enemy_loss(r, i)).sum()
}
fn slot(i: usize) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: Front,
                slot: i,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(10., Target::ContextTarget)],
    }
}
#[test]
fn manual_basic_and_skill_targeting_healing_and_costs_across_all_ranks() {
    for rank in 0..=6 {
        let mut s = raw(Front, 4);
        s.allies[0].initial_hp = 300.;
        let mut b = build(BASE);
        b.eidolons = rank;
        let s = install(s, b);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let _ = super::next_decision(&mut session);
        let fork = session.fork().unwrap();
        let left = super::play_steps(&s, session, &[(0, Basic, Some(UnitId(5)))]);
        let right = super::play_steps(&s, fork, &[(0, Skill, Some(UnitId(3)))]);
        close(enemy_loss(&left, 3), if rank >= 3 { 11. } else { 10. });
        close(enemy_loss(&left, 1), 0.);
        let main = if rank >= 5 { 13.2 } else { 12. };
        for (i, x) in [main / 2., main, main / 2., 0.].into_iter().enumerate() {
            close(enemy_loss(&right, i), x);
        }
        close(state(&left, YUNLI).hp, 300.);
        close(
            state(&right, YUNLI).hp,
            if rank >= 5 { 525.7 } else { 503. },
        );
        close(state(&left, YUNLI).energy, 20.);
        close(state(&right, YUNLI).energy, 30.);
        assert_eq!(left.ally_skill_points, 3);
        assert_eq!(right.ally_skill_points, 1);
    }
}
#[test]
fn separate_attacks_grant_energy_but_share_a_pending_counter() {
    for groups in [1, 2, 3] {
        let mut s = raw(Front, 4);
        let burst = Effect::AttackInstance {
            effects: vec![damage(1., Target::AllEnemies); 3],
        };
        attack(&mut s, 2, vec![burst; groups]);
        let r = simulate(&install(s, build(BASE)), 42).unwrap();
        let n = groups as f64;
        close(state(&r, YUNLI).hp, 1000. - 3. * n);
        close(state(&r, YUNLI).energy, 15. * n + 5.);
        for (i, x) in [0., 6., 12., 6.].into_iter().enumerate() {
            close(enemy_loss(&r, i), x);
        }
    }
}
#[test]
fn ally_only_damage_without_parry_does_not_counter() {
    let mut s = raw(Front, 2);
    attack(&mut s, 0, vec![slot(1)]);
    let r = simulate(&install(s, build(BASE)), 42).unwrap();
    close(state(&r, UnitId(1)).hp, 990.);
    close(state(&r, YUNLI).energy, 0.);
    close(sum(&r, 2), 0.);
}
fn parry(mut b: CharacterBuild, effects: Vec<Effect>) -> BattleResult {
    let mut s = raw(Front, 1);
    if b.eidolons == 6 {
        s.allies[0].stats.crit_rate = 1.;
    }
    attack(&mut s, 0, effects);
    b.initial_energy = Some(120.);
    play(&install(s, b), &[(0, Ultimate, None)])
}
#[test]
fn parry_remains_until_cull_executes_without_queuing_a_second_counter() {
    let r = parry(
        build(BASE),
        vec![
            Effect::AttackInstance {
                effects: vec![slot(0); 3]
            };
            2
        ],
    );
    close(enemy_loss(&r, 0), 22. + 6. * 7.2);
    close(state(&r, YUNLI).hp, 940.);
}
#[test]
fn missed_parry_slashes_and_sixth_eidolon_converts_enemy_support_to_cull() {
    for rank in [0, 1, 3, 5, 6] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let r = parry(
            b,
            vec![Effect::Energy {
                amount: 0.,
                target: Target::SelfUnit,
            }],
        );
        let main = if rank >= 3 { 23.76 } else { 22. };
        let expected = if rank == 6 {
            (main + 9. * 7.776) * 1.2 * 1.2 * 3.08
        } else if rank > 0 {
            main * 1.2
        } else {
            main
        };
        close(enemy_loss(&r, 0), expected);
    }
}
#[test]
fn ultimate_spends_half_the_maximum_and_cannot_repeat_during_parry() {
    let mut b = build(BASE);
    b.initial_energy = Some(240.);
    let mut s = raw(Front, 1);
    s.max_actions = 2;
    let s = install(s, b);
    close(s.allies[0].max_energy, 240.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let first = super::next_decision(&mut session);
    let ult = first
        .legal
        .iter()
        .find(|op| s.allies[op.actor].actions[op.action].kind == Ultimate)
        .unwrap()
        .clone();
    session.submit(first.id, Some(ult)).unwrap();
    let d = super::next_decision(&mut session);
    assert!(d
        .legal
        .iter()
        .all(|op| s.allies[op.actor].actions[op.action].kind != Ultimate));
    close(super::observed(&d, YUNLI).energy, 125.);
}
#[test]
fn forced_taunt_overrides_high_ally_weight() {
    let mut b = build(BASE);
    b.initial_energy = Some(120.);
    let mut s = raw(Front, 1);
    s.allies[1].stats.taunt = 1e6;
    attack(&mut s, 0, vec![damage(10., Target::EnemyRandomTaunt)]);
    let r = play(&install(s, b), &[(0, Ultimate, None)]);
    close(state(&r, UnitId(1)).hp, 1000.);
    close(state(&r, YUNLI).hp, 990.);
    close(enemy_loss(&r, 0), 65.2);
}
#[test]
fn parry_trace_ignores_control_and_reduces_incoming_damage() {
    let mut s = raw(Front, 1);
    let mut b = build(BASE);
    b.initial_energy = Some(120.);
    b.traces.b2 = true;
    let lock = restrict_turn(&mut s, "lock", Permission::Action, Target::AllEnemies, None);
    attack(&mut s, 0, vec![lock, damage(100., Target::AllEnemies)]);
    let r = play(&install(s, b), &[(0, Ultimate, None)]);
    close(state(&r, YUNLI).hp, 920.);
    assert!(state(&r, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("/lock")));
    assert!(!state(&r, YUNLI)
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("/lock")));
    close(enemy_loss(&r, 0), 65.2);
}
#[test]
fn technique_culls_without_paying_energy_or_using_a_natural_turn() {
    let mut b = build(BASE);
    b.technique = true;
    let r = play(&install(raw(Front, 1), b), &[]);
    close(enemy_loss(&r, 0), 65.2 * 1.8);
    close(r.elapsed_av, 0.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn dead_attacker_retargets_a_living_enemy_on_either_row() {
    for row in [Front, Back] {
        let mut s = raw(row, 2);
        attack(
            &mut s,
            0,
            vec![
                damage(1., Target::AllEnemies),
                damage(200000., Target::SelfUnit),
            ],
        );
        let r = simulate(&install(s, build(S2)), 42).unwrap();
        close(state(&r, UnitId(2)).hp, 0.);
        assert!(enemy_loss(&r, 1) > 0.);
    }
}

#[test]
fn front_replaces_ultimate_coefficients_at_each_star() {
    for (stars, power, main) in [(1, 1.25, 3.), (2, 2., 3.75), (3, 2.75, 5.4), (4, 3.5, 8.4)] {
        let mut b = build(S2);
        b.stars = stars;
        let r = parry(b, vec![slot(0)]);
        close(enemy_loss(&r, 0), 10. * power * 2.75 * main * 3.);
    }
}
#[test]
fn rear_ultimate_immediately_culls_with_no_parry_and_no_sp() {
    for (stars, power, main, extra) in [
        (1, 1.25, 6., 2.4),
        (2, 2., 7.5, 3.),
        (3, 2.75, 10.8, 4.32),
        (4, 3.5, 16.8, 6.72),
    ] {
        let mut b = build(S2);
        b.stars = stars;
        b.initial_energy = Some(120.);
        let s = install(raw(Back, 1), b);
        close(s.allies[0].max_energy, 120.);
        let r = play(&s, &[]);
        close(enemy_loss(&r, 0), 13. * power * 2.75 * (main + 6. * extra));
        close(state(&r, YUNLI).energy, 0.);
        close(r.elapsed_av, 0.);
        assert_eq!(r.ally_skill_points, 2);
    }
}
#[test]
fn back_consumes_one_opening_charge_then_only_gains_energy() {
    for attacks in [1, 2, 3] {
        let mut s = raw(Back, 3);
        attack(&mut s, 1, vec![damage(1., Target::AllEnemies); 3]);
        s.max_av = 50. * f64::from(attacks) + 1.;
        s.allies[1].stats.speed = 1.;
        let r = simulate(&install(s, build(S2)), 42).unwrap();
        close(state(&r, UnitId(1)).hp, 1000. - 3. * f64::from(attacks));
        close(state(&r, YUNLI).energy, 15. * f64::from(attacks));
        let center = 13. * 1.25 * 2.75 * 2.4;
        for (i, x) in [center / 2., center, center / 2.].into_iter().enumerate() {
            close(enemy_loss(&r, i), x);
        }
    }
}
#[test]
fn rear_ultimate_restores_charges_up_to_three() {
    for stars in [1, 3] {
        let run = |count: usize| {
            let mut b = build(S2);
            b.stars = stars;
            b.initial_energy = Some(120.);
            let mut s = raw(Back, 1);
            attack(&mut s, 0, vec![slot(0)]);
            s.max_av = 50. * count as f64 + 1.;
            let r = simulate(&install(s, b), 42).unwrap();
            enemy_loss(&r, 0)
        };
        let start = run(0);
        let counter = run(1) - start;
        assert!(counter > 0.);
        close(run(3) - start, 3. * counter);
        close(run(4), run(3));
    }
}
#[test]
fn rear_eidolon_adds_three_bounces_and_independent_multipliers() {
    let run = |rank| {
        let mut b = build(S2);
        b.eidolons = rank;
        b.initial_energy = Some(120.);
        let r = simulate(&install(raw(Back, 1), b), 42).unwrap();
        enemy_loss(&r, 0)
    };
    let first = run(0) * 1.2 * (6. + 9. * 2.4) / (6. + 6. * 2.4);
    close(run(1), first * 2.8 / 2.75);
    close(run(3), first * 1.08 * 2.9 / 2.75);
    close(run(5), first * 1.16 * 3. / 2.75);
}
#[test]
fn sixth_eidolon_adds_energy_once_per_attack_not_per_recipient() {
    for (rank, gain) in [(0, 5.), (6, 8.)] {
        let mut s = raw(Back, 3);
        let mut b = build(S2);
        b.eidolons = rank;
        s.allies[1].stats.speed = 500.;
        s.allies[1].actions = vec![action("hit", vec![damage(2., Target::AllEnemies); 3])];
        let r = play(&install(s, b), &[(1, Basic, None)]);
        close(state(&r, YUNLI).energy, gain);
    }
}
#[test]
fn equipment_only_amplifies_yunlis_follow_ups_and_caps_at_three_items() {
    for row in [Front, Back] {
        let counter = |items| {
            let mut b = build(S2);
            b.equipment_ids = vec![353005; items];
            let mut s = raw(row, 1);
            attack(&mut s, 0, vec![damage(1., Target::AllEnemies)]);
            enemy_loss(&simulate(&install(s, b), 42).unwrap(), 0)
        };
        let base = counter(0);
        assert!(base > 0.);
        for (items, ratio) in [(1, 1.2), (2, 1.5), (3, 2.), (4, 2.)] {
            close(counter(items), base * ratio);
        }
    }
    let basic = |items| {
        let mut b = build(S2);
        b.equipment_ids = vec![353005; items];
        enemy_loss(
            &play(&install(raw(Front, 1), b), &[(0, Basic, Some(UnitId(2)))]),
            0,
        )
    };
    close(basic(0), basic(3));
}
#[test]
fn fifth_star_fails_without_leaving_any_counter_or_bonus() {
    for row in [Front, Back] {
        let mut s = raw(row, 2);
        let mut b = build(S2);
        b.stars = 5;
        super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        });
    }
}

fn mixed(gear: usize, own: usize, reverse: bool, rank: u8) -> Scenario {
    let mut s = raw(Back, 3);
    let mut y = build(S2);
    y.equipment_ids = vec![353005; own];
    y.eidolons = rank;
    let mut moon = build_at(UnitId(1), 121302, Some(0.));
    moon.equipment_ids = vec![353005; gear];
    moon.eidolons = rank;
    s.allies[1].stats.speed = 120.;
    let mut party = [moon, y];
    if reverse {
        party.reverse();
    }
    s.install_lineup(&party, TeamBuild::default()).unwrap();
    s
}

#[test]
fn back_yunli_scales_the_attackers_damage_using_their_own_items() {
    let total = |gear, own| {
        let r = simulate(&mixed(gear, own, false, 0), 42).unwrap();
        sum(&r, 3)
    };
    let base = total(0, 0);
    assert!(base > 0.);
    for (gear, bonus) in [(0, 1.), (1, 1.05), (2, 1.1), (3, 1.2)] {
        close(total(gear, 0), base * bonus);
        close(total(gear, 3), base * bonus);
    }
}

#[test]
fn mixed_party_replays_with_identical_energy_and_targets_in_both_orders() {
    for rank in 0..=6 {
        let run = |reverse| {
            let mut s = mixed(1, 2, reverse, rank);
            attack(&mut s, 1, vec![damage(1., Target::AllEnemies); 2]);
            s.max_av = 101.;
            let r = simulate(&s, 42).unwrap();
            assert!(r.actions >= 3);
            assert!(state(&r, YUNLI).energy > 0.);
            assert_eq!(r.ally_skill_points, 0);
            r
        };
        let left = run(false);
        let right = run(true);
        for id in [UnitId(1), YUNLI, UnitId(2), UnitId(3), UnitId(4)] {
            close(state(&left, id).hp, state(&right, id).hp);
            close(state(&left, id).energy, state(&right, id).energy);
        }
        assert_eq!(left.ally_skill_points, right.ally_skill_points);
    }
}

#[test]
fn back_yunli_does_not_take_a_natural_turn_or_charge_on_idle() {
    let mut s = raw(Back, 1);
    s.allies[1].stats.speed = 10.;
    s.allies[1].actions = vec![idle()];
    s.waves[0][0].stats.speed = 20.;
    s.waves[0][0].actions = vec![idle()];
    s.max_actions = 3;
    let r = simulate(&install(s, build(S2)), 42).unwrap();
    close(state(&r, YUNLI).energy, 0.);
    close(r.elapsed_av, 1000.);
    close(enemy_loss(&r, 0), 0.);
}

#[test]
fn parry_times_out_at_the_end_of_an_ally_turn_before_the_next_attacker() {
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 300.;
    s.allies[1].actions = vec![idle()];
    attack(&mut s, 0, vec![damage(1., Target::AllEnemies)]);
    let mut b = build(BASE);
    b.initial_energy = Some(120.);
    let r = play(&install(s, b), &[(0, Ultimate, None), (1, Basic, None)]);
    close(enemy_loss(&r, 0), 22. + 12.);
}
#[test]
fn two_missed_windows_with_the_trace_convert_the_second_slash_into_cull() {
    for trace in [false, true] {
        let mut s = raw(Front, 1);
        s.allies[1].stats.speed = 300.;
        s.allies[1].actions = vec![idle()];
        s.max_actions = 20;
        s.max_av = 70.;
        let mut b = build(BASE);
        b.traces.b1 = trace;
        b.initial_energy = Some(240.);
        let s = install(s, b);
        let mut fight = BattleSession::new(&s, 42).unwrap();
        for actor in [0, 1, 0, 1] {
            let d = super::next_decision(&mut fight);
            let op = d.legal.iter().find(|op| op.actor == actor).unwrap().clone();
            fight.submit(d.id, Some(op)).unwrap();
        }
        let r = super::play_steps(&s, fight, &[]);
        close(enemy_loss(&r, 0), 44. + if trace { 43.2 } else { 0. });
    }
}

#[test]
fn implants_and_stale_template_counts_do_not_amplify_counters() {
    for row in [Front, Back] {
        let run = |gear: Vec<u32>, stale| {
            let mut s = raw(row, 1);
            if stale {
                s.mechanics
                    .dynamic_values
                    .entry(YUNLI)
                    .or_default()
                    .insert(CURRENCY_WARS_NORMAL_EQUIPMENT_COUNT.into(), 3.);
            }
            let mut b = build(S2);
            b.equipment_ids = gear;
            attack(&mut s, 0, vec![damage(10., Target::AllEnemies)]);
            enemy_loss(&simulate(&install(s, b), 42).unwrap(), 0)
        };
        let base = run(vec![], false);
        close(run(vec![353508, 353201], false), base);
        close(run(vec![353508, 353005, 353201], true), 1.2 * base);
        close(run(vec![], true), base);
    }
}
#[test]
fn repeated_enemy_turns_each_allow_a_new_counter() {
    let mut s = raw(Front, 1);
    attack(&mut s, 0, vec![damage(5., Target::AllEnemies); 2]);
    s.waves[0][0].stats.speed = 300.;
    s.max_av = 70.;
    let r = simulate(&install(s, build(BASE)), 42).unwrap();
    close(enemy_loss(&r, 0), 24.);
    close(state(&r, YUNLI).energy, 40.);
}
#[test]
fn attack_trace_buffs_the_counter_and_the_next_skill() {
    let mut s = raw(Front, 1);
    attack(&mut s, 0, vec![damage(500., Target::AllEnemies)]);
    s.waves[0][0].stats.speed = 150.;
    s.max_av = 101.;
    let mut b = build(BASE);
    b.traces.b3 = true;
    let r = play(&install(s, b), &[(0, Skill, Some(UnitId(2)))]);
    close(enemy_loss(&r, 0), 2. * 12. * 1.3);
    close(state(&r, YUNLI).hp, 500. + 200. + 0.3 * 13.);
}
#[test]
fn automatic_front_prefers_the_center_and_falls_back_to_basic_without_sp() {
    for sp in [0, 2] {
        let mut s = raw(Front, 3);
        s.ally_skill_points.initial = sp;
        let r = simulate(&install(s, build(BASE)), 42).unwrap();
        if sp == 0 {
            close(sum(&r, 3), 10.);
        } else {
            close(enemy_loss(&r, 1), 12.);
            close(sum(&r, 3), 24.);
        }
    }
}

#[test]
fn extra_cast_during_parry_does_not_start_a_new_turn() {
    for extra in [false, true] {
        let mut s = raw(Front, 1);
        s.allies[1].stats.speed = 120.;
        s.allies[1].initial_energy = 100.;
        let mut ult = action(
            "ult",
            if extra {
                vec![Effect::RequestAreaSkill {
                    action: "area".into(),
                }]
            } else {
                idle().effects
            },
        );
        ult.kind = Ultimate;
        ult.energy_cost = 100.;
        let mut skill = action("area", vec![damage(1., Target::AllEnemies)]);
        skill.kind = Skill;
        s.allies[1].actions.extend([skill, ult]);
        let mut b = build(BASE);
        b.initial_energy = Some(120.);
        let mut s = install(s, b);
        s.max_av = 90.;
        s.max_actions = 10;
        let r = play(
            &s,
            &[(1, Basic, None), (0, Ultimate, None), (1, Ultimate, None)],
        );
        assert!(
            state(&r, YUNLI)
                .modifiers
                .iter()
                .any(|m| m.id == "yunli.parry"),
            "extra={extra}"
        );
        close(enemy_loss(&r, 0), if extra { 1. } else { 0. });
    }
}

#[test]
fn automatic_reserve_and_ultimate_order_follow_the_active_row() {
    for id in [BASE, S2] {
        let mut s = raw(Front, 3);
        s.ally_skill_points.initial = 1;
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let s = install(s, build(id));
        assert_eq!(s.mechanics.ultimate_priority[&YUNLI], 10);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 2);
    }
    let back = install(raw(Back, 3), build(S2));
    assert_eq!(back.mechanics.ultimate_priority[&YUNLI], 50);
}
