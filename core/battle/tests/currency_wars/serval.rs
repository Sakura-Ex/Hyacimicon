//! 4.8 希露瓦。攻击 10，无暴击、无抗性，单独检查直接伤害和持续伤害。
use super::enemy_loss as loss;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*, modifiers::Property};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const SERVAL: UnitId = UnitId(0);

fn build(id: u32) -> CharacterBuild {
    super::build_at(SERVAL, id, Some(0.))
}
fn scene(b: CharacterBuild, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(SERVAL, 100.), Front), (unit(UnitId(1), 1.), Front)],
        n,
    );
    if b.id == 1103 {
        s.mechanics.currency_wars.clear();
        s.ally_skill_points.initial = 1;
    }
    super::add_elements(&mut s, &[Element::Thunder, Element::Wind]);
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn opening(s: &mut Scenario, id: &str, property: Property, target: Target) {
    let e = timed_status(s, id, StatusKind::Buff, 3, &[property], None, target).unwrap();
    if matches!(property, Property::Dot(_)) {
        s.mechanics
            .modifier_definitions
            .get_mut(&format!("cw/status/{id}"))
            .unwrap()
            .lifetime
            .as_mut()
            .unwrap()
            .event = BattleEvent::NormalTurnStartEnd;
    }
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![e],
    });
}
fn hit(s: &mut Scenario) {
    opening(s, "hit", Property::EffectHit, Target::AllAllies);
}
fn layers(r: &BattleResult, i: usize, t: u32) -> u32 {
    state(r, UnitId(2 + i))
        .modifiers
        .iter()
        .filter(|m| m.source == EventId::Unit(SERVAL) && m.remaining_ticks == Some(t))
        .map(|m| m.stacks)
        .sum()
}

#[test]
fn first_rank_basic_only_hits_one_random_neighbor() {
    for rank in [0, 1] {
        let mut b = build(1103);
        b.eidolons = rank;
        let s = scene(b, 4);
        let r = play(&s, &[(0, Basic, Some(UnitId(3)))]);
        close(loss(&r, 1), 10.);
        close(loss(&r, 0) + loss(&r, 2), 6. * f64::from(rank));
        assert!(loss(&r, 0) == 0. || loss(&r, 2) == 0.);
        close(loss(&r, 3), 0.);
        close(state(&r, SERVAL).energy, 20.);
        assert_eq!(r.ally_skill_points, 2);
    }
}

#[test]
fn blast_applies_shock_before_talent_and_refunds_four_per_target() {
    for rank in [0, 2] {
        let mut b = build(1103);
        b.eidolons = rank;
        let mut s = scene(b, 4);
        hit(&mut s);
        let r = play(&s, &[(0, Skill, Some(UnitId(3)))]);
        for (i, direct) in [6., 14., 6., 0.].into_iter().enumerate() {
            let affected = i < 3;
            close(loss(&r, i), direct + if affected { 7.2 } else { 0. });
            assert_eq!(layers(&r, i, 2), u32::from(affected));
        }
        close(state(&r, SERVAL).energy, if rank == 2 { 42. } else { 30. });
        assert_eq!(r.ally_skill_points, 0);
    }
}

#[test]
fn fourth_rank_applies_then_extends_and_regular_ultimate_cannot_create_shock() {
    for rank in [0, 4] {
        let mut b = build(1103);
        b.eidolons = rank;
        b.initial_energy = Some(100.);
        let s = scene(b, 2);
        let r = play(&s, &[(0, Ultimate, None)]);
        for i in 0..2 {
            close(loss(&r, i), if rank == 4 { 25.2 } else { 18. });
            assert_eq!(layers(&r, i, 4), u32::from(rank == 4));
        }
        close(state(&r, SERVAL).energy, if rank == 4 { 13. } else { 5. });
    }
}

#[test]
fn auto_compares_base_neighbors_and_season_flat_score() {
    for (id, n, points, after) in [(1103, 1, 1, 2), (1103, 3, 1, 0), (110302, 1, 0, 0)] {
        let mut s = scene(build(id), n);
        s.ally_skill_points.initial = points;
        assert_eq!(s.mechanics.ultimate_priority[&SERVAL], 40);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, after);
    }
}

#[test]
fn front_skill_is_free_and_uses_the_starting_notes_before_gaining_one() {
    for (stars, power, count, direct, bounce) in [
        (1, 1.75, 6, 2.4, 5.2),
        (2, 2.8, 9, 3., 6.5),
        (3, 5., 12, 4.32, 9.36),
    ] {
        let mut b = build(110302);
        b.stars = stars;
        let mut s = scene(b, 1);
        hit(&mut s);
        s.mechanics.currency_wars[0].dot_bonus = 0.5;
        let r = play(&s, &[(0, Skill, Some(UnitId(2)))]);
        close(
            loss(&r, 0),
            10. * power * 5. * (direct + 0.72 + f64::from(count) * bounce * 1.5),
        );
        assert_eq!(layers(&r, 0, 2), 1);
        assert_eq!(layers(&r, 0, 3), count);
        assert_eq!(r.ally_skill_points, 0);
        close(state(&r, SERVAL).energy, 20.);
    }
}

#[test]
fn front_bounces_cover_every_enemy_before_repeating_without_spreading_regular_shock() {
    let mut s = scene(build(110302), 4);
    hit(&mut s);
    s.mechanics.currency_wars[0].dot_bonus = 1.;
    let r = play(&s, &[(0, Skill, Some(UnitId(2)))]);
    let mut total = 0;
    for (i, initial) in [2.4, 2.4, 0., 0.].into_iter().enumerate() {
        let n = layers(&r, i, 3);
        assert!((1..=2).contains(&n));
        total += n;
        assert_eq!(layers(&r, i, 2), u32::from(i < 2));
        close(loss(&r, i), 87.5 * (initial + 0.72 + f64::from(n) * 10.4));
    }
    assert_eq!(total, 6);
}

#[test]
fn front_ultimate_extends_electric_effects_but_detonates_all_dots() {
    let mut b = build(110302);
    b.initial_energy = Some(80.);
    let mut s = scene(b, 1);
    hit(&mut s);
    s.max_actions = 2;
    opening(
        &mut s,
        "wind",
        Property::Dot(Element::Wind),
        Target::AllEnemies,
    );
    opening(
        &mut s,
        "electric",
        Property::Dot(Element::Thunder),
        Target::AllEnemies,
    );
    let r = play(&s, &[(0, Skill, Some(UnitId(2))), (0, Ultimate, None)]);
    let own = 87.5 * (2.4 + 6. * 5.2 + 2. * 0.72 + 2. + 1.5 * (4.16 + 6. * 2.08));
    close(loss(&r, 0), own + 1.5 * 20.);
    assert_eq!(layers(&r, 0, 4), 1);
    assert_eq!(layers(&r, 0, 5), 6);
    for (id, t) in [("cw/status/wind", 3), ("cw/status/electric", 5)] {
        assert!(state(&r, UnitId(2))
            .modifiers
            .iter()
            .any(|m| m.id == id && m.remaining_ticks == Some(t)));
    }
}

#[test]
fn front_skill_ticks_both_damage_sources_on_enemy_turn() {
    let mut s = scene(build(110302), 1);
    hit(&mut s);
    s.max_actions = 2;
    s.waves[0][0].stats.speed = 90.;
    let r = simulate(&s, 42).unwrap();
    close(
        loss(&r, 0),
        87.5 * (2.4 + 6. * 5.2 + 0.72 + 4.16 + 6. * 2.08),
    );
    assert_eq!(layers(&r, 0, 1), 1);
    assert_eq!(layers(&r, 0, 2), 6);
}

#[test]
fn back_row_contributes_to_roster_only() {
    let mut s = quantum_scene(
        vec![(unit(SERVAL, 200.), Back), (unit(UnitId(1), 100.), Front)],
        1,
    );
    s.install_lineup_with_fixed_allies(&[build(110302)], TeamBuild::default())
        .unwrap();
    assert!(!s.is_participant(0));
    close(simulate(&s, 42).unwrap().elapsed_av, 100.);
}

#[test]
fn technique_hits_one_and_shocks_all_and_opening_trace_grants_fifteen_energy() {
    let mut b = build(1103);
    b.technique = true;
    b.traces.b2 = true;
    let mut s = scene(b, 2);
    hit(&mut s);
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 0) + loss(&r, 1), 5.);
    for i in 0..2 {
        assert_eq!(layers(&r, i, 3), 1);
    }
    close(state(&r, SERVAL).energy, 15.);
}

#[test]
fn unselected_enemies_with_shock_also_trigger_the_talent_once() {
    let mut b = build(1103);
    b.eidolons = 2;
    let mut s = scene(b, 3);
    opening(
        &mut s,
        "electric",
        Property::Dot(Element::Thunder),
        Target::AllEnemies,
    );
    let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
    close(loss(&r, 0), 17.2);
    close(loss(&r, 1) + loss(&r, 2), 6. + 2. * 7.2);
    close(state(&r, SERVAL).energy, 32.);
}

#[test]
fn basic_break_creates_a_separate_shock_that_the_ultimate_extends() {
    let mut b = build(1103);
    b.initial_energy = Some(80.);
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    let mut s = scene(b, 1);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(2), 10.);
    s.mechanics.max_toughness.insert(UnitId(2), 10.);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(2), vec![Element::Thunder]);
    let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
    close(state(&r, UnitId(2)).toughness, 0.);
    assert_eq!(layers(&r, 0, 2), 1);
    s.max_actions = 2;
    let after = play(&s, &[(0, Basic, Some(UnitId(2))), (0, Ultimate, None)]);
    assert_eq!(layers(&after, 0, 4), 1);
    close(loss(&after, 0) - loss(&r, 0), 18. + 7.2);
}

#[test]
fn automatic_rotation_replays_across_ranks_and_stars() {
    for id in [1103, 110302] {
        for stars in 1..=if id == 1103 { 1 } else { 3 } {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new(SERVAL, id);
                b.stars = stars;
                b.eidolons = rank;
                let mut s = scene(b, 3);
                s.max_actions = 9;
                let r = simulate(&s, 404).unwrap();
                assert!(loss(&r, 0) + loss(&r, 1) + loss(&r, 2) > 0.);
                assert_eq!(
                    format!("{r:?}"),
                    format!("{:?}", simulate(&s, 404).unwrap())
                );
            }
        }
    }
}

#[test]
fn notes_reach_their_cap_and_rock_stops_at_one_hundred_layers() {
    // SkillPC01 初始层数加可增加的层数。满层后再打两次，用伤害校验实际弹射次数。
    for (stars, initial, cap, power, direct, bounce) in [
        (1, 6, 18, 1.75, 2.4, 5.2),
        (2, 9, 27, 2.8, 3., 6.5),
        (3, 12, 36, 5., 4.32, 9.36),
    ] {
        let mut b = build(110302);
        b.stars = stars;
        let mut s = scene(b, 1);
        s.max_av = 3000.;
        s.waves[0][0].initial_hp = 1e8;
        s.waves[0][0].stats.max_hp = 1e8;
        for casts in [2, cap - initial, cap - initial + 2] {
            s.max_actions = casts;
            let r = play(&s, &vec![(0, Skill, Some(UnitId(2))); casts as usize]);
            let total: u32 = (0..casts).map(|i| (initial + i).min(cap)).sum();
            assert_eq!(layers(&r, 0, 3), total.min(100));
            let expected =
                50. * power * ((direct + 0.72) * f64::from(casts) + bounce * f64::from(total));
            let actual = 1e8 - state(&r, UnitId(2)).hp;
            assert!(
                (actual - expected).abs() < 1e-5,
                "{stars} stars, {casts} skills: {actual} vs {expected}"
            );
            close(
                state(&r, SERVAL).dynamic_values[&"serval.scale".into()],
                f64::from((initial + casts).min(cap)),
            );
        }
    }
}

#[test]
fn damage_bonus_checks_current_shock_once_even_with_two_sources() {
    for rank in [5, 6] {
        let mut b = build(1103);
        b.eidolons = rank;
        let mut s = scene(b, 1);
        opening(
            &mut s,
            "peer_shock",
            Property::Dot(Element::Thunder),
            Target::AllEnemies,
        );
        hit(&mut s);
        let r = play(&s, &[(0, Skill, Some(UnitId(2)))]);
        let bonus = if rank == 6 { 1.3 } else { 1. };
        close(loss(&r, 0), (15.4 + 7.92) * bonus);
        assert_eq!(layers(&r, 0, 2), 1);
        s.max_actions = 2;
        s.waves[0][0].stats.speed = 90.;
        let after = play(&s, &[(0, Skill, Some(UnitId(2)))]);
        close(loss(&after, 0) - loss(&r, 0), 10. + 11.44 * bonus);
    }
}

#[test]
fn after_a_kill_the_next_basic_uses_increased_attack() {
    let mut b = build(1103);
    b.traces.b3 = true;
    let mut s = scene(b, 2);
    s.max_actions = 2;
    s.waves[0][0].initial_hp = 1.;
    let r = play(
        &s,
        &[(0, Basic, Some(UnitId(2))), (0, Basic, Some(UnitId(3)))],
    );
    close(loss(&r, 1), 12.);
}

#[test]
fn each_star_has_its_own_detonation_ratio_and_front_correction() {
    for (stars, power, ratio, ult) in [(1, 1.75, 1.5, 2.), (2, 2.8, 2., 2.5), (3, 5., 3., 3.6)] {
        let mut b = build(110302);
        b.stars = stars;
        b.initial_energy = Some(100.);
        let mut s = scene(b, 1);
        opening(
            &mut s,
            "wind",
            Property::Dot(Element::Wind),
            Target::AllEnemies,
        );
        let r = play(&s, &[(0, Ultimate, None)]);
        close(loss(&r, 0), 50. * power * ult + 10. * ratio);
        close(state(&r, SERVAL).energy, 5.);
    }
}

#[test]
fn a_shock_from_kafka_is_extended_without_replacing_its_source() {
    let mut b = build(1103);
    b.initial_energy = Some(100.);
    b.eidolons = 4;
    const KAFKA: UnitId = UnitId(1);
    let k = super::build_at(KAFKA, 1005, Some(120.));
    let mut s = quantum_scene(
        vec![(unit(SERVAL, 100.), Front), (unit(KAFKA, 90.), Front)],
        1,
    );
    s.mechanics.currency_wars.clear();
    s.max_actions = 2;
    s.install_lineup(&[k, b], TeamBuild::default()).unwrap();
    let r = play(&s, &[(1, Ultimate, None), (0, Ultimate, None)]);
    let target = state(&r, UnitId(2));
    assert!(target
        .modifiers
        .iter()
        .any(|m| m.source == EventId::Unit(KAFKA) && m.remaining_ticks == Some(4)));
    assert_eq!(layers(&r, 0, 4), 0);
    close(state(&r, SERVAL).energy, 9.);
}

#[test]
fn repeated_enemy_templates_keep_independent_resistance_and_explicit_profiles() {
    use battle_core::elements::ElementProfile;
    // 相同敌人模板跨波次出现时，每个实例独立编号，公共抗性也要分别登记。
    for shared in [true, false] {
        for explicit in [None, Some(0.), Some(0.2)] {
            let mut first = unit(UnitId(1), 1.);
            first.initial_hp = 1.;
            let mut second = unit(UnitId(2), 1.);
            second.stats.resistance = 0.5;
            let mut s = scenario(vec![unit(SERVAL, 100.)], vec![vec![first], vec![second]]);
            s.max_actions = 2;
            if let Some(value) = explicit {
                let profile = ElementProfile {
                    damage_bonus: Default::default(),
                    resistance: [(Element::Thunder, value)].into(),
                };
                if shared {
                    s.mechanics
                        .element_profiles
                        .insert(UnitId(1), profile.clone());
                }
                s.mechanics.element_profiles.insert(UnitId(2), profile);
            }
            s.install_lineup(&[build(1103)], TeamBuild::default())
                .unwrap();
            let r = play(&s, &[(0, Basic, None), (0, Basic, None)]);
            let survivor = r.units.iter().find(|u| !u.ally && u.alive).unwrap();
            assert_eq!(survivor.id, UnitId(2));
            close(1000. - survivor.hp, 10. * (1. - explicit.unwrap_or(0.5)));
        }
    }
}

#[test]
fn a_repeated_enemy_uses_its_own_resistance_for_breaks_and_requires_unprepared_elements() {
    use battle_core::{elements::DamageElement, expression::Expression};
    let mut first = unit(UnitId(1), 1.);
    first.initial_hp = 1.;
    let mut second = unit(UnitId(2), 1.);
    second.stats.resistance = 0.5;
    second.stats.toughness_broken = false;
    let mut s = scenario(vec![unit(SERVAL, 100.)], vec![vec![first], vec![second]]);
    s.max_actions = 2;
    let mut b = build(1103);
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    for id in [UnitId(1), UnitId(2)] {
        s.mechanics.toughness.insert(id, 10.);
        s.mechanics.max_toughness.insert(id, 10.);
        s.mechanics
            .natural_weaknesses
            .insert(id, vec![Element::Thunder]);
    }
    s.install_lineup(&[b], TeamBuild::default()).unwrap();

    let loss = |s: &Scenario| {
        let r = play(s, &[(0, Basic, None), (0, Basic, None)]);
        let survivor = r.units.iter().find(|u| !u.ally && u.alive).unwrap();
        assert_eq!(survivor.id, UnitId(2));
        close(survivor.toughness, 0.);
        1000. - survivor.hp
    };
    let resisted = loss(&s);
    assert!(resisted > 5.);
    #[cfg(feature = "diagnostics")]
    {
        let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        close(loss(&restored), resisted);
    }
    for id in [UnitId(1), UnitId(2)] {
        s.mechanics
            .element_profiles
            .get_mut(&id)
            .unwrap()
            .resistance
            .insert(Element::Thunder, 0.);
    }
    close(loss(&s), 2. * resisted);

    s.mechanics
        .element_profiles
        .get_mut(&SERVAL)
        .unwrap()
        .damage_bonus
        .insert(Element::Ice, 0.);
    // 替换整张动作表时一并移除旧动作的选招和选敌规则。
    s.mechanics.auto_profiles.remove(&SERVAL);
    s.mechanics.auto_blast_attacks.remove(&SERVAL);
    s.mechanics.break_blast_targets.remove(&SERVAL);
    s.allies[0].actions = vec![action(
        "ice",
        vec![Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 1. },
            flat: Expression::Constant { value: 0. },
            element: DamageElement::Fixed {
                element: Element::Ice,
            },
            attack_type: AttackType::Direct,
            can_crit: false,
            target: Target::AllEnemies,
        }],
    )];
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("missing element resistance"));
}

#[test]
fn named_notes_feed_the_bound_bounce_count_without_leaking_across_forks() {
    use battle_core::engine::BattleSession;
    let mut s = scene(build(110302), 1);
    hit(&mut s);
    s.mechanics
        .dynamic_values
        .get_mut(&SERVAL)
        .unwrap()
        .insert("serval.scale".into(), 2.);
    let mut parent = BattleSession::new(&s, 42).unwrap();
    let _ = super::next_decision(&mut parent);
    let child = parent.fork().unwrap();
    let skill = super::play_steps(&s, child, &[(0, Skill, Some(UnitId(2)))]);
    close(
        state(&skill, SERVAL).dynamic_values[&"serval.scale".into()],
        3.,
    );
    assert_eq!(layers(&skill, 0, 3), 2);
    let basic = super::play_steps(&s, parent, &[(0, Basic, Some(UnitId(2)))]);
    close(
        state(&basic, SERVAL).dynamic_values[&"serval.scale".into()],
        2.,
    );
    assert_eq!(layers(&basic, 0, 3), 0);
}

#[test]
fn technique_checks_existing_shock_before_applying_its_own() {
    for preexisting in [false, true] {
        let mut b = build(1103);
        b.technique = true;
        b.eidolons = 2;
        let mut s = scene(b, 2);
        if preexisting {
            opening(
                &mut s,
                "electric",
                Property::Dot(Element::Thunder),
                Target::AllEnemies,
            );
            let prior = s.mechanics.triggers.pop().unwrap();
            s.mechanics.register_trigger_at(-93, prior);
        }
        hit(&mut s);
        s.max_av = 1.;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, SERVAL).energy, if preexisting { 8. } else { 0. });
        close(
            loss(&r, 0) + loss(&r, 1),
            5. + if preexisting { 14.4 } else { 0. },
        );
    }
}

#[test]
fn season_skill_ties_basic_on_an_isolated_low_health_enemy() {
    // S2 战技免耗，只有普攻回复一点。
    for (points, expected) in [(1, 2), (2, 3), (3, 3)] {
        let mut s = scene(build(110302), 1);
        s.ally_skill_points.initial = points;
        let enemy = &mut s.waves[0][0];
        enemy.initial_hp = enemy.stats.max_hp * 0.1;
        enemy.stats.toughness_broken = false;
        s.mechanics
            .natural_weaknesses
            .insert(enemy.id, vec![Element::Wind]);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, expected);
    }
}

#[test]
fn basic_at_each_side_of_the_third_rank_boundary_uses_the_basic_track() {
    for (rank, level, expected) in [(2, 1, 5.), (3, 1, 6.), (2, 6, 10.), (3, 6, 11.)] {
        let mut b = build(1103);
        b.eidolons = rank;
        b.levels.basic = level;
        b.levels.skill = 4;
        let r = play(&scene(b, 1), &[(0, Basic, Some(UnitId(2)))]);
        close(loss(&r, 0), expected);
        close(state(&r, SERVAL).energy, 20.);
        assert_eq!(r.ally_skill_points, 2);
    }
}
