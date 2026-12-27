use super::{enemy_loss, next_decision, observed, play_steps, quantum_scene};
use crate::{common::*, support::feixiao::*};
#[cfg(feature = "diagnostics")]
use battle_core::engine::BattleSession;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::Ultimate;
use BattleRow::{Back, Front};

const S2: u32 = 122002;
const MERIT: &str = "feixiao/merit";
#[test]
fn auto_normal_and_combo_use_different_health_curves() {
    for id in [BASE, S2] {
        let make = |start| {
            let mut s = raw(Front, 2);
            s.ally_skill_points.initial = 1;
            s.waves[0][0].initial_hp *= 0.15;
            s.waves[0][1].initial_hp *= 0.7;
            install(s, build(id, start), 0)
        };
        let mut s = make(0.);
        assert_eq!(s.mechanics.ultimate_priority[&FEIXIAO], 50);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 0);
        assert!(state(&r, FIRST_ENEMY).hp < 15000.);
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 2);
        let r = simulate(&make(6.), 42).unwrap();
        assert!(70000. - state(&r, SECOND_ENEMY).hp > 15000. - state(&r, FIRST_ENEMY).hp);
    }
}
#[test]
fn attack_groups_and_enemy_count_do_not_multiply_flying_aureus() {
    for (row, points) in [(Front, 0.5), (Back, 1.)] {
        let mut s = raw(row, 3);
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![action(
            "double",
            vec![
                damage(1., Target::AllEnemies),
                Effect::AttackFinish,
                damage(2., Target::AllEnemies),
                Effect::AttackFinish,
            ],
        )];
        let s = install(s, build(S2, 0.), 0);
        for key in ["feixiao/remaining", "feixiao/ultimate_stacks"] {
            assert!(!s
                .mechanics
                .dynamic_values
                .get(&FEIXIAO)
                .is_some_and(|values| values.contains_key(&key.into())));
        }
        let r = simulate(&s, 42).unwrap();
        close(charge(&r), points);
    }
}

#[test]
fn inactive_back_row_neither_acts_nor_collects_merit() {
    let s = quantum_scene(
        vec![(unit(FEIXIAO, 100.), Back), (unit(UnitId(1), 120.), Front)],
        1,
    );
    let s = install(s, build(S2, 0.), 30);
    assert!(!s.is_participant(0));
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, FEIXIAO)
        .dynamic_values
        .contains_key(&MERIT.into()));
}

#[test]
fn wave_opening_tiers_survive_slot_swaps() {
    use battle_core::elements::Element;
    for reverse in [false, true] {
        let (jingliu, feixiao) = if reverse {
            (UnitId(1), UnitId(0))
        } else {
            (UnitId(0), UnitId(1))
        };
        let mut party = vec![(unit(jingliu, 100.), Front), (unit(feixiao, 100.), Front)];
        if reverse {
            party.reverse();
        }
        let mut s = quantum_scene(party, 2);
        s.mechanics.currency_wars.clear();
        super::add_elements(&mut s, &[Element::Wind, Element::Ice]);
        let second = s.waves[0].pop().unwrap();
        s.waves.push(vec![second]);
        s.waves[0][0].initial_hp = 5.;
        s.max_av = 1.;
        let builds = [(jingliu, 1212), (feixiao, 1220)].map(|(owner, id)| {
            let mut b = CharacterBuild::new(owner, id);
            b.technique = true;
            b
        });
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        // 每次秘技攻击开始时用一点能量记录冻结已生效。首波被直接击杀。
        s.mechanics.triggers.push(Trigger::new(
            jingliu,
            BattleEvent::AttackStart,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: "jingliu.frozen".into(),
                    target: Target::AllEnemies,
                },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, jingliu).energy, 17.);
    }
}

#[test]
fn catalog_026_to_031_openings_and_inserts_survive_reversed_registration() {
    use battle_core::elements::Element;
    const RAPPA: UnitId = UnitId(0);
    const YAO_GUANG: UnitId = UnitId(1);
    const SILVER_WOLF: UnitId = UnitId(2);
    const LUOCHA: UnitId = UnitId(3);
    const JIAOQIU: UnitId = UnitId(4);
    const FEI: UnitId = UnitId(5);
    for wars in [false, true] {
        let support = if wars { Back } else { Front };
        let roles = [
            (RAPPA, 1317, support),
            (YAO_GUANG, 1502, support),
            (SILVER_WOLF, 1506, Front),
            (LUOCHA, 1203, support),
            (JIAOQIU, 1218, Front),
            (FEI, 1220, Front),
        ];
        let mut s = quantum_scene(
            roles
                .iter()
                .map(|&(id, _, row)| (unit(id, 100.), row))
                .collect(),
            2,
        );
        if !wars {
            s.mechanics.currency_wars.clear();
        }
        super::add_elements(
            &mut s,
            &[
                Element::Wind,
                Element::Fire,
                Element::Imaginary,
                Element::Physical,
                Element::Thunder,
                Element::Ice,
            ],
        );
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e8;
            foe.initial_hp = 1e8;
            s.mechanics
                .natural_weaknesses
                .insert(foe.id, vec![Element::Imaginary, Element::Wind]);
        }
        s.max_actions = 24;
        s.ally_skill_points.initial = 3;
        let mut party = roles.map(|(id, n, _)| {
            let mut b = CharacterBuild::new(id, if wars { n * 100 + 2 } else { n });
            b.technique = !wars;
            b.traces.b1 = true;
            b
        });
        let mut reversed = s.clone();
        s.install_lineup(&party, super::elation_team(100.)).unwrap();
        party.reverse();
        reversed
            .install_lineup(&party, super::elation_team(100.))
            .unwrap();
        let m = &s.mechanics;
        let opening = |owner: UnitId, at| {
            assert!(
                m.priority_triggers.get(&at).is_some_and(|ts| ts
                    .iter()
                    .any(|t| t.event == BattleEvent::BattleStart && t.owner == owner.into())),
                "{owner} at {at}"
            )
        };
        for id in [RAPPA, LUOCHA, JIAOQIU, FEI] {
            opening(id, -80);
        }
        opening(YAO_GUANG, -55);
        opening(SILVER_WOLF, -93);
        if wars {
            opening(SILVER_WOLF, -80);
            opening(LUOCHA, -55);
            assert_eq!(
                m.insert_abilities[&LUOCHA]["luocha.open_field"].priority,
                InsertAbilityPriority::BuffSelf
            );
        } else {
            for id in [JIAOQIU, FEI] {
                opening(id, -60);
            }
            opening(SILVER_WOLF, -55);
            assert_eq!(
                m.insert_abilities[&SILVER_WOLF]["silver_wolf_999/technique"].priority,
                InsertAbilityPriority::Attack
            );
        }
        for (owner, key) in [
            (SILVER_WOLF, "silver_wolf_999/box"),
            (FEI, "feixiao/follow_up"),
        ] {
            assert_eq!(
                m.insert_abilities[&owner][key].priority,
                InsertAbilityPriority::Attack
            );
        }
        assert_eq!(
            m.insert_abilities[&LUOCHA]["luocha.emergency"].priority,
            InsertAbilityPriority::HealAlly
        );
        for seed in [1, 42, 123] {
            let a = simulate(&s, seed).unwrap();
            let b = simulate(&reversed, seed).unwrap();
            assert_eq!(a.actions, 24);
            assert_eq!(
                format!("{a:?}"),
                format!("{b:?}"),
                "wars={wars} seed={seed}"
            );
        }
    }
}

#[test]
fn mixed_automatic_battles_replay_in_either_build_order() {
    for stars in 1..=3 {
        for rank in 0..=6 {
            let mut s = quantum_scene(
                vec![
                    (unit(UnitId(0), 104.), Front),
                    (unit(UnitId(1), 98.), Front),
                    (unit(UnitId(2), 94.), Back),
                ],
                3,
            );
            s.max_actions = 26;
            let mut party = [
                CharacterBuild::new(UnitId(0), S2),
                CharacterBuild::new(UnitId(1), 100502),
                CharacterBuild::new(UnitId(2), 120302),
            ];
            party[0].stars = stars;
            party[0].eidolons = rank;
            let mut other = s.clone();
            s.install_lineup(&party, TeamBuild::default()).unwrap();
            party.reverse();
            other.install_lineup(&party, TeamBuild::default()).unwrap();
            for seed in [1, 42] {
                let a = simulate(&s, seed).unwrap();
                let b = simulate(&other, seed).unwrap();
                assert!(state(&a, UnitId(0)).dynamic_values[&MERIT.into()] >= 1.);
                close(a.elapsed_av, b.elapsed_av);
                assert_eq!(a.ally_skill_points, b.ally_skill_points);
                for id in [
                    UnitId(0),
                    UnitId(1),
                    UnitId(2),
                    UnitId(3),
                    UnitId(4),
                    UnitId(5),
                ] {
                    close(state(&a, id).hp, state(&b, id).hp);
                    assert_eq!(state(&a, id).dynamic_values, state(&b, id).dynamic_values);
                }
            }
        }
    }
}

#[test]
fn merit_thresholds_change_only_the_next_ultimate() {
    for (merit, count, all) in [
        (0, 6, false),
        (19, 6, false),
        (20, 9, false),
        (59, 9, false),
        (60, 9, true),
        (119, 9, true),
        (120, 15, true),
    ] {
        let s = install(raw(Front, 3), build(S2, 6.), merit);
        let r = combo(&s, launch(&s), count, true);
        close(
            state(&r, FEIXIAO).dynamic_values[&MERIT.into()],
            f64::from(merit + 1),
        );
        close(charge(&r), 0.);
        assert!(enemy_loss(&r, 1) > 0.);
        assert_eq!(enemy_loss(&r, 2) > 0., all);
    }
}

#[test]
fn consecutive_ultimates_read_updated_merit_in_the_same_battle() {
    use battle_core::decision::DecisionPoint::{Insert, SegmentTarget};
    for (merit, first, second) in [(19, 6, 9), (59, 9, 9), (119, 9, 15), (121, 15, 15)] {
        let mut s = install(raw(Front, 3), build(S2, 12.), merit);
        s.max_actions = 2;
        let mut session = launch(&s);
        let mut first_loss = 0.;
        for (cast, segments) in [first, second].into_iter().enumerate() {
            if cast == 1 {
                let d = next_decision(&mut session);
                assert_eq!(d.point, Insert);
                close(
                    observed(&d, FEIXIAO).dynamic_values[&MERIT.into()],
                    f64::from(merit + 1),
                );
                first_loss = s.waves[0][0].stats.max_hp - observed(&d, FIRST_ENEMY).hp;
                let op = d
                    .legal
                    .into_iter()
                    .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
                    .unwrap();
                session.submit_targeted(d.id, op, FIRST_ENEMY).unwrap();
            }
            for i in 1..=segments {
                let d = next_decision(&mut session);
                assert_eq!(d.point, SegmentTarget);
                assert_eq!(d.observation.segment_index, Some(i));
                session.submit(d.id, Some(d.legal[0].clone())).unwrap();
            }
        }
        let r = play_steps(&s, session, &[]);
        close(charge(&r), 0.);
        close(
            state(&r, FEIXIAO).dynamic_values[&MERIT.into()],
            f64::from(merit + 2),
        );
        if merit == 59 {
            assert!(enemy_loss(&r, 2) > 0.);
        }
        if merit == 121 {
            assert!(enemy_loss(&r, 0) > first_loss * 2.);
        }
    }
}

#[test]
fn star_gifts_select_segments_without_becoming_permanent_merit() {
    for (stars, initial, segments) in [(1, 19, 6), (2, 9, 6), (2, 10, 9), (3, 0, 9), (3, 90, 15)] {
        let mut b = build(S2, 6.);
        b.stars = stars;
        let s = install(raw(Front, 3), b, initial);
        let r = combo(&s, launch(&s), segments, true);
        close(
            state(&r, FEIXIAO).dynamic_values[&MERIT.into()],
            f64::from(initial + 1),
        );
    }
}

#[test]
fn every_two_merits_above_general_increase_damage_once() {
    let cast = |merit| {
        let s = install(raw(Front, 3), build(S2, 6.), merit);
        combo(&s, launch(&s), 15, true)
    };
    let cap = cast(120);
    let odd = cast(121);
    let even = cast(122);
    for i in 0..3 {
        close(enemy_loss(&cap, i), enemy_loss(&odd, i));
        close(
            enemy_loss(&even, i) - enemy_loss(&cap, i),
            10. * 1.5 * 1.25 * 0.02 * 16.,
        );
    }
    close(enemy_loss(&cap, 0), 10. * 1.5 * 1.25 * (0.9 * 15. + 1.6));
    close(enemy_loss(&cap, 1), 10. * 1.5 * 1.25 * 0.6 * 16.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn restored_combo_locks_a_nonfirst_target_and_excludes_it_from_secondary_damage() {
    let s = install(raw(Front, 3), build(S2, 6.), 60);
    let s: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next_decision(&mut session);
    let op = d
        .legal
        .into_iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap();
    session.submit_targeted(d.id, op, SECOND_ENEMY).unwrap();
    let r = combo(&s, session, 9, true);
    let base = 10. * 1.5 * 1.25;
    close(enemy_loss(&r, 1), base * (9. * 0.9 + 1.6));
    for i in [0, 2] {
        close(enemy_loss(&r, i), base * 10. * 0.6);
    }
}

#[test]
fn allied_namesakes_never_spend_feixiaos_combo_or_award_merit() {
    for name in ["other", "feixiao/ultimate", "feixiao/skill"] {
        let mut s = raw(Front, 1);
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![action(name, vec![damage(1., Target::AllEnemies)])];
        s.max_actions = 1;
        let r = simulate(&install(s, build(S2, 0.), 19), 42).unwrap();
        let actor = state(&r, FEIXIAO);
        close(actor.dynamic_values[&MERIT.into()], 19.);
        close(charge(&r), 0.5);
        assert!(!actor.modifiers.iter().any(|m| m.id == "feixiao/attack"));
    }
}
