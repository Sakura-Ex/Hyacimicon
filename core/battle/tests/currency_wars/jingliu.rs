//! 024 镜流。强化本体与 S2 前后台分别组装，千点生命、零防零抗。
use super::enemy_loss as lost;
use super::next_decision as next;
use super::observed as seen;
use super::quantum_scene;
use crate::common::*;
use battle_core::{
    content::*,
    decision::{Decision, DecisionPoint, Operation},
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::{Back, Front};
const J: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const FIRST_FOE: UnitId = UnitId(2);
const SECOND_FOE: UnitId = UnitId(3);
fn build(id: u32) -> CharacterBuild {
    super::build_at(J, id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(vec![(unit(J, 100.), row), (unit(A, 1.), Front)], n);
    s.ally_skill_points.initial = 3;
    super::add_elements(
        &mut s,
        &[
            Element::Ice,
            Element::Wind,
            Element::Physical,
            Element::Thunder,
        ],
    );
    s
}
fn setup(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1212 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn base(n: usize) -> Scenario {
    setup(raw(Front, n), build(1212))
}
fn val(u: &UnitResult, k: &str) -> f64 {
    u.dynamic_values[&format!("jingliu.{k}").into()]
}
fn moonlight(u: &UnitResult) -> f64 {
    u.modifiers
        .iter()
        .filter(|m| m.source == EventId::Unit(J) && m.id == "jingliu.moonlight")
        .map(|m| f64::from(m.stacks))
        .sum()
}
fn active(u: &UnitResult) -> bool {
    u.modifiers.iter().any(|m| m.id == "jingliu.transmigration")
}
fn choice(s: &Scenario, d: &Decision, name: &str) -> Operation {
    d.legal
        .iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].id == format!("jingliu.{name}"))
        .unwrap_or_else(|| panic!("missing {name} at {:?}: {:?}", d.point, d.legal))
        .clone()
}
fn cast(session: &mut BattleSession<'_>, s: &Scenario, name: &str) -> Decision {
    let d = next(session);
    let op = choice(s, &d, name);
    session.submit(d.id, Some(op)).unwrap();
    d
}
fn run(s: &Scenario, moves: &[&str]) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    for name in moves {
        cast(&mut session, s, name);
    }
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    session.into_result().unwrap()
}
#[test]
fn auto_reserves_normal_skill_but_always_uses_the_free_blast() {
    let mut s = base(2);
    s.waves[0][1].initial_hp *= 0.1;
    s.ally_skill_points.initial = 1;
    s.mechanics
        .natural_weaknesses
        .insert(FIRST_FOE, vec![Element::Ice]);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 0);
    assert!(lost(&r, 0) > 0.);
    s.mechanics
        .auto_profiles
        .entry(A)
        .or_default()
        .tags
        .insert(AutoTag::AlwaysNeedsPoint);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 2);
    assert!(lost(&r, 1) > 0.);
    for row in [Front, Back] {
        let mut s = war(row, 1, 3);
        s.ally_skill_points.initial = 0;
        let r = simulate(&s, 42).unwrap();
        assert!(lost(&r, 0) > 0. && lost(&r, 2) > 0.);
    }
}
#[test]
fn basic_and_skill_use_enhanced_hp_scaling() {
    for (name, dmg, sp, n) in [("basic", 500., 4, 0.), ("skill", 1500., 2, 1.)] {
        let r = run(&base(1), &[name]);
        let j = state(&r, J);
        close(lost(&r, 0), dmg);
        assert_eq!(r.ally_skill_points, sp);
        close(j.energy, 20.);
        close(val(j, "syzygy"), n);
        assert!(!active(j));
    }
}
#[test]
fn second_skill_advances_the_next_action_and_locks_to_free_enhanced_skill() {
    let mut s = base(1);
    s.max_actions = 3;
    let mut session = BattleSession::new(&s, 42).unwrap();
    cast(&mut session, &s, "skill");
    let last = cast(&mut session, &s, "skill");
    let d = next(&mut session);
    let j = seen(&d, J);
    close(last.observation.now, d.observation.now);
    assert!(active(j));
    close(val(j, "syzygy"), 3.);
    assert_eq!(d.legal.len(), 1);
    assert_eq!(d.observation.ally_skill_points, 1);
    session
        .submit(d.id, Some(choice(&s, &d, "enhanced")))
        .unwrap();
    session.advance().unwrap();
    let r = session.into_result().unwrap();
    assert_eq!(r.ally_skill_points, 1);
    close(state(&r, J).energy, 70.);
    close(val(state(&r, J), "syzygy"), 2.);
    close(state(&r, A).hp, 950.);
    close(state(&r, J).hp, 1000.);
}
#[test]
fn ultimate_during_normal_selection_enters_form_before_selection_resumes() {
    let mut b = build(1212);
    b.technique = true;
    b.initial_energy = Some(125.);
    let mut s = setup(raw(Front, 1), b);
    s.max_actions = 3;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let opening = next(&mut session);
    assert_eq!(opening.point, DecisionPoint::Insert);
    session.submit(opening.id, None).unwrap();
    let initial = cast(&mut session, &s, "ultimate");
    assert_eq!(initial.point, DecisionPoint::NormalTurn);
    close(val(seen(&initial, J), "syzygy"), 1.);
    let resumed = next(&mut session);
    assert_eq!(resumed.point, DecisionPoint::NormalTurn);
    close(initial.observation.now, resumed.observation.now);
    let j = seen(&resumed, J);
    close(val(j, "syzygy"), 3.);
    assert!(active(j));
    assert_eq!(resumed.legal.len(), 1);
    choice(&s, &resumed, "enhanced");
    assert_eq!(resumed.observation.ally_skill_points, 3);
}

#[test]
fn normal_ultimate_hits_only_adjacent_targets_and_does_not_drain() {
    let mut b = build(1212);
    b.initial_energy = Some(140.);
    let s = setup(raw(Front, 4), b);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    let op = choice(&s, &d, "ultimate");
    session.submit_targeted(d.id, op, SECOND_FOE).unwrap();
    session.advance().unwrap();
    let r = session.into_result().unwrap();
    for (i, expected) in [900., 1800., 900., 0.].into_iter().enumerate() {
        close(lost(&r, i), expected);
    }
    close(state(&r, A).hp, 1000.);
    close(val(state(&r, J), "syzygy"), 1.);
    close(state(&r, J).energy, 5.);
}
#[test]
fn sword_champion_regenerates_fifteen_then_eight() {
    let mut b = build(1212);
    b.traces.b2 = true;
    let mut s = setup(raw(Front, 1), b);
    s.max_actions = 3;
    let r = run(&s, &["skill", "skill", "enhanced"]);
    close(state(&r, J).energy, 108.);
}
#[test]
fn technique_supplies_one_stack_and_fifteen_energy_only_once() {
    let mut b = build(1212);
    b.technique = true;
    let s = setup(raw(Front, 1), b);
    let d = next(&mut BattleSession::new(&s, 42).unwrap());
    close(val(seen(&d, J), "syzygy"), 1.);
    close(seen(&d, J).energy, 15.);
}
fn empty_stack(insert: bool) {
    let mut b = build(1212);
    b.initial_energy = Some(10.);
    let mut s = setup(raw(Front, 1), b);
    s.max_actions = 8;
    let mut session = BattleSession::new(&s, 42).unwrap();
    for name in ["skill", "skill", "enhanced", "enhanced", "enhanced"] {
        cast(&mut session, &s, name);
    }
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    let j = seen(&d, J);
    assert!(active(j));
    close(val(j, "syzygy"), 0.);
    close(moonlight(j), 3.);
    session
        .submit(d.id, insert.then(|| choice(&s, &d, "ultimate")))
        .unwrap();
    let mut d = next(&mut session);
    while d.point == DecisionPoint::Insert {
        session.submit(d.id, None).unwrap();
        d = next(&mut session);
    }
    let j = seen(&d, J);
    assert_eq!(active(j), insert);
    close(val(j, "syzygy"), if insert { 1. } else { 0. });
    close(moonlight(j), if insert { 4. } else { 0. });
    close(seen(&d, A).hp, if insert { 800. } else { 850. });
    choice(&s, &d, if insert { "enhanced" } else { "basic" });
}
#[test]
fn inserted_ultimate_keeps_transmigration_on_the_last_stack() {
    empty_stack(true)
}
#[test]
fn passing_the_window_clears_both_transmigration_and_moonlight() {
    empty_stack(false)
}
#[test]
fn drain_cannot_kill_and_zero_loss_does_not_stack_moonlight() {
    let mut s = base(1);
    s.max_actions = 4;
    s.allies[1].initial_hp = 11.;
    let r = run(&s, &["skill", "skill", "enhanced", "enhanced"]);
    close(state(&r, A).hp, 1.);
    close(moonlight(state(&r, J)), 1.);
}
#[test]
fn sixth_eidolon_enters_with_five_stacks() {
    let mut b = build(1212);
    b.eidolons = 6;
    let mut s = setup(raw(Front, 1), b);
    s.max_actions = 3;
    let mut session = BattleSession::new(&s, 42).unwrap();
    for _ in 0..2 {
        cast(&mut session, &s, "skill");
    }
    close(val(seen(&next(&mut session), J), "syzygy"), 5.);
}

fn war(row: BattleRow, stars: u8, n: usize) -> Scenario {
    let mut b = build(121202);
    b.stars = stars;
    setup(raw(row, n), b)
}
#[test]
fn s2_both_rows_have_their_own_three_star_tables_and_first_turn_advance() {
    for row in [Front, Back] {
        for (stars, strength, combo) in [(1, 150., 0.20), (2, 210., 0.25), (3, 270., 0.35)] {
            let s = war(row, stars, 1);
            close(s.mechanics.currency_wars[0].strength(), strength);
            assert_eq!(s.mechanics.automatic_allies.contains(&J), row == Back);
            assert_eq!(
                s.allies[0]
                    .actions
                    .iter()
                    .any(|a| a.kind == ActionKind::Ultimate),
                row == Front
            );
            let r = simulate(&s, 42).unwrap();
            close(r.elapsed_av, 0.);
            close(
                state(&r, J).dynamic_values[&CURRENCY_WARS_BASE_COMBO_RATE.into()],
                combo,
            );
            assert_eq!(r.ally_skill_points, 3);
            close(state(&r, A).hp, 990.);
        }
    }
}
#[test]
fn s2_front_enters_with_three_and_has_no_basic_or_normal_skill() {
    let s = war(Front, 1, 1);
    let d = next(&mut BattleSession::new(&s, 42).unwrap());
    assert_eq!(d.point, DecisionPoint::NormalTurn);
    assert_eq!(d.legal.len(), 1);
    choice(&s, &d, "enhanced");
    let j = seen(&d, J);
    assert!(active(j));
    close(val(j, "syzygy"), 3.);
    assert!(seen(&d, A)
        .modifiers
        .iter()
        .any(|m| m.id == "jingliu.team_damage"));
}
#[test]
fn s2_refunds_eighty_percent_of_the_actual_payment_per_teammate() {
    for row in [Front, Back] {
        let mut s = quantum_scene(
            vec![
                (unit(J, 100.), row),
                (unit(A, 1.), Front),
                (unit(UnitId(2), 1.), Front),
                (unit(UnitId(3), 1.), Back),
            ],
            1,
        );
        s.allies[2].initial_hp = 11.;
        for p in s.mechanics.element_profiles.values_mut() {
            p.damage_bonus.insert(Element::Ice, 0.);
            p.resistance.insert(Element::Ice, 0.);
        }
        let s = setup(s, build(121202));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, A).hp, 990.);
        close(state(&r, UnitId(2)).hp, 9.);
        close(state(&r, UnitId(3)).hp, 1000.);
        close(state(&r, J).hp, 1000.);
    }
}
#[test]
fn s2_combo_pays_for_each_cast_and_only_advances_once() {
    for row in [Front, Back] {
        let mut s = war(row, 1, 1);
        s.max_actions = 2;
        s.mechanics
            .dynamic_values
            .entry(J)
            .or_default()
            .insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2);
        close(r.elapsed_av, 0.);
        close(state(&r, A).hp, 980.);
    }
}
#[test]
fn s2_random_spending_is_seeded_and_empty_stacks_refill() {
    for row in [Front, Back] {
        let mut s = war(row, 1, 1);
        s.max_actions = 2;
        s.mechanics
            .dynamic_values
            .entry(J)
            .or_default()
            .insert(CURRENCY_WARS_BASE_COMBO_RATE.into(), 0.);
        let mut one = false;
        let mut all = false;
        for seed in 0..64 {
            let mut session = BattleSession::new(&s, seed).unwrap();
            if row == Back {
                let mut single = s.clone();
                single.max_actions = 1;
                let r = simulate(&single, seed).unwrap();
                match val(state(&r, J), "syzygy") {
                    2. => one = true,
                    0. => all = true,
                    n => panic!("unexpected back balance {n}"),
                };
                close(lost(&r, 0), lost(&simulate(&single, seed).unwrap(), 0));
            } else {
                cast(&mut session, &s, "enhanced");
                let d = next(&mut session);
                let j = seen(&d, J);
                assert!(active(j));
                match val(j, "syzygy") {
                    2. => one = true,
                    3. => all = true,
                    n => panic!("unexpected front balance {n}"),
                };
            }
            if one && all {
                break;
            }
        }
        assert!(one && all, "{row:?}: spend one {one}, spend all {all}");
    }
}
#[test]
fn s2_back_e6_spends_two_or_all_but_never_one() {
    let mut b = build(121202);
    b.eidolons = 6;
    let s = setup(raw(Back, 1), b);
    let mut two = false;
    for seed in 0..24 {
        let r = simulate(&s, seed).unwrap();
        let n = val(state(&r, J), "syzygy");
        assert_ne!(n, 2.);
        two |= n == 1.;
    }
    assert!(two);
}
#[test]
fn s2_front_blast_uses_the_user_selected_center() {
    let s = war(Front, 1, 4);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    let op = choice(&s, &d, "enhanced");
    assert!(session.submit_targeted(d.id, op.clone(), A).is_err());
    session.submit_targeted(d.id, op, SECOND_FOE).unwrap();
    session.advance().unwrap();
    let r = session.into_result().unwrap();
    for i in 0..3 {
        assert!(lost(&r, i) > 0.);
    }
    close(lost(&r, 3), 0.);
}
#[test]
fn all_ranks_and_rows_can_run_multiple_turns_reproducibly() {
    for (id, row) in [(1212, Front), (121202, Front), (121202, Back)] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.traces = Traces::default();
            b.technique = true;
            let mut s = setup(raw(row, 3), b);
            s.max_actions = 8;
            s.max_av = 2000.;
            let r = simulate(&s, 42).unwrap();
            let again = simulate(&s, 42).unwrap();
            assert_eq!(r.actions, again.actions);
            assert!(r.actions >= 2);
            close(lost(&r, 0), lost(&again, 0));
            assert!(lost(&r, 1) > 0.);
        }
    }
}

#[test]
fn one_loss_per_target_per_attack_even_when_hit_twice() {
    for (turns, count, stacks) in [(9, 18., 0.), (10, 0., 1.)] {
        let mut s = base(1);
        s.max_actions = turns;
        let foe = &mut s.waves[0][0];
        foe.stats.speed = 1500.;
        foe.actions = vec![action(
            "double",
            vec![
                damage(1., Target::AllEnemies),
                damage(1., Target::AllEnemies),
            ],
        )];
        let r = simulate(&s, 42).unwrap();
        for u in [J, A] {
            close(state(&r, u).hp, 1000. - turns as f64 * 2.);
        }
        close(val(state(&r, J), "loss_count"), count);
        close(val(state(&r, J), "syzygy"), stacks);
    }
}
#[test]
fn first_eidolon_boosts_only_the_main_target_even_with_neighbors() {
    let mut b = build(1212);
    b.initial_energy = Some(140.);
    b.eidolons = 1;
    let r = run(&setup(raw(Front, 2), b), &["ultimate"]);
    close(lost(&r, 0), 2600.);
    close(lost(&r, 1), 900.);
}
#[test]
fn second_eidolon_bonus_expires_after_one_enhanced_skill() {
    let mut b = build(1212);
    b.initial_energy = Some(140.);
    b.eidolons = 2;
    let mut s = setup(raw(Front, 1), b);
    s.max_actions = 4;
    s.allies[0].stats.crit_rate = 1.;
    let r = run(&s, &["ultimate", "skill", "enhanced", "enhanced"]);
    close(
        lost(&r, 0),
        2600. * 2.36 + 1500. * 2.36 + 2300. * 1.8 * 2.8 + 2300. * 3.24,
    );
}

#[test]
fn s2_five_hits_include_depletion_on_primary_and_splash() {
    for row in [Front, Back] {
        for (star, strength, team, scale, moon) in [
            (1, 1.5, 1.6, 1., 0.44),
            (2, 2.1, 1.8, 1.25, 0.55),
            (3, 2.7, 2., 1.8, 0.66),
        ] {
            let mut s = war(row, star, 2);
            s.allies[0].stats.crit_rate = 1.;
            s.allies[0].stats.max_hp = 200.;
            s.allies[0].initial_hp = 200.;
            let mut cases = [false; 2];
            for seed in 0..64 {
                let r = simulate(&s, seed).unwrap();
                let j = state(&r, J);
                let empty = val(j, "depleted") == 1.;
                cases[usize::from(empty)] = true;
                close(val(j, "spent"), if empty { 3. } else { 1. });
                close(moonlight(j), 1.);
                let extra = if !empty {
                    1.
                } else if row == Back {
                    4.
                } else {
                    5.
                };
                let factor = 200.
                    * strength
                    * 2.
                    * team
                    * scale
                    * (2. + moon)
                    * if row == Back { 1. } else { 0.5 };
                let mut amounts = [lost(&r, 0), lost(&r, 1)];
                amounts.sort_by(f64::total_cmp);
                close(amounts[0], factor * (1.5 + extra));
                close(amounts[1], factor * (3. + extra));
                if cases == [true, true] {
                    break;
                }
            }
            assert_eq!(cases, [true, true]);
        }
    }
}

#[test]
fn technique_freezes_new_wave_without_repeating_opening_resources() {
    let mut b = build(1212);
    b.technique = true;
    let mut s = raw(Front, 2);
    let foe = s.waves[0].pop().unwrap();
    s.waves.push(vec![foe]);
    s.waves[0][0].initial_hp = 5.;
    s.max_actions = 3;
    let s = setup(s, b);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let first = cast(&mut session, &s, "basic");
    let second = next(&mut session);
    for (d, id) in [(&first, FIRST_FOE), (&second, SECOND_FOE)] {
        assert!(seen(d, id)
            .modifiers
            .iter()
            .any(|m| m.id == "jingliu.frozen"));
        close(val(seen(d, J), "syzygy"), 1.);
    }
    close(seen(&second, J).energy, 35.);
}

#[test]
fn shielded_first_hit_does_not_hide_the_second_hit() {
    for (shield, count) in [(1., 1.), (2., 0.)] {
        let mut s = base(1);
        s.waves[0][0].stats.speed = 300.;
        s.waves[0][0].actions = vec![action(
            "double",
            vec![
                damage(1., Target::AllEnemies),
                damage(1., Target::AllEnemies),
            ],
        )];
        s.mechanics.triggers.push(Trigger {
            owner: J.into(),
            subject: None,
            action: None,
            event: BattleEvent::BattleStart,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.,
                flat: shield,
                max_total: shield,
                duration_turns: 2,
                target: Target::SelfUnit,
            }],
        });
        let r = simulate(&s, 42).unwrap();
        close(val(state(&r, J), "loss_count"), 1. + count);
        close(state(&r, J).hp, 1000. - count);
    }
}
#[test]
fn frozen_enemy_takes_ice_damage_skips_and_recovers_half_a_turn_later() {
    let mut b = build(1212);
    b.technique = true;
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("strike", vec![damage(1., Target::AllEnemies)])];
    let r = simulate(&setup(s, b), 42).unwrap();
    close(lost(&r, 0), 800.);
    close(state(&r, J).hp, 999.);
    close(r.elapsed_av, 75.);
}
#[test]
fn extra_turn_spending_all_reenters_before_the_next_natural_turn() {
    for row in [Front, Back] {
        let mut s = war(row, 1, 1);
        s.max_actions = 3;
        let vars = s.mechanics.dynamic_values.get_mut(&J).unwrap();
        vars.insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
        vars.insert(CURRENCY_WARS_BASE_COMBO_RATE.into(), 0.);
        let mut found = false;
        for seed in 0..64 {
            let mut pair = s.clone();
            pair.max_actions = 2;
            let r = simulate(&pair, seed).unwrap();
            if val(state(&r, J), "depleted") == 0. {
                continue;
            }
            // 第二个动作已耗尽预算，额外回合结束仍应完成退转与再次入转。
            close(val(state(&r, J), "syzygy"), 3.);
            close(moonlight(state(&r, J)), 0.);
            let next = simulate(&s, seed).unwrap();
            close(next.elapsed_av, if row == Back { 62.5 } else { 100. });
            let j = state(&next, J);
            close(val(j, "spent") + val(j, "syzygy"), 3.);
            close(moonlight(j), 1.);
            found = true;
            break;
        }
        assert!(found);
    }
}

#[test]
fn combo_after_emptying_syzygy_must_not_cast_at_zero() {
    for row in [Front, Back] {
        let mut s = war(row, 1, 1);
        s.mechanics
            .dynamic_values
            .get_mut(&J)
            .unwrap()
            .insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
        let seed = (0..64)
            .find(|&seed| val(state(&simulate(&s, seed).unwrap(), J), "depleted") == 1.)
            .unwrap();
        s.max_actions = 2;
        let r = simulate(&s, seed).unwrap();
        close(r.elapsed_av, 0.);
        let j = state(&r, J);
        assert!(val(j, "spent") >= 1.);
        close(val(j, "spent") + val(j, "syzygy"), 3.);
        close(moonlight(j), 1.);
    }
}
#[test]
fn blade_gains_charge_and_converts_jingliu_healing_to_hp_loss() {
    for row in [Front, Back] {
        let mut s = raw(row, 1);
        s.install_lineup_with_fixed_allies(
            &[build(121202), CharacterBuild::new(A, 120502)],
            TeamBuild::default(),
        )
        .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, A).dynamic_values[&"blade.charge".into()], 1.);
        close(state(&r, A).hp, 1000. - 50. - 40. * 0.6);
    }
}

#[test]
fn only_front_jingliu_counts_back_row_hp_loss() {
    for row in [Front, Back] {
        let mut s = quantum_scene(
            vec![
                (unit(J, 100.), row),
                (unit(A, 1.), Front),
                (unit(UnitId(2), 1.), Back),
            ],
            1,
        );
        for p in s.mechanics.element_profiles.values_mut() {
            p.damage_bonus.insert(Element::Ice, 0.);
            p.resistance.insert(Element::Ice, 0.);
        }
        let mut s = setup(s, build(121202));
        s.mechanics.triggers.push(Trigger {
            owner: UnitId(2).into(),
            subject: None,
            action: None,
            event: BattleEvent::BattleStart,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 0.1 },
                minimum_hp: 1.,
                target: Target::SelfUnit,
            }],
        });
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).hp, 900.);
        close(moonlight(state(&r, J)), if row == Front { 2. } else { 1. });
    }
}

#[test]
fn overcap_from_an_inserted_ultimate_pierces_defense_once() {
    let mut b = build(1212);
    b.initial_energy = Some(140.);
    b.traces.b3 = true;
    let mut s = setup(raw(Front, 1), b);
    s.max_actions = 3;
    s.mechanics
        .dynamic_values
        .get_mut(&J)
        .unwrap()
        .insert("jingliu.syzygy".into(), 4.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    cast(&mut session, &s, "ultimate");
    let d = cast(&mut session, &s, "enhanced");
    let pending = |d: &Decision| {
        seen(d, J)
            .modifiers
            .iter()
            .any(|m| m.id == "jingliu.overflow")
    };
    assert!(pending(&d));
    close(val(seen(&d, J), "syzygy"), 4.);
    let after = next(&mut session);
    assert!(!pending(&after));
    assert!(!seen(&after, J)
        .modifiers
        .iter()
        .any(|m| m.id == "jingliu.defense_ignore"));
}

#[test]
fn transmigration_waits_for_control_to_end_without_losing_syzygy() {
    for release in [false, true] {
        let mut s = base(1);
        s.mechanics
            .dynamic_values
            .get_mut(&J)
            .unwrap()
            .insert("jingliu.syzygy".into(), 2.);
        let freeze = restrict_turn(&mut s, "freeze", Permission::Action, Target::SelfUnit, None);
        s.mechanics
            .register_trigger(Trigger::new(J, BattleEvent::BattleStart, vec![freeze]));
        if release {
            s.mechanics.register_trigger(Trigger {
                subject: Some(FIRST_FOE.into()),
                ..Trigger::new(
                    J,
                    BattleEvent::ActionEnd,
                    vec![Effect::RevokeModifier {
                        id: "cw/status/freeze".into(),
                    }],
                )
            });
        }
        s.waves[0][0].stats.speed = 250.;
        s.max_actions = 1;
        let r = simulate(&s, 42).unwrap();
        let j = state(&r, J);
        assert_eq!(active(j), release);
        close(val(j, "syzygy"), if release { 3. } else { 2. });
        close(r.elapsed_av, 40.);
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn phase_change_on_second_skill_enters_transmigration_at_the_same_av() {
    for (rank, stacks) in [(0, 3.), (6, 5.)] {
        let mut b = build(1212);
        b.eidolons = rank;
        let mut s = setup(raw(Front, 1), b);
        s.max_actions = 3;
        s.waves[0][0].initial_hp = 2500.;
        s.mechanics.enemy_phases.insert(
            FIRST_FOE,
            vec![EnemyPhase {
                max_hp: 12345.,
                ..Default::default()
            }],
        );
        let mut session = BattleSession::new(&s, 42).unwrap();
        cast(&mut session, &s, "skill");
        let last = cast(&mut session, &s, "skill");
        assert!(seen(&last, FIRST_FOE).hp < 2500.);
        let d = next(&mut session);
        close(seen(&d, FIRST_FOE).hp, 12345.);
        close(d.observation.now, last.observation.now);
        let j = seen(&d, J);
        assert!(active(j));
        close(val(j, "syzygy"), stacks);
        assert_eq!(d.legal.len(), 1);
        session
            .submit(d.id, Some(choice(&s, &d, "enhanced")))
            .unwrap();
        session.advance().unwrap();
        let r = session.into_result().unwrap();
        close(val(state(&r, J), "syzygy"), stacks - 1.);
        close(state(&r, J).energy, 70.);
    }
}

#[test]
fn choosing_the_second_skill_in_a_fork_enters_transmigration_only_there() {
    let mut s = base(1);
    s.max_actions = 3;
    let mut parent = BattleSession::new(&s, 42).unwrap();
    cast(&mut parent, &s, "skill");
    let _ = next(&mut parent);
    let mut child = parent.fork().unwrap();
    cast(&mut child, &s, "skill");
    cast(&mut parent, &s, "basic");
    let enhanced = next(&mut child);
    let normal = next(&mut parent);
    assert!(active(seen(&enhanced, J)));
    assert!(!active(seen(&normal, J)));
    close(val(seen(&enhanced, J), "syzygy"), 3.);
    close(val(seen(&normal, J), "syzygy"), 1.);
    close(normal.observation.now - enhanced.observation.now, 100.);
    assert_eq!(normal.observation.ally_skill_points, 3);
    assert_eq!(enhanced.observation.ally_skill_points, 1);
}
