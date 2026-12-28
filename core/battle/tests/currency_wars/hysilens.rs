//! 海瑟音 4.8。固定攻击 10，按敌人、攻击实例和结算窗口分别观察持续伤害。
use super::{add_elements, build_at, elation_scene, enemy_loss, play};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*, modifiers::Property};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const BASE: u32 = 1410;
const S2: u32 = 141002;
const HYSILENS: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FIRST: UnitId = UnitId(2);
const SECOND: UnitId = UnitId(3);
fn raw(id: u32, row: BattleRow, n: usize) -> Scenario {
    let mut s = elation_scene(
        vec![(unit(HYSILENS, 100.), row), (unit(ALLY, 1.), Front)],
        n,
        id == BASE,
    );
    add_elements(&mut s, &[Element::Wind, Element::Fire, Element::Thunder]);
    s
}
fn build(id: u32) -> CharacterBuild {
    build_at(HYSILENS, id, Some(0.))
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn dots(s: &Scenario, r: &BattleResult, foe: UnitId) -> Vec<Element> {
    state(r, foe)
        .modifiers
        .iter()
        .filter(|m| m.source == EventId::Unit(HYSILENS))
        .filter_map(|m| {
            s.mechanics.modifier_definitions[&m.id]
                .properties
                .iter()
                .find_map(|p| match p.property {
                    Property::Dot(e) => Some(e),
                    Property::CappedBleed { .. } => Some(Element::Physical),
                    _ => None,
                })
        })
        .collect()
}

#[test]
fn basic_only_marks_selected_target_and_recovers_resources() {
    for id in [BASE, S2] {
        let s = install(raw(id, Front, 3), build(id));
        let r = play(&s, &[(0, Basic, Some(SECOND))]);
        for i in 0..3 {
            let multiplier = if id == S2 { 1.25 * 2.25 } else { 1. };
            close(
                enemy_loss(&r, i),
                if i == 1 { 10. * multiplier } else { 0. },
            );
            assert_eq!(dots(&s, &r, s.waves[0][i].id).len(), usize::from(i == 1));
        }
        close(state(&r, HYSILENS).energy, 20.);
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn skill_applies_vulnerability_before_its_area_hit() {
    for (level, direct, bonus) in [(1, 7., 0.10), (10, 14., 0.20)] {
        let mut b = build(BASE);
        b.levels.skill = level;
        let s = install(raw(BASE, Front, 3), b);
        let r = play(&s, &[(0, Skill, None)]);
        for i in 0..3 {
            close(enemy_loss(&r, i), direct * (1. + bonus));
            assert_eq!(dots(&s, &r, s.waves[0][i].id).len(), 1);
        }
        close(state(&r, HYSILENS).energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
    }
}

#[test]
fn one_multi_hit_attack_applies_once_to_each_enemy_and_e1_duplicates_the_same_element() {
    for rank in [0, 1] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let mut s = raw(BASE, Front, 2);
        s.allies[1].stats.speed = 150.;
        s.allies[1].actions = vec![action(
            "multi",
            vec![Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies); 3],
            }],
        )];
        let s = install(s, b);
        let r = play(&s, &[(1, Basic, None)]);
        for id in [FIRST, SECOND] {
            let elements = dots(&s, &r, id);
            assert_eq!(elements.len(), 1 + usize::from(rank));
            assert!(elements.iter().all(|e| *e == elements[0]));
        }
    }
}

#[test]
fn random_bounce_does_not_mark_unhit_candidates() {
    let mut s = raw(BASE, Front, 4);
    s.allies[1].stats.speed = 150.;
    s.allies[1].actions = vec![action(
        "bounce",
        vec![Effect::DynamicBounce {
            selection: BounceSelection::Random,
            hits: battle_core::expression::Expression::Constant { value: 1. },
            repeat_factor: 1.,
            effects: vec![damage(10., Target::ContextTarget)],
        }],
    )];
    let s = install(s, build(BASE));
    for seed in 1..=6 {
        let r = simulate(&s, seed).unwrap();
        let mut total = 0;
        for i in 0..4 {
            let count = dots(&s, &r, s.waves[0][i].id).len();
            assert_eq!(count, usize::from(enemy_loss(&r, i) > 0.));
            total += count;
        }
        assert_eq!(total, 1);
    }
}

#[test]
fn auto_keeps_last_point_and_refreshes_at_full_points() {
    for (points, energy) in [(1, 20.), (2, 30.), (5, 30.)] {
        let mut s = install(raw(BASE, Front, 2), build(BASE));
        s.ally_skill_points.initial = points;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, HYSILENS).energy, energy);
    }
}

#[test]
fn technique_and_next_two_attacks_fill_distinct_elements() {
    let mut b = build(BASE);
    b.technique = true;
    let mut s = install(raw(BASE, Front, 2), b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Basic, Some(FIRST)); 2]);
    let marked = dots(&s, &r, FIRST);
    for e in [
        Element::Wind,
        Element::Fire,
        Element::Thunder,
        Element::Physical,
    ] {
        assert!(marked.contains(&e), "{marked:?}");
    }
    assert_eq!(dots(&s, &r, SECOND).len(), 2);
}

#[test]
fn opening_zone_adds_one_point_and_one_non_recursive_tick() {
    for zone in [false, true] {
        let mut b = build(BASE);
        b.traces.b1 = zone;
        let mut s = raw(BASE, Front, 1);
        s.waves[0][0].stats.speed = 90.;
        s.max_actions = 2;
        let s = install(s, b);
        let r = play(&s, &[(0, Basic, Some(FIRST))]);
        close(enemy_loss(&r, 0), 10. + 2.5 + if zone { 8. } else { 0. });
        assert_eq!(r.ally_skill_points, if zone { 5 } else { 4 });
    }
}

#[test]
fn hidden_enemy_takes_zone_damage_during_its_tick_without_carrying_it_forward() {
    let mut b = build(S2);
    b.traces.b1 = true;
    let mut s = raw(S2, Front, 2);
    s.waves[0][0].stats.speed = 150.;
    allied_dots(&mut s, 1);
    let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
    s.mechanics
        .register_trigger(Trigger::new(FIRST, BattleEvent::WaveStart, vec![hide]));
    let mut s = install(s, b);
    let first = simulate(&s, 42).unwrap();
    close(enemy_loss(&first, 0), 10. + 8. * 1.25 * 2.25);
    close(state(&first, HYSILENS).energy, 1.);
    s.max_actions = 2;
    let next = play(&s, &[(0, Basic, Some(SECOND))]);
    close(enemy_loss(&next, 0), enemy_loss(&first, 0));
    close(state(&next, HYSILENS).energy, 21.);
}

#[test]
fn second_eidolon_shares_the_source_accuracy_bonus_only_during_the_zone() {
    for (rank, zone, hit, expected) in [
        (1, true, 1.2, 10.),
        (2, false, 1.2, 10.),
        (2, true, 0.69, 10.),
        (2, true, 0.70, 11.5),
        (2, true, 1.4, 19.),
    ] {
        let mut b = build(BASE);
        b.eidolons = rank;
        b.traces.b1 = zone;
        b.traces.b3 = true;
        let mut s = raw(BASE, Front, 1);
        s.allies[1].stats.speed = 150.;
        s.allies[1].actions = vec![action("strike", vec![damage(10., Target::AllEnemies)])];
        let accuracy = timed_status(
            &mut s,
            "accuracy",
            StatusKind::Buff,
            3,
            &[Property::EffectHit],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut("cw/status/accuracy")
            .unwrap()
            .properties[0]
            .value = battle_core::expression::Expression::Constant { value: hit };
        s.mechanics.triggers.push(Trigger::new(
            HYSILENS,
            BattleEvent::BattleStart,
            vec![accuracy],
        ));
        let opening = install(s.clone(), b.clone());
        close(
            enemy_loss(&play(&opening, &[(1, Basic, None)]), 0),
            expected,
        );
        if !zone {
            continue;
        }
        // 队友在展开结界时不可选，自己行动时恢复可选。比较两次截断的伤害差以扣除大招直伤。
        let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
        s.mechanics
            .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![hide]));
        s.allies[1].actions[0].effects.insert(
            0,
            Effect::RevokeModifier {
                id: "cw/status/hide".into(),
            },
        );
        b.initial_energy = Some(110.);
        b.traces.b1 = false;
        let mut scene = install(s, b);
        let before = play(&scene, &[(0, Ultimate, None)]);
        scene.max_actions = 2;
        let after = play(&scene, &[(0, Ultimate, None), (1, Basic, None)]);
        close(enemy_loss(&after, 0) - enemy_loss(&before, 0), expected);
    }
}

fn allied_dots(s: &mut Scenario, count: usize) {
    for i in 0..count {
        let effect = timed_status(
            s,
            &format!("seed{i}"),
            StatusKind::Debuff,
            3,
            &[Property::Dot(Element::Wind)],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut(&format!("cw/status/seed{i}"))
            .unwrap()
            .lifetime
            .as_mut()
            .unwrap()
            .event = BattleEvent::NormalTurnStartEnd;
        s.mechanics
            .triggers
            .push(Trigger::new(ALLY, BattleEvent::BattleStart, vec![effect]));
    }
}

#[test]
fn zone_limit_is_per_target_and_only_caps_echoes() {
    for count in [0, 1, 7, 8, 9] {
        let mut b = build(BASE);
        b.initial_energy = Some(110.);
        b.traces.b2 = true;
        let mut s = raw(BASE, Front, 2);
        allied_dots(&mut s, count);
        let s = install(s, b);
        let r = play(&s, &[(0, Ultimate, None)]);
        for i in 0..2 {
            close(
                enemy_loss(&r, i),
                20. + 1.5 * (10. * count as f64 + 2.5) + 8. * (count + 1).min(8) as f64,
            );
        }
        close(state(&r, HYSILENS).energy, 5.);
    }
}

#[test]
fn backline_auto_skill_scales_by_stars_and_costs_no_points() {
    for (stars, strength, skill, vuln, speed) in [
        (1, 1.25, 1.8, 0.15, 160.),
        (2, 2., 2.25, 0.2, 200.),
        (3, 2.75, 3.24, 0.25, 240.),
        (4, 3.5, 5.04, 0.30, 280.),
    ] {
        let mut b = build(S2);
        b.stars = stars;
        let s = install(raw(S2, Back, 2), b);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, HYSILENS).speed, speed);
        close(state(&r, HYSILENS).energy, 30.);
        assert_eq!(r.ally_skill_points, 3);
        for i in 0..2 {
            close(
                enemy_loss(&r, i),
                10. * skill * strength * 2.25 * 1.9 * (1. + vuln),
            );
        }
    }
}

#[test]
fn ultimate_uses_previous_count_then_credits_growth_and_energy_per_echo() {
    for row in [Front, Back] {
        for (stars, chimera, refund) in [(1, 0, 0.), (2, 1, 5.), (3, 2, 10.), (4, 3, 20.)] {
            let run = |previous| {
                let mut s = raw(S2, row, 2);
                let mut b = build(S2);
                b.stars = stars;
                b.initial_energy = Some(110.);
                b.traces.b2 = true;
                s.install_lineup_with_fixed_allies(
                    &[b],
                    TeamBuild {
                        hysilens_ultimates: previous,
                        hysilens_chimera_stars: chimera,
                        ..Default::default()
                    },
                )
                .unwrap();
                if row == Front {
                    play(&s, &[(0, Ultimate, None)])
                } else {
                    simulate(&s, 42).unwrap()
                }
            };
            let fresh = run(0);
            let carried = run(3);
            let strength = [1.25, 2., 2.75, 3.5][usize::from(stars - 1)];
            let factor = strength * 2.25 * if row == Back { 1.9 } else { 1. };
            close(
                state(&fresh, HYSILENS).dynamic_values[&"hysilens.ultimates".into()],
                1.,
            );
            close(
                state(&carried, HYSILENS).dynamic_values[&"hysilens.ultimates".into()],
                4.,
            );
            close(state(&carried, HYSILENS).energy, 5. + 2. + refund);
            for i in 0..2 {
                close(
                    enemy_loss(&carried, i) - enemy_loss(&fresh, i),
                    10. * 3. * 0.04 * f64::from(stars) * factor,
                );
                if row == Front {
                    close(enemy_loss(&fresh, i), (20. + 2.5 * 1.5 + 8.) * factor);
                }
            }
        }
    }
}

#[test]
fn invalid_chimera_rolls_back_the_entire_lineup() {
    let mut s = raw(S2, Back, 1);
    let err = super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(
            &[build(S2)],
            TeamBuild {
                hysilens_chimera_stars: 4,
                ..Default::default()
            },
        )
    });
    assert!(err.contains("503"), "{err}");
}

#[test]
fn e1_amplifies_dots_only_and_e6_extends_the_individual_cap() {
    for (rank, limit, direct, dot, zone) in [(1, 8., 20., 2.5, 8.), (6, 12., 21.6, 2.75, 10.8)] {
        let mut b = build(BASE);
        b.initial_energy = Some(110.);
        b.eidolons = rank;
        b.traces.b2 = true;
        let mut s = raw(BASE, Front, 1);
        allied_dots(&mut s, 11);
        let s = install(s, b);
        let r = play(&s, &[(0, Ultimate, None)]);
        let resistance = if rank == 6 { 1.2 } else { 1. };
        close(
            enemy_loss(&r, 0),
            resistance * (direct + 1.16 * ((110. + 2. * dot) * 1.5 + limit * zone)),
        );
    }
}

fn mixed(reverse: bool, row: BattleRow) -> Scenario {
    let mut s = raw(S2, row, 3);
    s.allies[1].stats.speed = 90.;
    s.mechanics.base_speed.insert(ALLY, 90.);
    for foe in &mut s.waves[0] {
        foe.stats.speed = 75.;
    }
    let mut sea = build(S2);
    sea.initial_energy = Some(110.);
    sea.traces.b1 = true;
    let mut healer = build_at(ALLY, 140902, Some(140.));
    healer.levels.memosprite_skill = 6;
    healer.levels.memosprite_talent = 6;
    let mut party = [sea, healer];
    if reverse {
        party.reverse();
    }
    s.install_lineup(&party, TeamBuild::default()).unwrap();
    s.max_actions = 16;
    s
}
#[test]
fn hyacine_and_hysilens_keep_automatic_targets_across_registration_order() {
    for row in [Front, Back] {
        let a = simulate(&mixed(false, row), 42).unwrap();
        let b = simulate(&mixed(true, row), 42).unwrap();
        assert_eq!(a.actions, 16);
        assert!(enemy_loss(&a, 0) > 0.);
        assert!(state(&a, ALLY)
            .dynamic_values
            .contains_key(&"hyacine.healing".into()));
        for id in [HYSILENS, ALLY, FIRST, SECOND, UnitId(4)] {
            close(state(&a, id).hp, state(&b, id).hp);
            close(state(&a, id).energy, state(&b, id).energy);
            assert_eq!(state(&a, id).dynamic_values, state(&b, id).dynamic_values);
        }
    }
}
#[cfg(feature = "diagnostics")]
#[test]
fn replay_retains_sprite_healing_zone_and_random_selection() {
    for row in [Front, Back] {
        let s = mixed(false, row);
        let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let run = |s: &Scenario| serde_json::to_value(simulate(s, 42).unwrap()).unwrap();
        assert_eq!(run(&s), run(&restored));
    }
}

#[test]
fn automatic_checks_live_vulnerability_and_season_priority() {
    for id in [BASE, S2] {
        for (points, left) in [(5, 5), (6, 4)] {
            let mut s = install(raw(id, Front, 2), build(id));
            s.ally_skill_points.maximum = 6;
            s.ally_skill_points.initial = points;
            s.max_actions = 2;
            assert_eq!(
                s.mechanics.ultimate_priority[&HYSILENS],
                if id == BASE { 20 } else { 30 }
            );
            assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, left);
        }
    }
    assert_eq!(
        install(raw(S2, Back, 2), build(S2))
            .mechanics
            .ultimate_priority[&HYSILENS],
        30
    );
}
