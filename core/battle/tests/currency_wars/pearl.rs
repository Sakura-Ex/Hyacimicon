//! 真珠的防御换算、好活减伤、模特儿切换和额外回合。
mod rows;
use super::{
    add_elements, elation_build, elation_scene, elation_team, play, target_loss, verify_replay,
};
use crate::common::*;
use battle_core::{
    content::*, elements::Element, engine::simulate, expression::Expression, model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const OWNER: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);
const BASE: u32 = 1503;
const S2: u32 = 150302;
fn build(id: u32) -> CharacterBuild {
    elation_build(OWNER, id)
}

fn raw(id: u32, row: BattleRow) -> Scenario {
    let mut owner = unit(OWNER, 100.);
    owner.stats.defense = 100.;
    let mut s = elation_scene(vec![(owner, row), (unit(ALLY, 10.), Front)], 2, id == BASE);
    add_elements(&mut s, &[Element::Ice, Element::Fire]);
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    s.install_lineup_with_fixed_allies(&[b], elation_team(1.))
        .unwrap();
    s
}
fn measure(s: &mut Scenario, owner: UnitId, event: BattleEvent, key: &str, value: Expression) {
    s.mechanics.register_trigger(Trigger::new(
        owner,
        event,
        vec![Effect::SetDynamicValue {
            key: key.into(),
            value,
            target: Target::SelfUnit,
        }],
    ));
}
fn observed(r: &BattleResult, owner: UnitId, key: &str) -> f64 {
    state(r, owner).dynamic_values[&key.into()]
}
#[test]
fn front_basic_uses_defense_and_only_hurts_the_selected_enemy() {
    for id in [BASE, S2] {
        let s = install(raw(id, Front), build(id));
        let r = play(&s, &[(0, Basic, Some(FOE))]);
        close(target_loss(&r, FOE), 90.);
        close(target_loss(&r, UnitId(3)), 0.);
        close(state(&r, OWNER).energy, 20.);
        assert_eq!(r.ally_skill_points, 4);
    }
}
#[test]
fn skill_restores_the_line_then_heals_the_lowest_again_and_grants_banger() {
    let mut s = raw(BASE, Front);
    s.allies[0].initial_hp = 550.;
    s.allies[1].initial_hp = 100.;
    let mut s = install(s, build(BASE));
    measure(
        &mut s,
        OWNER,
        BattleEvent::ActionEnd,
        "skill",
        Expression::Banger,
    );
    let r = play(&s, &[(0, Skill, None)]);
    close(state(&r, OWNER).hp, 802.);
    close(state(&r, ALLY).hp, 604.);
    close(state(&r, OWNER).energy, 30.);
    close(observed(&r, OWNER, "skill"), 35.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn defense_starts_converting_at_the_threshold_then_uses_complete_hundreds() {
    for (defense, elation) in [
        (2399., 0.),
        (2400., 0.32),
        (2499., 0.32),
        (2500., 0.35),
        (6000., 1.4),
        (6900., 1.4),
    ] {
        let mut s = raw(BASE, Front);
        s.allies[0].stats.defense = defense;
        for u in &mut s.allies {
            u.initial_hp = 100.;
            u.stats.max_hp = 10000.;
        }
        let mut b = build(BASE);
        b.traces.b1 = true;
        let s = install(s, b);
        let r = play(&s, &[(0, Skill, None)]);
        let once = (defense * 0.12 + 240.) * (1. + elation * 0.2);
        let heals = [OWNER, ALLY].map(|id| state(&r, id).hp - 100.);
        close(heals[0] + heals[1], 3. * once);
    }
}
#[test]
fn low_hp_reduction_is_inclusive_and_technique_guard_absorbs_after_reduction() {
    for (hp, technique, loss) in [
        (501., false, 40.),
        (500., false, 28.),
        (500., true, 28.),
        (501., true, 40.),
    ] {
        let mut s = raw(BASE, Front);
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("strike", vec![damage(100., Target::EnemyLowestHp)])];
        s.allies[1].initial_hp = hp;
        let mut b = build(BASE);
        b.technique = technique;
        let mut s = install(s, b);
        measure(
            &mut s,
            OWNER,
            BattleEvent::AfterAttack,
            "guard",
            Expression::Banger,
        );
        let r = simulate(&s, 5).unwrap();
        close(state(&r, ALLY).hp, hp - loss);
        let opening = if technique { 40. } else { 20. };
        close(observed(&r, OWNER, "guard"), opening - loss * 1.5 / 200.);
    }
}

#[test]
fn e1_has_two_party_rescues_each_restoring_half_max_hp() {
    for (hits, expected) in [(1, 500.), (2, 500.), (3, 0.)] {
        let mut s = raw(BASE, Front);
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action(
            "strike",
            vec![damage(5000., Target::EnemyLowestHp); hits],
        )];
        s.allies[1].initial_hp = 900.;
        let mut b = build(BASE);
        b.eidolons = 1;
        let s = install(s, b);
        let r = simulate(&s, 8).unwrap();
        close(state(&r, ALLY).hp, expected);
        close(state(&r, OWNER).hp, 1000.);
    }
}

#[test]
fn learning_from_a_non_elation_ally_lasts_three_basics_and_targets_the_whole_wave() {
    let mut b = build(BASE);
    b.initial_energy = Some(180.);
    let mut s = install(raw(BASE, Front), b);
    s.max_actions = 5;
    let r = play(
        &s,
        &[
            (0, Ultimate, Some(ALLY)),
            (0, Basic, None),
            (0, Basic, None),
            (0, Basic, None),
            (0, Basic, Some(FOE)),
        ],
    );
    close(target_loss(&r, FOE), 390.);
    close(target_loss(&r, UnitId(3)), 300.);
    close(state(&r, OWNER).energy, 115.);
}

#[test]
fn automatic_replays_every_rank_in_both_forms_and_all_four_stars() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        for stars in 1..=if id == BASE { 1 } else { 4 } {
            for rank in 0..=6 {
                let mut b = build(id);
                b.stars = stars;
                b.eidolons = rank;
                b.technique = row == Front;
                b.traces = Traces {
                    b1: true,
                    b2: true,
                    b3: true,
                };
                let mut s = install(raw(id, row), b);
                s.max_av = 1900.;
                s.max_actions = 16;
                verify_replay(&s, 61);
            }
        }
    }
}

fn tagged(r: &BattleResult, unit: UnitId, key: &str) -> bool {
    state(r, unit).modifiers.iter().any(|m| m.id == key)
}

#[test]
fn heal_precheck_uses_live_hp_strictly_below_half_and_leaves_the_skill_available_manually() {
    for (hp, points) in [(499., 1), (500., 3), (1000., 3)] {
        let mut s = raw(BASE, Front);
        s.ally_skill_points.initial = 2;
        s.allies[1].initial_hp = hp;
        let s = install(s, build(BASE));
        let auto = simulate(&s, 42).unwrap();
        assert_eq!(auto.ally_skill_points, points, "hp {hp}");
        let manual = play(&s, &[(0, Skill, None)]);
        assert_eq!(manual.ally_skill_points, 1);
        close(state(&manual, OWNER).energy, 30.);
    }
}

#[test]
fn technique_takes_the_initiator_for_two_basics_and_never_selects_self() {
    for (who, hits) in [(Some(OWNER), 0.), (Some(ALLY), 2.)] {
        let mut s = raw(BASE, Front);
        let mut b = build(BASE);
        b.technique = true;
        let mut team = elation_team(1.);
        team.initiator = who;
        s.install_lineup_with_fixed_allies(&[b], team).unwrap();
        s.max_actions = 3;
        let r = play(
            &s,
            &[(0, Basic, None), (0, Basic, None), (0, Basic, Some(FOE))],
        );
        close(target_loss(&r, UnitId(3)), 100. * hits);
        close(state(&r, OWNER).energy, 60. + 10. * hits);
        assert!(!tagged(&r, ALLY, "pearl.model"));
        assert!(!tagged(&r, OWNER, "pearl.deep_learning"));
    }
}

#[test]
fn backline_chooses_a_front_model_heals_only_the_front_and_keeps_the_learning_state() {
    for (stars, amount) in [(1, 252.), (2, 378.), (3, 504.), (4, 630.)] {
        let mut s = raw(S2, Back);
        for u in &mut s.allies {
            u.initial_hp = 100.;
            u.stats.max_hp = 5000.;
        }
        let mut b = build(S2);
        b.stars = stars;
        let mut s = install(s, b);
        measure(
            &mut s,
            OWNER,
            BattleEvent::ActionEnd,
            "guard",
            Expression::Banger,
        );
        let r = simulate(&s, 42).unwrap();
        assert!(tagged(&r, ALLY, "pearl.model"));
        assert!(tagged(&r, OWNER, "pearl.deep_learning"));
        close(state(&r, OWNER).hp, 100.);
        close(state(&r, ALLY).hp, 100. + 2. * amount);
        close(state(&r, OWNER).energy, 30.);
        close(observed(&r, OWNER, "guard"), 35.);
    }
}

fn company(n: usize, rank: u8) -> Scenario {
    let mut s = elation_scene(
        (0..n)
            .map(|i| (unit(UnitId(i), if i == 0 { 120. } else { 5. }), Front))
            .collect(),
        1,
        true,
    );
    add_elements(&mut s, &[Element::Ice, Element::Fire]);
    s.allies[0].stats.defense = 100.;
    let mut party = vec![build(BASE)];
    party[0].eidolons = rank;
    party[0].initial_energy = Some(180.);
    for (i, kind) in [1502, 1501, 1505].into_iter().take(n - 1).enumerate() {
        party.push(elation_build(UnitId(i + 1), kind));
    }
    s.install_lineup(&party, elation_team(1.)).unwrap();
    s
}

#[test]
fn four_elation_units_grant_the_model_one_extra_turn_and_e2_doubles_temporary_points() {
    for (n, rank, grant) in [(3, 0, 0.), (4, 0, 1.), (4, 2, 2.)] {
        let mut s = company(n, rank);
        measure(
            &mut s,
            ALLY,
            BattleEvent::BattleStart,
            "before",
            Expression::Banger,
        );
        measure(
            &mut s,
            ALLY,
            BattleEvent::BattleStart,
            "pool",
            Expression::Punchlines,
        );
        measure(
            &mut s,
            ALLY,
            BattleEvent::ExtraTurnStart,
            "temporary",
            Expression::Banger,
        );
        measure(
            &mut s,
            ALLY,
            BattleEvent::ExtraTurnStart,
            "temporary_pool",
            Expression::Punchlines,
        );
        s.max_actions = if n == 4 { 2 } else { 1 };
        let mut steps = vec![(0, Ultimate, Some(ALLY))];
        if n == 4 {
            steps.push((1, Basic, Some(UnitId(n))));
        }
        let r = play(&s, &steps);
        assert!(tagged(&r, ALLY, "pearl.model"));
        if n == 4 {
            close(
                observed(&r, ALLY, "temporary") - observed(&r, ALLY, "before"),
                30. * grant,
            );
            close(
                observed(&r, ALLY, "temporary_pool") - observed(&r, ALLY, "pool"),
                60. * grant,
            );
        } else {
            assert!(!state(&r, ALLY)
                .dynamic_values
                .contains_key(&"temporary".into()));
        }
    }
}

#[test]
fn elation_skill_follow_up_is_limited_to_the_actual_target_and_clears_only_the_attacker() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        for rank in [0, 4, 6] {
            let mut s = raw(id, row);
            let mut b = build(id);
            b.eidolons = rank;
            if let Some(owner) = s.mechanics.currency_wars.first_mut() {
                owner.eidolons = rank;
            }
            s.allies[0].stats.speed = 10.;
            s.allies[1].stats.speed = 100.;
            s.mechanics.base_speed.insert(OWNER, 10.);
            s.mechanics.base_speed.insert(ALLY, 100.);
            add_elements(&mut s, &[Element::Thunder]);
            s.allies[1].actions.clear();
            s.max_actions = 100;
            s.max_av = 101.;
            let ally = super::build_at(ALLY, if id == BASE { 1211 } else { 121102 }, Some(0.));
            s.install_lineup(&[b, ally], elation_team(140.)).unwrap();
            let mut control = s.clone();
            control.mechanics.aha_moment.as_mut().unwrap().speed = 1.;
            let c = play(&control, &[(1, Basic, Some(FOE))]);
            let r = play(&s, &[(1, Basic, Some(FOE))]);
            // 好活初始为零，白露的本体普攻正好等于 10% 欢愉基础伤害。
            // 前台三、五魂提高欢愉技等级，后台直接取星级倍率。
            let factor = if rank == 0 {
                1.
            } else {
                let coefficient = if row == Back {
                    0.1
                } else if rank == 4 {
                    0.105
                } else {
                    0.11
                };
                coefficient * 2. * 1.15 / 0.1
            };
            let ordinary = target_loss(&c, FOE);
            assert!(ordinary > 0.);
            close(target_loss(&r, FOE), ordinary * (1. + factor));
            close(target_loss(&r, UnitId(3)), 0.);
            assert!(tagged(&r, OWNER, "pearl.next_attack"));
            assert!(!tagged(&r, ALLY, "pearl.next_attack"));
        }
    }
}

fn partnered(mut b: CharacterBuild, row: BattleRow, ally: u32, energy: f64, crit: f64) -> Scenario {
    b.initial_energy = Some(180.);
    let mut s = raw(b.id, row);
    s.allies[1].stats.crit_rate = crit;
    s.allies[1].actions.clear();
    let mut member = elation_build(ALLY, ally);
    member.initial_energy = Some(energy);
    s.install_lineup(&[b, member], elation_team(1.)).unwrap();
    s.max_actions = 2;
    s
}

#[test]
fn the_models_ultimate_refunds_pearl_once_after_learning() {
    for (id, row, trace) in [
        (BASE, Front, false),
        (BASE, Front, true),
        (S2, Front, true),
        (S2, Back, false),
    ] {
        for stars in 1..=if row == Back { 4 } else { 1 } {
            let mut b = build(id);
            b.traces.b3 = trace;
            b.stars = stars;
            let mut s = partnered(b, row, if id == BASE { 1501 } else { 150102 }, 160., 0.);
            let mut steps = vec![(0, Ultimate, Some(ALLY)), (1, Ultimate, None)];
            if row == Back {
                s.max_actions = 1;
                s.allies[0].initial_energy = 0.;
                steps.remove(0);
            }
            let r = play(&s, &steps);
            let expected = if row == Back {
                50. + 10. * f64::from(stars)
            } else if trace {
                95.
            } else {
                5.
            };
            close(state(&r, OWNER).energy, expected);
            close(state(&r, ALLY).energy, 5.);
            assert!(!tagged(&r, ALLY, "pearl.energy_refund"));
        }
    }
}

#[test]
fn the_model_panel_determines_the_critical_hit_of_the_assisted_ice_damage() {
    for rank in [0, 6] {
        let amounts = [0., 1.].map(|crit| {
            let mut b = build(BASE);
            b.eidolons = rank;
            let s = partnered(b, Front, 1501, 0., crit);
            let r = play(&s, &[(0, Ultimate, Some(ALLY)), (0, Basic, None)]);
            close(target_loss(&r, FOE), target_loss(&r, UnitId(3)));
            target_loss(&r, FOE)
        });
        // 火花带有 20 点好活，暴击伤害为 100%。只提高模特儿暴击率时，
        // 两次模拟的差值应为模特儿提供的欢愉伤害。
        let points = 1. + 5. * 20. / 260.;
        let multiplier = if rank == 0 {
            0.6
        } else {
            (0.66 + 2.4) * 1.1 * 1.15 * 1.2
        };
        close(amounts[1] - amounts[0], 100. * points * multiplier);
    }
}

#[test]
fn model_selection_obeys_the_front_row_in_manual_and_automatic_play() {
    use battle_core::engine::BattleSession;
    let sparxie = UnitId(2);
    for row in [Front, Back] {
        let mut s = elation_scene(
            vec![
                (unit(OWNER, 100.), Front),
                (unit(ALLY, 5.), Front),
                (unit(sparxie, 5.), row),
            ],
            1,
            false,
        );
        add_elements(&mut s, &[Element::Thunder, Element::Fire, Element::Ice]);
        let mut b = build(S2);
        b.initial_energy = Some(180.);
        let a = super::build_at(ALLY, 121102, Some(0.));
        let m = elation_build(sparxie, 150102);
        s.install_lineup(&[b, a, m], elation_team(1.)).unwrap();
        let r = simulate(&s, 5).unwrap();
        assert_eq!(tagged(&r, ALLY, "pearl.model"), row == Back);
        assert_eq!(tagged(&r, sparxie, "pearl.model"), row == Front);
        let mut battle = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut battle);
        let op = d
            .legal
            .iter()
            .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
            .unwrap()
            .clone();
        let choice = battle.submit_targeted(d.id, op, sparxie);
        assert_eq!(choice.is_ok(), row == Front);
        let other = play(&s, &[(0, Ultimate, Some(ALLY))]);
        assert!(tagged(&other, ALLY, "pearl.model"));
    }
}

#[test]
fn model_selection_needs_another_front_character() {
    use battle_core::engine::BattleSession;
    let mut s = raw(S2, Front);
    s.mechanics.currency_wars[1].row = Back;
    let mut b = build(S2);
    b.initial_energy = Some(180.);
    s.install_lineup(&[b, elation_build(ALLY, 150102)], elation_team(1.))
        .unwrap();
    let r = simulate(&s, 1).unwrap();
    assert!(!tagged(&r, ALLY, "pearl.model"));
    close(state(&r, OWNER).energy, 180.);
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut battle);
    assert!(!d
        .legal
        .iter()
        .any(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate));
}

#[test]
fn the_elation_headcount_depends_on_pearls_own_row() {
    for (owner_row, other_row, extra) in [
        (Front, Front, true),
        (Front, Back, false),
        (Back, Front, true),
        (Back, Back, true),
    ] {
        let mut s = elation_scene(
            vec![
                (unit(OWNER, 120.), owner_row),
                (unit(ALLY, 5.), Front),
                (unit(UnitId(2), 5.), other_row),
                (unit(UnitId(3), 5.), Front),
            ],
            1,
            false,
        );
        add_elements(&mut s, &[Element::Thunder, Element::Fire, Element::Ice]);
        let mut b = build(S2);
        b.initial_energy = Some(180.);
        let a = elation_build(ALLY, 150202);
        let m = elation_build(UnitId(2), 150102);
        let n = elation_build(UnitId(3), 150502);
        s.install_lineup(&[b, a, m, n], elation_team(1.)).unwrap();
        s.max_actions = 2;
        measure(
            &mut s,
            ALLY,
            BattleEvent::ExtraTurnStart,
            "extra",
            Expression::Constant { value: 1. },
        );
        let r = simulate(&s, 5).unwrap();
        assert_eq!(
            state(&r, ALLY).dynamic_values.contains_key(&"extra".into()),
            extra,
            "{owner_row:?} {other_row:?}"
        );
    }
}

#[test]
fn the_elation_follow_up_expires_when_pearl_dies_even_if_she_revives() {
    for id in [BASE, S2] {
        for (moment, revive, expected) in [(1., true, 10.), (140., true, 10.), (140., false, 20.)] {
            let mut s = raw(id, Front);
            s.allies[0].initial_hp = 1.;
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.2,
                av_penalty: 0.,
            });
            s.allies[0].stats.speed = 10.;
            s.mechanics.base_speed.insert(OWNER, 10.);
            s.allies[1].stats.speed = 100.;
            s.mechanics.base_speed.insert(ALLY, 100.);
            s.waves[0][0].stats.speed = 120.;
            s.waves[0][0].actions = vec![if revive {
                action("strike", vec![damage(1000., Target::EnemyLowestHp)])
            } else {
                idle()
            }];
            s.max_actions = 100;
            s.max_av = 101.;
            let a = super::build_at(ALLY, if id == BASE { 1215 } else { 121502 }, Some(0.));
            s.install_lineup(&[build(id), a], elation_team(moment))
                .unwrap();
            for (event, mark) in [
                (BattleEvent::Death, "died"),
                (BattleEvent::Revive, "revived"),
            ] {
                measure(
                    &mut s,
                    ALLY,
                    event,
                    mark,
                    Expression::Constant { value: 1. },
                );
            }
            let r = play(&s, &[(1, Basic, Some(FOE))]);
            for mark in ["died", "revived"] {
                assert_eq!(
                    state(&r, ALLY).dynamic_values.contains_key(&mark.into()),
                    revive
                );
            }
            close(target_loss(&r, FOE), expected);
        }
    }
}
