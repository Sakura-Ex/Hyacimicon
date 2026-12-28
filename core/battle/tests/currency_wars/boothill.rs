//! 056 波提欧。攻击力 10、削韧单位 10，单独核对对峙双方、六段射击和击破结算。
use super::{
    add_elements, build_at, enemy_loss as loss, next_decision, play, play_steps, quantum_scene,
};
use crate::common::*;
use battle_core::{
    content::*,
    decision::{Decision, DecisionPoint, Operation},
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;

const B: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const E: UnitId = UnitId(2);
const OTHER: UnitId = UnitId(3);
const BASE: u32 = 1315;
const S2: u32 = 131502;
fn build(id: u32) -> CharacterBuild {
    let mut b = build_at(B, id, Some(0.));
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    b
}
fn raw(gauge: f64, weak: bool) -> Scenario {
    let mut s = quantum_scene(vec![(unit(B, 100.), Front), (unit(A, 1.), Front)], 2);
    add_elements(&mut s, &[Element::Physical]);
    for foe in &mut s.waves[0] {
        foe.stats.toughness_broken = gauge == 0.;
        s.mechanics
            .max_toughness
            .insert(foe.id, if gauge == 0. { 500. } else { gauge });
        s.mechanics.toughness.insert(foe.id, gauge);
        s.mechanics.natural_weaknesses.insert(
            foe.id,
            if weak {
                vec![Element::Physical]
            } else {
                vec![]
            },
        );
    }
    s.ally_skill_points.initial = 3;
    s.max_av = 150.;
    s.max_actions = 8;
    s
}
fn setup(mut s: Scenario, b: CharacterBuild, t: TeamBuild) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], t).unwrap();
    s
}
fn scene(b: CharacterBuild) -> Scenario {
    setup(raw(500., true), b, TeamBuild::default())
}
fn op(s: &Scenario, d: &Decision, kind: ActionKind) -> Operation {
    d.legal
        .iter()
        .find(|o| o.actor == 0 && s.allies[0].actions[o.action].kind == kind)
        .unwrap_or_else(|| panic!("missing {kind:?} in {:?}", d.legal))
        .clone()
}
#[test]
fn basic_hits_one_target_and_restores_a_point() {
    let r = play(&scene(build(BASE)), &[(0, Basic, Some(OTHER))]);
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 9.);
    close(state(&r, OTHER).toughness, 490.);
    close(state(&r, B).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn standoff_continues_the_turn_locks_only_the_mark_and_rejects_retargeting() {
    for id in [BASE, S2] {
        let s = scene(build(id));
        let mut session = BattleSession::new(&s, 42).unwrap();
        let first = next_decision(&mut session);
        session
            .submit_targeted(first.id, op(&s, &first, Skill), OTHER)
            .unwrap();
        let second = next_decision(&mut session);
        close(first.observation.now, second.observation.now);
        assert_eq!(second.observation.ally_skill_points, 2);
        assert_eq!(second.legal.len(), 1);
        let shot = op(&s, &second, Basic);
        assert!(session.submit_targeted(second.id, shot.clone(), E).is_err());
        session.submit_targeted(second.id, shot, OTHER).unwrap();
        let r = play_steps(&s, session, &[]);
        close(loss(&r, 0), 0.);
        close(
            state(&r, OTHER).toughness,
            if id == BASE { 480. } else { 450. },
        );
        close(state(&r, B).energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
        if id == BASE {
            close(loss(&r, 1), 22. * 1.3 * 0.9);
        }
    }
}
#[test]
fn ultimate_implants_physical_weakness_before_damage_and_delays_only_its_target() {
    let mut b = build(BASE);
    b.initial_energy = Some(115.);
    let mut s = setup(raw(500., false), b, TeamBuild::default());
    s.max_actions = 1;
    let r = play(&s, &[(0, Ultimate, Some(OTHER))]);
    close(state(&r, B).energy, 5.);
    close(loss(&r, 1), 36.);
    close(state(&r, OTHER).toughness, 470.);
    close(state(&r, E).toughness, 500.);
    close(
        state(&r, OTHER).remaining_distance - state(&r, E).remaining_distance,
        4000.,
    );
}
#[test]
fn first_standoff_after_technique_implants_weakness() {
    for tech in [true, false] {
        let mut b = build(BASE);
        b.technique = tech;
        let s = setup(raw(500., false), b, TeamBuild::default());
        let r = play(&s, &[(0, Skill, Some(E)), (0, Basic, Some(E))]);
        close(state(&r, E).toughness, if tech { 480. } else { 500. });
    }
}
#[test]
fn holding_duel_does_not_force_ultimate_onto_the_same_enemy() {
    let mut b = build(BASE);
    b.initial_energy = Some(115.);
    let s = scene(b);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut d = next_decision(&mut session);
    while d.point == DecisionPoint::Insert {
        session.submit(d.id, None).unwrap();
        d = next_decision(&mut session);
    }
    session
        .submit_targeted(d.id, op(&s, &d, Skill), OTHER)
        .unwrap();
    let insert = next_decision(&mut session);
    assert_eq!(insert.point, DecisionPoint::Insert);
    session
        .submit_targeted(insert.id, op(&s, &insert, Ultimate), E)
        .unwrap();
    let r = play_steps(&s, session, &[(0, Basic, Some(OTHER))]);
    close(state(&r, E).toughness, 470.);
    close(state(&r, OTHER).toughness, 480.);
    close(loss(&r, 0), 36.);
}
#[test]
fn duel_expires_before_the_third_normal_turn() {
    let mut s = scene(build(BASE));
    s.max_av = 301.;
    let r = play(
        &s,
        &[
            (0, Skill, Some(E)),
            (0, Basic, Some(E)),
            (0, Basic, Some(E)),
            (0, Basic, Some(OTHER)),
        ],
    );
    close(state(&r, E).toughness, 460.);
    close(state(&r, OTHER).toughness, 490.);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn every_rank_replays_without_mutating_the_template() {
    for id in [BASE, S2] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.technique = true;
            b.traces = Traces {
                b1: true,
                b2: true,
                b3: true,
            };
            let mut s = scene(b);
            s.max_actions = 18;
            s.max_av = 2200.;
            for e in &mut s.waves[0] {
                e.stats.speed = 85.;
            }
            let r = simulate(&s, 56).unwrap();
            assert_eq!(r.actions, 18);
            assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 56).unwrap()));
        }
    }
}

fn pocket(r: &BattleResult) -> f64 {
    state(r, B).dynamic_values[&"boothill/pocket".into()]
}
fn carry(n: u8) -> TeamBuild {
    TeamBuild {
        boothill_pocket: n,
        ..Default::default()
    }
}
fn fire(s: &Scenario) -> BattleResult {
    play(s, &[(0, Skill, Some(E)), (0, Basic, Some(E))])
}
#[test]
fn base_trickshots_scale_toughness_and_cap_the_bonus_at_sixteen_units() {
    for (count, bonus) in [(0, 0.), (1, 0.7), (2, 1.2), (3, 1.7)] {
        let r = fire(&setup(raw(500., true), build(BASE), carry(count)));
        close(state(&r, E).toughness, 480. - 10. * f64::from(count));
        for (maximum, value) in [(100., 600.), (160., 900.), (500., 900.)] {
            let mut s = raw(0., true);
            s.mechanics.max_toughness.insert(E, maximum);
            let r = fire(&setup(s, build(BASE), carry(count)));
            close(loss(&r, 0), 1.3 * (22. + value * bonus));
            close(pocket(&r), f64::from(count));
        }
    }
}
#[test]
fn season_two_toughness_is_fixed_and_the_talent_uses_each_star_cap() {
    for (stars, strength, cap, ratio, team) in [
        (1, 1., 160., 1.7, 0.05),
        (2, 1.6, 200., 2.125, 0.07),
        (3, 2.2, 240., 3.06, 0.09),
        (4, 2.8, 280., 4.76, 0.11),
    ] {
        for count in [0, 2, 99] {
            let mut b = build(S2);
            b.stars = stars;
            let r = fire(&setup(raw(500., true), b.clone(), carry(count)));
            close(state(&r, E).toughness, 450.);
            let mut high_hp = raw(0., true);
            high_hp.waves[0][0].stats.max_hp = 1e6;
            high_hp.waves[0][0].initial_hp = 1e6;
            let r = fire(&setup(high_hp, b, carry(count)));
            let extra = 50. * (2. + cap / 10.) * ratio * (1. + f64::from(count) * team);
            close(
                state(&r, E).accumulated_hp_loss,
                strength * 1.75 * 1.3 * (22. + extra),
            );
            close(loss(&r, 1), 0.);
        }
    }
}
#[test]
fn breaking_and_defeating_the_marked_enemy_grant_independent_stacks() {
    for (gauge, hp, expected) in [
        (500., 1., 1.),
        (10., 100000., 1.),
        (10., 60., 2.),
        (500., 100000., 0.),
    ] {
        let mut s = raw(gauge, true);
        s.waves[0][0].initial_hp = hp;
        let r = fire(&setup(s, build(BASE), carry(0)));
        close(pocket(&r), expected);
    }
}
#[test]
fn second_rank_refunds_once_even_for_two_awards_or_overflow() {
    let mut b = build(BASE);
    b.eidolons = 2;
    for count in [0, 3] {
        let mut s = raw(10., true);
        s.waves[0][0].initial_hp = 60.;
        let r = fire(&setup(s, b.clone(), carry(count)));
        close(pocket(&r), 3.);
        assert_eq!(r.ally_skill_points, 3);
    }
}
#[test]
fn victory_balance_can_seed_the_next_scene_without_mutating_the_first() {
    let battle = |count| {
        let mut s = raw(10., true);
        s.waves[0].pop();
        s.mechanics.toughness.remove(&OTHER);
        s.mechanics.max_toughness.remove(&OTHER);
        s.mechanics.natural_weaknesses.remove(&OTHER);
        s.mechanics.element_profiles.remove(&OTHER);
        s.waves[0][0].initial_hp = 60.;
        setup(s, build(S2), carry(count))
    };
    let s = battle(96);
    let r = fire(&s);
    assert_eq!(r.outcome, Outcome::Victory);
    close(pocket(&r), 98.);
    close(pocket(&fire(&s)), 98.);
    close(pocket(&fire(&battle(pocket(&r) as u8))), 99.);
}
#[test]
fn invalid_initial_pockets_leave_the_lineup_reusable() {
    for (id, limit) in [(BASE, 3), (S2, 99)] {
        let mut s = raw(500., true);
        if id == BASE {
            s.mechanics.currency_wars.clear();
        }
        let actions = s.allies[0].actions.len();
        assert!(s
            .install_lineup_with_fixed_allies(&[build(id)], carry(limit + 1))
            .is_err());
        assert_eq!(s.allies[0].actions.len(), actions);
        s.install_lineup_with_fixed_allies(&[build(id)], carry(limit))
            .unwrap();
        close(pocket(&fire(&s)), f64::from(limit));
    }
}
#[test]
fn only_the_duelist_can_use_the_marks_vulnerability() {
    let mut s = raw(500., true);
    s.allies[1].stats.speed = 90.;
    s.allies[1].actions = vec![action("test", vec![damage(10., Target::AllEnemies)])];
    let s = setup(s, build(BASE), carry(0));
    let r = play(
        &s,
        &[(0, Skill, Some(E)), (0, Basic, Some(E)), (1, Basic, None)],
    );
    close(loss(&r, 0) - loss(&r, 1), 22. * 1.3 * 0.9);
}
#[test]
fn taunt_only_redirects_the_marked_enemy_and_trace_reduces_outside_damage() {
    for (trace, expected) in [(false, 215.), (true, 185.)] {
        let mut b = build(BASE);
        b.traces.b2 = trace;
        let mut s = raw(500., true);
        s.allies[1].initial_hp = 500.;
        for (i, e) in s.waves[0].iter_mut().enumerate() {
            e.stats.speed = 90.;
            e.actions = vec![action(
                "enemy",
                vec![damage(
                    100.,
                    if i == 0 {
                        Target::EnemyRandomTaunt
                    } else {
                        Target::AllEnemies
                    },
                )],
            )];
        }
        let r = fire(&setup(s, b, carry(0)));
        close(state(&r, B).accumulated_hp_loss, expected);
        close(state(&r, A).accumulated_hp_loss, 100.);
    }
}

#[test]
fn automatic_standoff_fires_at_its_own_target_in_the_same_turn() {
    for id in [BASE, S2] {
        let s = scene(build(id));
        let r = simulate(&s, 56).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        let mut remaining = [state(&r, E).toughness, state(&r, OTHER).toughness];
        remaining.sort_by(f64::total_cmp);
        close(remaining[0], if id == BASE { 480. } else { 450. });
        close(remaining[1], 500.);
    }
}
#[test]
fn final_sixth_hits_break_exactly_full_gauges() {
    for (id, p, amount) in [(BASE, 0, 20.), (BASE, 1, 30.), (BASE, 2, 40.), (S2, 0, 50.)] {
        let r = fire(&setup(raw(amount, true), build(id), carry(p)));
        close(state(&r, E).toughness, 0.);
        assert_eq!(pocket(&r), f64::from(p + 1), "{id}, gauge {amount}");
    }
}
#[test]
fn phase_change_rewards_no_defeat_and_follows_the_phase_mark_policy() {
    for clear_modifiers in [false, true] {
        let mut s = raw(500., true);
        s.waves[0][0].initial_hp = 1.;
        s.mechanics.enemy_phases.insert(
            E,
            vec![EnemyPhase {
                max_hp: 100000.,
                toughness: Some(500.),
                clear_modifiers,
                ..Default::default()
            }],
        );
        s.max_av = 205.;
        let r = play(
            &setup(s, build(BASE), carry(0)),
            &[
                (0, Skill, Some(E)),
                (0, Basic, Some(E)),
                (0, Basic, Some(if clear_modifiers { OTHER } else { E })),
            ],
        );
        assert_eq!(state(&r, E).phase, 2);
        close(pocket(&r), 0.);
        close(
            state(&r, OTHER).toughness,
            if clear_modifiers { 490. } else { 500. },
        );
        close(
            state(&r, E).toughness,
            if clear_modifiers { 500. } else { 480. },
        );
    }
}
#[test]
fn a_teammate_breaking_the_mark_removes_the_lock_and_rewards_boothill() {
    let mut s = raw(30., true);
    s.max_av = 205.;
    s.allies[1].stats.speed = 90.;
    s.allies[1].actions = vec![action(
        "ally",
        vec![Effect::ElementalToughness {
            amount: 15.,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage: build(BASE).break_damage.unwrap(),
            target: Target::AllEnemies,
        }],
    )];
    let r = play(
        &setup(s, build(BASE), carry(0)),
        &[
            (0, Skill, Some(E)),
            (0, Basic, Some(E)),
            (1, Basic, None),
            (0, Basic, Some(OTHER)),
        ],
    );
    close(pocket(&r), 1.);
    close(state(&r, OTHER).toughness, 5.);
}
#[test]
fn sixth_rank_splash_uses_primary_toughness_even_when_the_neighbors_differ() {
    for maximum in [40., 300.] {
        let mut s = raw(0., true);
        s.mechanics.max_toughness.insert(OTHER, maximum);
        let mut b = build(BASE);
        b.eidolons = 6;
        let r = fire(&setup(s, b, carry(2)));
        close(loss(&r, 1), 900. * 1.87 * 0.7);
    }
}
#[test]
fn season_talent_level_and_fifth_rank_are_applied_before_star_scaling() {
    for (lvl, rank, factor, vulnerability) in
        [(1, 0, 0.85, 1.3), (10, 0, 1.7, 1.3), (10, 5, 1.87, 1.45)]
    {
        let mut b = build(S2);
        b.levels.talent = lvl;
        b.eidolons = rank;
        let r = fire(&setup(raw(0., true), b, carry(0)));
        let extra = 900. * factor * if rank == 5 { 1.05 } else { 1. };
        let direct = if rank == 5 { 24.2 } else { 22. };
        close(
            loss(&r, 0),
            (1.75 + f64::from(rank) * 0.05) * vulnerability * (direct + extra),
        );
    }
}
#[test]
fn zero_pockets_at_the_start_of_the_shot_do_not_spend_new_stacks() {
    let mut s = raw(20., true);
    s.mechanics.toughness.insert(E, 1.);
    let r = fire(&setup(s, build(BASE), carry(0)));
    close(pocket(&r), 1.);
    close(loss(&r, 0), (22. / 6. * (0.9 + 5.) + 200.) * 1.3);
}

#[test]
fn ultimate_break_before_the_shot_restores_normal_basic_and_target_choice() {
    let mut b = build(BASE);
    b.initial_energy = Some(115.);
    let s = setup(raw(30., true), b, carry(0));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut d = next_decision(&mut session);
    while d.point == DecisionPoint::Insert {
        session.submit(d.id, None).unwrap();
        d = next_decision(&mut session);
    }
    session
        .submit_targeted(d.id, op(&s, &d, Skill), OTHER)
        .unwrap();
    let insert = next_decision(&mut session);
    session
        .submit_targeted(insert.id, op(&s, &insert, Ultimate), OTHER)
        .unwrap();
    let r = play_steps(&s, session, &[(0, Basic, Some(E))]);
    close(pocket(&r), 1.);
    close(state(&r, E).toughness, 20.);
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn carried_pockets_scale_ally_break_without_boothill_acting() {
    for count in [0, 3, 99] {
        let mut s = raw(10., true);
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![action(
            "ally",
            vec![Effect::ElementalToughness {
                amount: 10.,
                element: Element::Physical,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage: build(BASE).break_damage.unwrap(),
                target: Target::AllEnemies,
            }],
        )];
        s.max_actions = 1;
        let r = play(&setup(s, build(S2), carry(count)), &[(1, Basic, None)]);
        close(loss(&r, 0), 150. * (1. + f64::from(count) * 0.05));
    }
}

#[test]
fn mark_binding_rejects_unknown_actions_and_modifiers_before_the_first_decision() {
    for (action, mark) in [
        ("unknown", "boothill/mark"),
        ("boothill/enhanced_basic", "unknown"),
    ] {
        let mut s = scene(build(BASE));
        s.mechanics
            .required_enemy_marks
            .get_mut(&B)
            .unwrap()
            .insert(action.into(), mark.into());
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn standoff_uses_the_leveled_enhanced_basic_and_each_talent_tier() {
    for (level, enhanced, talent, bonuses) in [
        (1, 1.1, 1, [0.35, 0.6, 0.85]),
        (4, 1.76, 7, [0.56875, 0.975, 1.38125]),
        (6, 2.2, 10, [0.7, 1.2, 1.7]),
    ] {
        let mut b = build(BASE);
        b.levels.basic = level;
        b.levels.skill = 1;
        b.levels.talent = talent;
        for (count, bonus) in std::iter::once(0.).chain(bonuses).enumerate() {
            let r = fire(&setup(raw(0., true), b.clone(), carry(count as u8)));
            close(loss(&r, 0), 1.15 * (10. * enhanced + 900. * bonus));
            close(pocket(&r), count as f64);
        }
    }
}

#[test]
fn the_team_aura_uses_current_pockets_on_revival_without_duplicating_stacks() {
    for victim in 0..=1 {
        let mut s = raw(500., true);
        for u in &mut s.allies {
            u.stats.speed = 1.;
        }
        s.max_actions = 1;
        s.max_av = 55.;
        s.allies[victim].initial_hp = 1.;
        s.allies[victim].revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 0.,
        });
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("strike", vec![damage(30., Target::AllEnemies)])];
        let r = simulate(&setup(s, build(S2), carry(3)), 42).unwrap();
        assert!(state(&r, B).alive);
        assert!(state(&r, A).alive);
        let stacks = state(&r, A)
            .modifiers
            .iter()
            .filter(|m| m.id == "boothill/team_break")
            .map(|m| m.stacks)
            .sum::<u32>();
        assert_eq!(stacks, 3, "victim={victim}");
    }
}

#[test]
fn automatic_duel_switches_from_low_toughness_to_elite_at_three_stacks() {
    for (id, stacks, expected) in [
        (BASE, 2, E),
        (BASE, 3, OTHER),
        (S2, 0, E),
        (S2, 2, E),
        (S2, 3, OTHER),
        (S2, 99, OTHER),
    ] {
        let mut s = raw(150., true);
        s.mechanics.elite_enemies.insert(OTHER);
        s.mechanics.toughness.insert(E, 10.);
        s.waves[0][1].initial_hp *= 0.9;
        let s = setup(s, build(id), carry(stacks));
        let auto = simulate(&s, 42).unwrap();
        let manual = play(
            &s,
            &[(0, Skill, Some(expected)), (0, Basic, Some(expected))],
        );
        for target in [E, OTHER] {
            close(state(&auto, target).hp, state(&manual, target).hp);
            close(
                state(&auto, target).toughness,
                state(&manual, target).toughness,
            );
        }
        assert_eq!(auto.ally_skill_points, manual.ally_skill_points);
        close(pocket(&auto), pocket(&manual));
        close(state(&auto, B).energy, state(&manual, B).energy);
    }
}

#[test]
fn automatic_ultimate_prefers_implanting_a_missing_weakness_but_manual_can_choose_the_other_enemy()
{
    let mut s = raw(500., true);
    s.waves[0][0].initial_hp *= 0.7;
    s.mechanics.natural_weaknesses.insert(OTHER, vec![]);
    let mut b = build(BASE);
    b.initial_energy = Some(115.);
    s.max_actions = 1;
    let s = setup(s, b, carry(0));
    let auto = simulate(&s, 42).unwrap();
    let manual = play(&s, &[(0, Ultimate, Some(E))]);
    close(state(&auto, E).hp, s.waves[0][0].initial_hp);
    assert!(state(&auto, OTHER).hp < s.waves[0][1].initial_hp);
    assert!(state(&manual, E).hp < s.waves[0][0].initial_hp);
    close(state(&manual, OTHER).hp, s.waves[0][1].initial_hp);
}
