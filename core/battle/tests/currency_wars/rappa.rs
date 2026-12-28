//! 026 乱破。固定削韧、击破倍率与合法选敌。
use super::next_decision as next;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{
    content::*,
    decision::DecisionPoint,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const RAPPA: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FIRST_FOE: UnitId = UnitId(2);
const SECOND_FOE: UnitId = UnitId(3);
const THIRD_FOE: UnitId = UnitId(4);
const FOURTH_FOE: UnitId = UnitId(5);
const FIFTH_FOE: UnitId = UnitId(6);

fn build(id: u32) -> CharacterBuild {
    let mut b = super::build_at(RAPPA, id, Some(0.));
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    b
}
fn raw(row: BattleRow, n: usize, weak: bool) -> Scenario {
    let mut s = quantum_scene(vec![(unit(RAPPA, 100.), row), (unit(ALLY, 1.), Front)], n);
    super::add_elements(&mut s, &[Element::Imaginary]);
    for foe in &mut s.waves[0] {
        foe.stats.toughness_broken = false;
        s.mechanics.toughness.insert(foe.id, 500.);
        s.mechanics.max_toughness.insert(foe.id, 500.);
        s.mechanics.natural_weaknesses.insert(
            foe.id,
            if weak {
                vec![Element::Imaginary]
            } else {
                vec![]
            },
        );
    }
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s.ally_skill_points.initial = 3;
    s
}
fn setup(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1317 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn value(r: &BattleResult, key: &str) -> f64 {
    state(r, RAPPA).dynamic_values[&key.into()]
}
#[test]
fn automatic_basic_follows_weakness_when_reserving_for_a_teammate() {
    for id in [1317, 131702] {
        let mut s = raw(Front, 2, false);
        s.ally_skill_points.initial = 1;
        s.mechanics
            .natural_weaknesses
            .insert(SECOND_FOE, vec![Element::Imaginary]);
        let mut s = setup(s, build(id));
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 0);
        s.mechanics
            .auto_profiles
            .entry(ALLY)
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        close(state(&r, FIRST_FOE).toughness, 500.);
        close(state(&r, SECOND_FOE).toughness, 490.);
    }
}
#[test]
fn automatic_blast_uses_both_segments_on_the_weak_center() {
    for mut s in [
        transformed(5, false, 0),
        setup(raw(Back, 5, false), build(131702)),
    ] {
        s.mechanics
            .natural_weaknesses
            .insert(FOURTH_FOE, vec![Element::Imaginary]);
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, FOURTH_FOE).toughness < state(&r, THIRD_FOE).toughness);
        close(
            state(&r, FIRST_FOE).toughness,
            state(&r, SECOND_FOE).toughness,
        );
        close(
            state(&r, THIRD_FOE).toughness,
            state(&r, FIFTH_FOE).toughness,
        );
    }
}
#[test]
fn automatic_second_segment_retargets_after_the_first_center_dies() {
    for mut s in [
        transformed(5, false, 0),
        setup(raw(Back, 5, false), build(131702)),
    ] {
        s.waves[0][2].initial_hp = 1.;
        for key in [THIRD_FOE, FOURTH_FOE] {
            s.mechanics
                .natural_weaknesses
                .insert(key, vec![Element::Imaginary]);
        }
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, THIRD_FOE).alive);
        assert!(state(&r, FIFTH_FOE).toughness < state(&r, FIRST_FOE).toughness);
    }
}
#[test]
fn basic_is_single_target_and_skill_is_aoe() {
    for (kind, target, sp, energy) in [(Basic, Some(SECOND_FOE), 4, 20.), (Skill, None, 2, 30.)] {
        let s = setup(raw(Front, 3, true), build(1317));
        let r = play(&s, &[(0, kind, target)]);
        assert_eq!(r.ally_skill_points, sp);
        close(state(&r, RAPPA).energy, energy);
        for id in [FIRST_FOE, SECOND_FOE, THIRD_FOE] {
            let hit = kind == Skill || id == SECOND_FOE;
            close(state(&r, id).toughness, if hit { 490. } else { 500. });
            close(
                state(&r, id).hp,
                100000.
                    - if kind == Skill {
                        10.8
                    } else if hit {
                        9.
                    } else {
                        0.
                    },
            );
        }
    }
}
#[test]
fn outside_sealform_normal_skill_needs_imaginary_weakness() {
    let s = setup(raw(Front, 2, false), build(1317));
    let r = play(&s, &[(0, Skill, None)]);
    for id in [FIRST_FOE, SECOND_FOE] {
        close(state(&r, id).toughness, 500.);
    }
}
#[test]
fn technique_hits_every_target_without_weakness_once() {
    let mut b = build(1317);
    b.technique = true;
    let s = setup(raw(Front, 3, false), b);
    assert!(s.mechanics.priority_triggers[&-60]
        .iter()
        .any(|t| t.owner == EventId::Unit(RAPPA) && t.event == BattleEvent::BattleStart));
    let d = next(&mut BattleSession::new(&s, 42).unwrap());
    let seen = |id: UnitId| d.observation.units.iter().find(|u| u.id == id).unwrap();
    close(seen(RAPPA).energy, 10.);
    for id in [FIRST_FOE, SECOND_FOE, THIRD_FOE] {
        close(seen(id).toughness, 470.);
    }
    assert!(seen(SECOND_FOE).hp < seen(FIRST_FOE).hp);
    close(seen(FIRST_FOE).hp, seen(THIRD_FOE).hp);
}
fn transformed(n: usize, weak: bool, e: u8) -> Scenario {
    let mut b = build(1317);
    b.eidolons = e;
    b.initial_energy = Some(140.);
    let mut s = setup(raw(Front, n, weak), b);
    s.max_actions = 2;
    s
}
#[test]
fn ultimate_grants_an_immediate_free_enhanced_basic() {
    let s = transformed(1, true, 0);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    let op = d
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap()
        .clone();
    session.submit(d.id, Some(op)).unwrap();
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::ExtraTurn);
    close(d.observation.now, 0.);
    assert_eq!(d.legal.len(), 1);
    assert_eq!(
        s.allies[0].actions[d.legal[0].action].id,
        "rappa_enhanced_basic"
    );
    let j = d.observation.units.iter().find(|u| u.id == RAPPA).unwrap();
    close(j.dynamic_values[&"rappa_ink".into()], 3.);
}
#[test]
fn a_currency_wars_combo_keeps_its_place_before_a_later_ultimate() {
    let mut b = build(131702);
    b.initial_energy = Some(120.);
    let mut s = setup(raw(Front, 1, true), b);
    s.max_actions = 4;
    s.mechanics
        .dynamic_values
        .entry(RAPPA)
        .or_default()
        .insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    for (point, kind) in [
        (DecisionPoint::NormalTurn, Basic),
        (DecisionPoint::Insert, Ultimate),
    ] {
        let d = next(&mut session);
        assert_eq!(d.point, point);
        let op = d
            .legal
            .iter()
            .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == kind)
            .unwrap()
            .clone();
        session.submit(d.id, Some(op)).unwrap();
    }
    let combo = next(&mut session);
    assert_eq!(combo.point, DecisionPoint::ExtraTurn);
    assert!(combo
        .legal
        .iter()
        .any(|op| s.allies[0].actions[op.action].kind == Skill));
    let r = combo
        .observation
        .units
        .iter()
        .find(|u| u.id == RAPPA)
        .unwrap();
    close(r.dynamic_values[&"rappa_ink".into()], 0.);
    close(r.energy, 140.);
}

#[test]
fn enhanced_is_one_action_and_does_not_refund_sp() {
    let r = simulate(&transformed(1, true, 0), 42).unwrap();
    assert_eq!(r.actions, 2);
    close(r.elapsed_av, 0.);
    assert_eq!(r.ally_skill_points, 3);
    close(value(&r, "rappa_ink"), 2.);
    close(state(&r, RAPPA).energy, 25.);
    close(state(&r, FIRST_FOE).toughness, 500. - (25. + 2.) * 1.5);
}
#[test]
fn enhanced_halves_off_element_reduction_except_for_talent() {
    for (rank, main) in [(0, 10.), (2, 15.)] {
        let r = simulate(&transformed(1, false, rank), 42).unwrap();
        close(
            state(&r, FIRST_FOE).toughness,
            500. - ((main * 2. + 5.) * 0.5 + 2.) * 1.5,
        );
    }
}
#[test]
fn sixth_rank_replenishes_charge_after_third_hit() {
    let r = simulate(&transformed(1, true, 6), 42).unwrap();
    close(value(&r, "rappa_charge"), 5.);
}
#[test]
fn sealform_expires_after_three_attacks() {
    let mut s = transformed(1, true, 0);
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    close(value(&r, "rappa_ink"), 0.);
    close(r.elapsed_av, 200.);
    assert_eq!(r.ally_skill_points, 3);
}
#[cfg(feature = "diagnostics")]
#[test]
fn the_last_sealform_attack_still_boosts_yao_guangs_fortune() {
    let mut s = raw(Front, 1, true);
    s.mechanics.currency_wars.clear();
    super::add_elements(&mut s, &[Element::Physical]);
    s.waves[0][0].stats.defense = 210.;
    s.max_actions = 4;
    let mut rappa = build(1317);
    rappa.eidolons = 1;
    rappa.initial_energy = Some(140.);
    s.install_lineup(
        &[rappa, super::elation_build(ALLY, 1502)],
        super::elation_team(1.),
    )
    .unwrap();
    let r = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
    let hits: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage" && e.action.as_deref() == Some("yao_guang/fortune"))
        .map(|e| e.amount.unwrap())
        .collect();
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert!(hits[0] > 0.);
    close(hits[2], hits[0]);
    close(value(&r, "rappa_ink"), 0.);
}

#[test]
fn seal_haste_fills_speed_for_all_three_forms_and_their_teammates() {
    for (id, row) in [(1317, Front), (131702, Front), (131702, Back)] {
        let mut s = raw(row, 1, true);
        s.mechanics.base_speed.clear();
        let mut b = build(id);
        b.eidolons = 4;
        b.initial_energy = Some(140.);
        let r = simulate(&setup(s, b), 42).unwrap();
        close(state(&r, ALLY).speed, 1.12);
        close(
            state(&r, RAPPA).speed,
            if row == Front { 112. } else { 112. * 1.6 + 20. },
        );
    }
}

#[test]
fn back_permanent_form_and_speed_by_star() {
    for (stars, strength, speed) in [(1, 150., 160.), (2, 240., 200.), (3, 330., 240.)] {
        let mut b = build(131702);
        b.stars = stars;
        b.break_damage.as_mut().unwrap().level_multiplier = 1.;
        let s = setup(raw(Back, 1, true), b);
        assert!(s.mechanics.automatic_allies.contains(&RAPPA));
        close(s.mechanics.currency_wars[0].strength(), strength);
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 10000. / (speed + 20.));
        assert_eq!(r.ally_skill_points, 3);
        assert!(state(&r, FIRST_FOE).hp > 0.);
        close(state(&r, FIRST_FOE).toughness, 425.);
    }
}
#[test]
fn same_seed_repeats_across_all_ranks_and_forms() {
    for (id, row) in [(1317, Front), (131702, Front), (131702, Back)] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.traces = Traces::default();
            b.initial_energy = Some(140.);
            let mut s = raw(row, 3, true);
            s.max_actions = 9;
            for v in s.mechanics.toughness.values_mut() {
                *v = 5.;
            }
            let s = setup(s, b);
            let a = simulate(&s, 42).unwrap();
            let r = simulate(&s, 42).unwrap();
            assert!(r.actions >= 2);
            assert_eq!(r.actions, a.actions);
            close(state(&r, FIRST_FOE).hp, state(&a, FIRST_FOE).hp);
        }
    }
}

#[test]
fn two_independent_blast_centers_then_automatic_aoe() {
    for lethal in [false, true] {
        let mut s = transformed(5, true, 0);
        if lethal {
            s.waves[0][0].initial_hp = 1.;
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next(&mut session);
        let op = d
            .legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].kind == Ultimate)
            .unwrap()
            .clone();
        session.submit(d.id, Some(op)).unwrap();
        let d = next(&mut session);
        let op = d.legal[0].clone();
        session.submit_targeted(d.id, op, FIRST_FOE).unwrap();
        let second = next(&mut session);
        assert_eq!(second.point, DecisionPoint::SegmentTarget);
        assert_eq!(second.legal.len(), 1);
        let op = second.legal[0].clone();
        let ids = session.legal_primary_targets(second.id, &op).unwrap();
        assert_eq!(ids.contains(&FIRST_FOE), !lethal);
        assert!(session
            .submit_targeted(second.id, op.clone(), ALLY)
            .is_err());
        assert!(session.submit(d.id, Some(op.clone())).is_err());
        assert!(session.submit(second.id, None).is_err());
        assert_eq!(next(&mut session).id, second.id);
        let mut fork = session.fork().unwrap();
        fork.submit_targeted(second.id, op.clone(), THIRD_FOE)
            .unwrap();
        assert!(matches!(fork.advance().unwrap(), BattleStep::Finished(_)));
        let alternative = fork.into_result().unwrap();
        close(state(&alternative, THIRD_FOE).toughness, 500. - 17. * 1.5);
        close(state(&alternative, FIFTH_FOE).toughness, 500. - 7. * 1.5);
        assert_eq!(next(&mut session).id, second.id);
        session.submit_targeted(second.id, op, FIFTH_FOE).unwrap();
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));
        let r = session.into_result().unwrap();
        assert_eq!(r.actions, 2);
        assert_eq!(r.ally_skill_points, 3);
        for (id, amount) in [
            (SECOND_FOE, 12.),
            (THIRD_FOE, 7.),
            (FOURTH_FOE, 12.),
            (FIFTH_FOE, 17.),
        ] {
            close(state(&r, id).toughness, 500. - amount * 1.5);
        }
        if !lethal {
            close(state(&r, FIRST_FOE).toughness, 500. - 17. * 1.5);
        }
    }
}
#[test]
fn first_blast_clearing_last_target_skips_target_request() {
    let mut s = transformed(1, true, 0);
    s.waves[0][0].initial_hp = 1.;
    let r = play(&s, &[(0, Ultimate, None), (0, Basic, Some(FIRST_FOE))]);
    assert_eq!(r.outcome, Outcome::Victory);
    assert_eq!(r.actions, 2);
}
#[test]
fn additional_break_damage_applies_without_a_break_and_scales_with_charge() {
    let mut last = 0.0_f64;
    for charge in [0., 1., 5.] {
        let mut s = transformed(1, true, 0);
        s.mechanics
            .dynamic_values
            .get_mut(&RAPPA)
            .unwrap()
            .insert("rappa_charge".into(), charge);
        let r = simulate(&s, 42).unwrap();
        let foe = state(&r, FIRST_FOE);
        close(foe.toughness, 500. - (27. + charge) * 1.5);
        close(value(&r, "rappa_charge"), 0.);
        let loss = 100000. - foe.hp;
        assert!(loss > last.max(27.0_f64));
        last = loss;
    }
}

#[test]
fn ordinary_elite_and_boss_charge_are_distinct() {
    for (elite, boss, charge) in [(false, false, 1.), (true, false, 2.), (false, true, 2.)] {
        let mut b = build(1317);
        b.traces.b1 = true;
        let mut s = raw(Front, 1, true);
        s.mechanics.toughness.insert(FIRST_FOE, 10.);
        if elite {
            s.mechanics.elite_enemies.insert(FIRST_FOE);
        }
        if boss {
            s.mechanics.boss_enemies.insert(FIRST_FOE);
        }
        let r = play(&setup(s, b), &[(0, Basic, None)]);
        close(value(&r, "rappa_charge"), charge);
        close(
            state(&r, RAPPA).energy,
            if elite || boss { 30. } else { 20. },
        );
    }
}
#[test]
fn back_only_counts_boss_bonus_when_weakness_breaks() {
    for (is_boss, spent) in [(false, 11.), (true, 15.)] {
        let mut s = raw(Back, 1, true);
        s.mechanics.toughness.insert(FIRST_FOE, 5.);
        if is_boss {
            s.mechanics.boss_enemies.insert(FIRST_FOE);
        } else {
            s.mechanics.elite_enemies.insert(FIRST_FOE);
        }
        let r = simulate(&setup(s, build(131702)), 42).unwrap();
        close(value(&r, "rappa.spent"), spent);
    }
}
#[test]
fn third_hit_break_carries_to_next_attack() {
    let mut s = transformed(1, true, 0);
    s.mechanics.toughness.insert(FIRST_FOE, 35.);
    let r = simulate(&s, 42).unwrap();
    close(value(&r, "rappa.spent"), 0.);
    close(value(&r, "rappa_charge"), 1.);
}

#[test]
fn back_rank_two_only_adds_efficiency_to_first_two_primary_hits() {
    for (rank, main) in [(0, 75.), (2, 95.)] {
        let mut b = build(131702);
        b.eidolons = rank;
        let s = setup(raw(Back, 4, true), b);
        let r = simulate(&s, 42).unwrap();
        let mut reductions =
            [FIRST_FOE, SECOND_FOE, THIRD_FOE, FOURTH_FOE].map(|id| 500. - state(&r, id).toughness);
        reductions.sort_by(f64::total_cmp);
        close(reductions[3], main);
        close(reductions[2], 45.);
        close(reductions[0], 15.);
    }
}

#[test]
fn natural_turn_second_target_returns_to_normal_timeline() {
    let mut s = transformed(2, true, 0);
    s.max_actions = 3;
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Basic, Some(FIRST_FOE)),
            (0, Basic, Some(SECOND_FOE)),
            (0, Basic, Some(SECOND_FOE)),
            (0, Basic, Some(FIRST_FOE)),
        ],
    );
    close(r.elapsed_av, 100.);
    assert_eq!(r.actions, 3);
    close(value(&r, "rappa_ink"), 1.);
    for id in [FIRST_FOE, SECOND_FOE] {
        close(state(&r, id).toughness, 434.);
    }
}
#[test]
fn super_break_on_already_broken_enemy_does_not_grant_charge() {
    let attack = |enabled| {
        let mut b = build(1317);
        b.traces.b2 = enabled;
        b.initial_energy = Some(140.);
        let mut s = raw(Front, 1, true);
        s.waves[0][0].stats.toughness_broken = true;
        s.mechanics.toughness.insert(FIRST_FOE, 0.);
        s.max_actions = 2;
        let r = simulate(&setup(s, b), 42).unwrap();
        close(value(&r, "rappa_charge"), 0.);
        100000. - state(&r, FIRST_FOE).hp
    };
    assert!(attack(true) > attack(false));
}
#[test]
fn vulnerability_scales_in_hundreds_and_caps_at_3200_attack() {
    let damage = |attack: f64| {
        let mut b = build(1317);
        b.traces.b3 = true;
        let mut s = raw(Front, 1, true);
        s.allies[0].stats.attack = attack;
        s.mechanics.toughness.insert(FIRST_FOE, 10.);
        let r = play(&setup(s, b), &[(0, Basic, None)]);
        100000. - state(&r, FIRST_FOE).hp - 0.9 * attack
    };
    close(damage(2400.), damage(2499.));
    assert!(damage(2500.) > damage(2499.));
    close(damage(3200.), damage(4000.));
}

#[test]
fn seal_exit_revokes_haste_before_restricted_ally_returns() {
    let mut s = transformed(1, true, 4);
    s.allies[1].initial_hp = 1.;
    let mut lock = s.register_restraint().unwrap();
    if let Effect::AddModifier { target, .. } = &mut lock {
        *target = Target::EnemyLowestHp;
    }
    s.mechanics.register_trigger(Trigger {
        subject: Some(RAPPA.into()),
        uses: 1,
        ..Trigger::new(FIRST_FOE, BattleEvent::ActionEnd, vec![lock])
    });
    // 到最后一次强化普攻结束时，队友仍然受限。
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    let ally = state(&r, ALLY);
    assert!(ally.modifiers.iter().any(|m| m.id == "cw/status/restraint"));
    assert!(!ally.modifiers.iter().any(|m| m.id == "rappa.speed"));
    close(ally.speed, 1.);
    close(value(&r, "rappa_ink"), 0.);
}

#[test]
fn automatic_blast_respects_both_team_and_personal_toughness_locks() {
    use battle_core::modifiers::Property;
    for lock in [Property::ToughnessLock, Property::TeamToughnessLock] {
        let mut s = transformed(2, true, 0);
        let status = timed_status(
            &mut s,
            "untouchable",
            StatusKind::Buff,
            3,
            &[lock],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics.register_trigger(Trigger::new(
            FIRST_FOE,
            BattleEvent::BattleStart,
            vec![status],
        ));
        let auto = simulate(&s, 42).unwrap();
        close(state(&auto, FIRST_FOE).toughness, 500.);
        close(state(&auto, SECOND_FOE).toughness, 459.5);
        assert!(state(&auto, SECOND_FOE).hp < state(&auto, FIRST_FOE).hp);
    }
}

#[test]
fn taunt_limits_the_second_segment_even_if_the_target_is_omitted() {
    use battle_core::modifiers::Property;
    for first in [FIRST_FOE, SECOND_FOE, THIRD_FOE] {
        let mut s = transformed(3, true, 0);
        let taunt = timed_status(
            &mut s,
            "taunt_live",
            StatusKind::Debuff,
            3,
            &[Property::ForcedTaunt],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.mechanics
            .register_trigger(Trigger::new(first, BattleEvent::BattleStart, vec![taunt]));
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next(&mut session);
        let op = d
            .legal
            .iter()
            .find(|o| s.allies[0].actions[o.action].kind == Ultimate)
            .unwrap()
            .clone();
        session.submit(d.id, Some(op)).unwrap();
        let d = next(&mut session);
        let op = d.legal[0].clone();
        let first_targets = session.legal_primary_targets(d.id, &op).unwrap();
        session.submit_targeted(d.id, op, first).unwrap();
        let d = next(&mut session);
        let op = d.legal[0].clone();
        let second_targets = session.legal_primary_targets(d.id, &op).unwrap();
        let other = if first == SECOND_FOE {
            FIRST_FOE
        } else {
            SECOND_FOE
        };
        let rejected = session.submit_targeted(d.id, op.clone(), other).is_err();
        let mut manual_fork = session.fork().unwrap();
        manual_fork
            .submit_targeted(d.id, op.clone(), first)
            .unwrap();
        session.submit(d.id, Some(op)).unwrap();
        assert!(matches!(
            manual_fork.advance().unwrap(),
            BattleStep::Finished(_)
        ));
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));
        let manual = manual_fork.into_result().unwrap();
        let omitted = session.into_result().unwrap();
        let auto = simulate(&s, 42).unwrap();
        assert_eq!(first_targets, vec![first]);
        assert_eq!(second_targets, vec![first]);
        assert!(rejected);
        for target in [FIRST_FOE, SECOND_FOE, THIRD_FOE] {
            let expected = state(&manual, target);
            for result in [&omitted, &auto] {
                close(state(result, target).toughness, expected.toughness);
                close(state(result, target).hp, expected.hp);
            }
        }
    }
}
