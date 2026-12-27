use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const JIAOQIU: UnitId = UnitId(0);

fn build(id: u32) -> CharacterBuild {
    super::build_at(JIAOQIU, id, Some(0.))
}
fn scene(b: CharacterBuild, n: usize) -> Scenario {
    let mut s = quantum_scene(vec![(unit(JIAOQIU, 100.), Front)], n);
    for foe in &mut s.waves[0] {
        foe.actions = vec![action("foe_strike", vec![damage(1., Target::AllEnemies)])];
    }
    if b.id == 1218 {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = 3;
    s.mechanics.base_attack.insert(JIAOQIU, 10.);
    s.install_lineup(&[b], TeamBuild::default()).unwrap();
    s
}
fn layers(r: &BattleResult, id: UnitId) -> u32 {
    state(r, id)
        .modifiers
        .iter()
        .filter(|m| m.id == "jiaoqiu/ashen_roast")
        .map(|m| m.stacks)
        .sum()
}
#[test]
fn automatic_skill_requires_three_points_and_prefers_two_neighbors() {
    for id in [1218, 121802] {
        let mut s = scene(build(id), 3);
        assert_eq!(s.mechanics.ultimate_priority[&JIAOQIU], 20);
        s.ally_skill_points.initial = 2;
        s.waves[0][2].initial_hp *= 0.2;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 3);
        assert_eq!(layers(&r, UnitId(3)), 1);
        s.ally_skill_points.initial = 3;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        assert_eq!(layers(&r, UnitId(2)), 2);
        assert_eq!(layers(&r, UnitId(1)), 1);
    }
}
#[test]
fn basic_and_blast_apply_one_stack_per_hit_enemy_plus_one_at_center() {
    let s = scene(build(1218), 4);
    let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
    close(state(&r, JIAOQIU).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
    assert_eq!(layers(&r, UnitId(2)), 1);
    close(state(&r, UnitId(1)).hp, 100000.);
    let r = play(&s, &[(0, Skill, Some(UnitId(3)))]);
    assert_eq!(
        [UnitId(1), UnitId(2), UnitId(3), UnitId(4)].map(|id| layers(&r, id)),
        [0, 1, 2, 1]
    );
    close(state(&r, JIAOQIU).energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn repeated_hits_cap_at_five_and_refresh_duration() {
    let mut s = scene(build(1218), 1);
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Skill, Some(UnitId(1))),
            (0, Skill, Some(UnitId(1))),
            (0, Skill, Some(UnitId(1))),
            (0, Basic, Some(UnitId(1))),
        ],
    );
    assert_eq!(layers(&r, UnitId(1)), 5);
    let m = state(&r, UnitId(1))
        .modifiers
        .iter()
        .find(|m| m.id == "jiaoqiu/ashen_roast")
        .unwrap();
    assert_eq!(m.remaining_ticks, Some(2));
}
#[test]
fn normal_tick_uses_one_dot_and_separate_vulnerability_at_each_star() {
    for (id, stars, level, ratio, amp) in [
        (1218, 1, 10, 1.8, 0.15),
        (121802, 1, 6, 2.7, 0.18),
        (121802, 1, 10, 3.6, 0.24),
        (121802, 2, 10, 4.5, 0.30),
        (121802, 3, 10, 6.48, 0.36),
    ] {
        let mut b = build(id);
        b.stars = stars;
        b.levels.talent = level;
        let mut s = scene(b, 1);
        s.waves[0][0].stats.speed = 80.;
        let before = play(&s, &[(0, Basic, Some(UnitId(1)))]);
        s.max_actions = 2;
        s.max_av = 140.;
        let after = play(&s, &[(0, Basic, Some(UnitId(1)))]);
        let strength = if id == 1218 {
            1.
        } else {
            [3., 4.8, 6.6][stars as usize - 1]
        };
        close(
            state(&before, UnitId(1)).hp - state(&after, UnitId(1)).hp,
            10. * ratio * strength * (1. + amp),
        );
        assert_eq!(layers(&after, UnitId(1)), 1);
    }
}
#[test]
fn ultimate_equalizes_before_the_final_stack_and_war_start_refills_energy() {
    for id in [1218, 121802] {
        let mut b = build(id);
        b.initial_energy = Some(if id == 1218 { 70. } else { 20. });
        let mut s = scene(b, 4);
        s.max_actions = 2;
        s.max_av = 140.;
        let r = play(&s, &[(0, Skill, Some(UnitId(1))), (0, Ultimate, None)]);
        for enemy in [UnitId(1), UnitId(2), UnitId(3), UnitId(4)] {
            assert_eq!(layers(&r, enemy), 3);
        }
        close(state(&r, JIAOQIU).energy, 5.);
    }
}
#[test]
fn back_position_contributes_no_abilities() {
    let mut s = quantum_scene(
        vec![(unit(JIAOQIU, 100.), Back), (unit(UnitId(1), 120.), Front)],
        1,
    );
    s.install_lineup_with_fixed_allies(&[build(121802)], TeamBuild::default())
        .unwrap();
    assert!(!s.is_participant(0));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(layers(&r, UnitId(2)), 0);
}
#[test]
fn all_stars_and_ranks_replay_in_a_mixed_elation_and_dot_team() {
    for rank in 0..=6 {
        for stars in 1..=3 {
            let mut s = quantum_scene(
                vec![
                    (unit(JIAOQIU, 104.), Front),
                    (unit(UnitId(1), 98.), Front),
                    (unit(UnitId(2), 94.), Back),
                    (unit(UnitId(3), 91.), Back),
                ],
                3,
            );
            s.max_actions = 16;
            for foe in &mut s.waves[0] {
                foe.stats.speed = 90.;
            }
            let mut party = [
                CharacterBuild::new(JIAOQIU, 121802),
                CharacterBuild::new(UnitId(2), 120302),
                CharacterBuild::new(UnitId(3), 150202),
                CharacterBuild::new(UnitId(1), 100502),
            ];
            for b in &mut party {
                b.stars = stars;
                b.eidolons = rank;
            }
            let mut reversed = s.clone();
            s.install_lineup(&party, super::elation_team(100.)).unwrap();
            party.reverse();
            reversed
                .install_lineup(&party, super::elation_team(100.))
                .unwrap();
            for seed in [1, 42, 123] {
                let r = simulate(&s, seed).unwrap();
                let other = simulate(&reversed, seed).unwrap();
                close(r.elapsed_av, other.elapsed_av);
                assert_eq!(r.ally_skill_points, other.ally_skill_points);
                for id in [
                    JIAOQIU,
                    UnitId(2),
                    UnitId(1),
                    UnitId(3),
                    UnitId(4),
                    UnitId(5),
                    UnitId(6),
                ] {
                    close(state(&r, id).hp, state(&other, id).hp);
                    close(state(&r, id).energy, state(&other, id).energy);
                }
                assert!(state(&r, UnitId(4)).hp < 100000.);
            }
        }
    }
}

#[test]
fn extra_detonation_samples_distinct_effects_without_spending_duration() {
    use battle_core::{elements::Element, expression::Expression, modifiers::Property};
    let mut results = std::collections::BTreeSet::new();
    for count in [0, 2, 4] {
        let mut s = quantum_scene(vec![(unit(UnitId(0), 120.), Front)], 1);
        for profile in s.mechanics.element_profiles.values_mut() {
            profile.damage_bonus.insert(Element::Fire, 0.);
            profile.resistance.insert(Element::Fire, 0.);
        }
        let mut effects = vec![];
        for (id, ratio) in [("a", 1.), ("b", 2.), ("c", 4.)] {
            let dot = timed_status(
                &mut s,
                id,
                StatusKind::Debuff,
                3,
                &[Property::Dot(Element::Fire)],
                None,
                Target::AllEnemies,
            )
            .unwrap();
            let def = s
                .mechanics
                .modifier_definitions
                .get_mut(&format!("cw/status/{id}"))
                .unwrap();
            def.properties[0].value = Expression::Constant { value: ratio };
            def.lifetime.as_mut().unwrap().event = BattleEvent::NormalTurnStartEnd;
            effects.push(dot);
        }
        effects.push(Effect::DetonateRandom {
            count,
            target: Target::AllEnemies,
        });
        s.allies[0].actions = vec![action("sample", effects)];
        for seed in 1..=32 {
            let r = simulate(&s, seed).unwrap();
            let foe = state(&r, UnitId(1));
            assert_eq!(foe.modifiers.len(), 3);
            assert!(foe.modifiers.iter().all(|m| m.remaining_ticks == Some(3)));
            let loss = 100000. - foe.hp;
            match count {
                0 => close(loss, 0.),
                2 => {
                    assert!([30., 50., 60.].contains(&loss));
                    results.insert(loss as i32);
                }
                _ => close(loss, 70.),
            }
        }
    }
    assert_eq!(results.len(), 3);
}

#[test]
fn eidolon_two_adds_three_attack_multipliers_once_on_multistack_burn() {
    let mut b = build(1218);
    b.eidolons = 2;
    let mut s = scene(b, 1);
    s.waves[0][0].stats.speed = 90.;
    let r = play(&s, &[(0, Skill, Some(UnitId(1)))]);
    assert_eq!(layers(&r, UnitId(1)), 3);
    s.max_actions = 2;
    s.max_av = 140.;
    let tick = play(&s, &[(0, Skill, Some(UnitId(1)))]);
    close(
        state(&r, UnitId(1)).hp - state(&tick, UnitId(1)).hp,
        10. * 4.8 * 1.4 * 1.25,
    );
}
#[test]
fn capped_roast_triggers_war_extra_damage_and_still_ticks_naturally() {
    for stars in 1..=3 {
        let mut b = build(121802);
        b.initial_energy = Some(0.);
        b.stars = stars;
        let mut s = scene(b, 1);
        s.waves[0][0].stats.speed = 40.;
        let steps = [
            (0, Skill, Some(UnitId(1))),
            (0, Skill, Some(UnitId(1))),
            (0, Ultimate, None),
        ];
        s.max_actions = 3;
        let r = play(&s, &steps);
        assert_eq!(layers(&r, UnitId(1)), 5);
        s.max_actions = 4;
        s.max_av = 260.;
        let tick = play(&s, &steps);
        let (strength, ratio, amp) =
            [(3., 3.6, 0.56), (4.8, 4.5, 0.70), (6.6, 6.48, 0.84)][stars as usize - 1];
        close(
            state(&r, UnitId(1)).hp - state(&tick, UnitId(1)).hp,
            2. * 10. * strength * ratio * (1. + amp),
        );
    }
}

#[test]
fn revival_does_not_reopen_the_old_zone() {
    let mut b = build(1218);
    b.initial_energy = Some(100.);
    let mut s = scene(b, 1);
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(2000., Target::AllEnemies)])];
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, None)]);
    let j = state(&r, JIAOQIU);
    assert!(j.alive);
    assert_eq!(j.revivals_left, 0);
    assert!(!j.modifiers.iter().any(|m| m.id == "jiaoqiu/zone"));
    close(j.dynamic_values[&"jiaoqiu/zone_uses".into()], 0.);
    assert!(!state(&r, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id == "jiaoqiu/zone_enemy"));
}
#[test]
fn unselectable_enemy_receives_aura_but_not_ultimate_damage() {
    let mut b = build(1218);
    b.initial_energy = Some(100.);
    let mut s = scene(b, 2);
    let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(2).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![hide],
    });
    let r = play(&s, &[(0, Ultimate, None)]);
    close(state(&r, UnitId(2)).hp, 100000.);
    assert!(state(&r, UnitId(2))
        .modifiers
        .iter()
        .any(|m| m.id == "jiaoqiu/zone_enemy"));
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Basic, Some(UnitId(1))),
            (0, Basic, Some(UnitId(1))),
            (0, Basic, Some(UnitId(1))),
        ],
    );
    assert!(!state(&r, UnitId(2))
        .modifiers
        .iter()
        .any(|m| m.id == "jiaoqiu/zone_enemy"));
}

#[test]
fn technique_leaves_toughness_intact_before_a_basic_attack() {
    use battle_core::elements::Element;
    let mut b = build(1218);
    b.technique = true;
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    let mut s = scene(b, 2);
    for u in &mut s.waves[0] {
        u.stats.toughness_broken = false;
        s.mechanics.toughness.insert(u.id, 100.);
        s.mechanics.max_toughness.insert(u.id, 100.);
        s.mechanics
            .natural_weaknesses
            .insert(u.id, vec![Element::Fire]);
    }
    let r = play(&s, &[(0, Basic, Some(UnitId(1)))]);
    close(state(&r, UnitId(1)).toughness, 90.);
    close(state(&r, UnitId(2)).toughness, 100.);
    assert!(super::enemy_loss(&r, 1) > 0.);
    close(state(&r, JIAOQIU).energy, 20.);
}

#[test]
fn successive_blast_centers_preserve_the_source_and_equalize_only_on_ultimate() {
    for id in [1218, 121802] {
        let mut b = build(id);
        b.initial_energy = Some(if id == 1218 { 40. } else { 0. });
        let mut s = scene(b, 5);
        s.max_av = 400.;
        let steps = [
            (0, Skill, Some(UnitId(2))),
            (0, Skill, Some(UnitId(4))),
            (0, Ultimate, None),
        ];
        s.max_actions = 2;
        let r = play(&s, &steps[..2]);
        let foes = [UnitId(1), UnitId(2), UnitId(3), UnitId(4), UnitId(5)];
        assert_eq!(foes.map(|f| layers(&r, f)), [1, 2, 2, 2, 1]);
        s.max_actions = 3;
        let r = play(&s, &steps);
        for f in foes {
            assert_eq!(layers(&r, f), 3);
            assert!(state(&r, f)
                .modifiers
                .iter()
                .filter(|m| m.id == "jiaoqiu/ashen_roast")
                .all(|m| m.source == EventId::Unit(JIAOQIU)));
        }
    }
}
