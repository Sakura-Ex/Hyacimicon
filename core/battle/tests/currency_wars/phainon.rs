//! 白厄与卡厄斯兰那。攻击力10，关闭暴击和幸运一击，使用前后台实际位置。
use crate::common::*;
use battle_core::{
    content::*,
    decision::DecisionPoint,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

const PHAINON: UnitId = UnitId(0);
const OTHER: UnitId = UnitId(1);
/// 双人对单敌场景中，卡厄斯兰那排在敌人之后。
const KHASLANA: UnitId = UnitId(3);

fn build(id: u32) -> CharacterBuild {
    super::build_at(PHAINON, id, None)
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    raw_party(row, n, false)
}
fn raw_party(row: BattleRow, n: usize, full: bool) -> Scenario {
    let mut party = vec![
        (unit(PHAINON, 100.), row),
        (unit(OTHER, 1.), BattleRow::Front),
    ];
    if full {
        party.extend([
            (unit(UnitId(2), 200.), BattleRow::Front),
            (unit(UnitId(3), 200.), BattleRow::Front),
        ]);
    }
    let mut s = super::quantum_scene(party, n);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line { row, slot: 0 },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
    ];
    s.ally_skill_points.initial = 3;
    s.mechanics.base_speed = s.allies.iter().map(|u| (u.id, u.stats.speed)).collect();
    if full {
        s.mechanics
            .ally_positions
            .extend((2..4).map(|slot| BattlePosition::Line {
                row: BattleRow::Front,
                slot,
            }));
    }
    for panel in &mut s.mechanics.currency_wars {
        panel.lucky_hit_damage = 0.;
    }
    for foe in &mut s.waves[0] {
        foe.stats.max_hp = 1e6;
        foe.initial_hp = 1e6;
        s.mechanics
            .natural_weaknesses
            .insert(foe.id, vec![Element::Physical]);
    }
    s
}
fn base(b: CharacterBuild, n: usize) -> Scenario {
    let mut s = raw(BattleRow::Front, n);
    s.mechanics.currency_wars.clear();
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn back(stars: u8, rank: u8, n: usize) -> Scenario {
    let mut s = raw(BattleRow::Back, n);
    let mut b = super::definition(build(140802), &s.allies[0]);
    b.light_cone = Some(LightConeBuild {
        id: LightConeId::THUS_BURNS_THE_DAWN,
        superimposition: 5,
    });
    b.character.stars = stars;
    b.character.eidolons = rank;
    s.install_units_with_fixed_allies(&[(0, b)], TeamBuild::default(), super::panel_cones())
        .unwrap();
    s
}
fn loss(r: &BattleResult, i: usize) -> f64 {
    1e6 - state(r, UnitId(2 + i)).hp
}
fn manual(s: &Scenario, kind: ActionKind, target: UnitId) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    let mut used = false;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert {
            session.submit(id, None).unwrap();
        } else {
            let op = d
                .legal
                .iter()
                .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == kind)
                .unwrap()
                .clone();
            assert!(!used);
            used = true;
            session.submit_targeted(id, op, target).unwrap();
        }
    }
    assert!(used);
    session.into_result().unwrap()
}
#[test]
fn auto_reserves_for_allies_and_uses_distinct_form_targets() {
    let mut s = base(build(1408), 3);
    assert_eq!(s.mechanics.ultimate_priority[&PHAINON], 80);
    let entity = s.mechanics.transformations[&PHAINON].entity_id;
    assert_eq!(
        s.mechanics.break_blast_targets[&entity]["phainon.enhanced_basic"].weights,
        [10, 10, 30]
    );
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 1), 30.);
    s.mechanics
        .auto_profiles
        .entry(UnitId(1))
        .or_default()
        .tags
        .insert(AutoTag::AdvancedReserve);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 4);
    close(loss(&r, 0), 10.);
}

#[test]
fn ordinary_actions_target_correctly_and_only_skill_grants_two_coreflames() {
    let s = base(build(1408), 5);
    let basic = manual(&s, ActionKind::Basic, UnitId(4));
    let skill = manual(&s, ActionKind::Skill, UnitId(4));
    for i in 0..5 {
        close(loss(&basic, i), if i == 2 { 10. } else { 0. });
        close(loss(&skill, i), [0., 12., 30., 12., 0.][i]);
    }
    assert_eq!(state(&basic, PHAINON).ultimate_resource, Some(0.));
    assert_eq!(state(&skill, PHAINON).ultimate_resource, Some(2.));
    assert_eq!(basic.ally_skill_points, 4);
    assert_eq!(skill.ally_skill_points, 2);
}
#[test]
fn backline_is_automatic_and_all_four_stars_are_registered() {
    let forms: Vec<_> = character_forms(1408).map(|r| r.id).collect();
    assert!(forms.contains(&1408) && forms.contains(&140802));
    for (stars, power) in [(1, 200.), (2, 320.), (3, 2000.), (4, 10000.)] {
        let s = back(stars, 0, 1);
        assert!(s.mechanics.automatic_allies.contains(&PHAINON));
        close(s.mechanics.currency_wars[0].back.base, power);
        let r = simulate(&s, 42).unwrap();
        assert!(loss(&r, 0) > 0.);
        assert_eq!(r.ally_skill_points, 3);
    }
}
#[test]
fn fourth_star_is_not_a_global_relaxation() {
    for (id, stars) in [(1408, 4), (121402, 4), (140802, 5)] {
        let mut b = build(id);
        b.stars = stars;
        let mut s = raw(BattleRow::Front, 1);
        assert!(s
            .install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .is_err());
        assert_eq!(s.allies.len(), 2);
        assert_eq!(s.allies[0].actions[0].id, "wait");
    }
}
#[test]
fn backline_sixteen_bounces_and_one_shared_finisher_at_all_stars() {
    for stars in 1..=4 {
        let outcome = |n| {
            let mut s = back(stars, 0, n);
            // 排除幸运一击随机性，比较总段数和单敌、三敌的总伤害。
            s.mechanics.triggers.push(Trigger {
                owner: OTHER.into(),
                event: BattleEvent::Hit,
                subject: Some(PHAINON.into()),
                action: None,
                uses: 0,
                expires_on: None,
                duration: 0,
                effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            });
            let r = simulate(&s, 42).unwrap();
            close(state(&r, OTHER).energy, 16. + n as f64);
            (0..n).map(|i| loss(&r, i)).sum::<f64>()
        };
        let single = outcome(1);
        let triple = outcome(3);
        assert!(
            (single - triple).abs() < 1e-5,
            "{stars}: {single} vs {triple}"
        );
    }
}

#[test]
fn price_star_and_chrysos_table_is_not_linear() {
    for (id, expected) in [
        (140202, [8, 26, 3355, 6330]),
        (100502, [6, 20, 1000, 5000]),
        (100402, [2, 6, 14, 36]),
    ] {
        for (i, value) in expected.into_iter().enumerate() {
            assert_eq!(phainon_flame_value(id, i as u8 + 1), Some(value));
        }
    }
    for (id, stars) in [(140802, 0), (140802, 5), (151112, 4), (0, 1)] {
        assert_eq!(phainon_flame_value(id, stars), None);
    }
}
fn transformed(actions: u32) -> Scenario {
    transformed_party(actions, false)
}
fn transformed_party(actions: u32, full: bool) -> Scenario {
    let mut s = raw_party(BattleRow::Front, 1, full);
    s.mechanics.currency_wars.clear();
    s.install_lineup_with_fixed_allies(&[build(1408)], TeamBuild::default())
        .unwrap();
    s.mechanics.resources.get_mut(&PHAINON).unwrap().initial = 15.;
    s.max_actions = actions;
    s.max_av = 2000.;
    s
}
#[test]
fn eight_turns_spend_scourge_keep_overflow_and_restore_party() {
    let r = simulate(&transformed(2), 42).unwrap();
    assert_eq!(state(&r, PHAINON).ultimate_resource, Some(3.));
    close(
        state(&r, KHASLANA).dynamic_values[&"phainon.scourge".into()],
        0.,
    );
    close(
        state(&r, KHASLANA).dynamic_values[&"phainon.remaining".into()],
        7.,
    );
    close(state(&r, OTHER).hp, 1000.);
    let r = simulate(&transformed(9), 42).unwrap();
    assert_eq!(r.actions, 9);
    assert!(state(&r, OTHER).alive);
    assert!(!state(&r, PHAINON)
        .modifiers
        .iter()
        .any(|m| m.id == "phainon.form"));
    close(
        state(&r, KHASLANA).dynamic_values[&"phainon.remaining".into()],
        0.,
    );
    assert_eq!(r.ally_skill_points, 3);
}
#[test]
fn lethal_hit_exits_early_and_restores_allies_without_borrowing_a_revive() {
    let mut s = transformed(4);
    let f = &mut s.waves[0][0];
    f.stats.speed = 80.;
    f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    let p = state(&r, PHAINON);
    assert!(p.alive && state(&r, OTHER).alive);
    assert!(state(&r, KHASLANA).dynamic_values[&"phainon.remaining".into()] > 0.);
    assert!(!p.modifiers.iter().any(|m| m.id == "phainon.form"));
    close(state(&r, OTHER).hp, 1000.);
}
#[test]
fn technique_and_e6_do_not_turn_scourge_into_coreflame() {
    let mut b = build(1408);
    b.technique = true;
    b.eidolons = 6;
    let r = simulate(&base(b, 2), 42).unwrap();
    close(state(&r, OTHER).energy, 25.);
    close(
        state(&r, PHAINON).dynamic_values[&"phainon.scourge".into()],
        2.,
    );
    assert_eq!(state(&r, PHAINON).ultimate_resource, Some(6.));
    assert_eq!(r.ally_skill_points, 4);
    close(loss(&r, 1), 20.);
}
fn thief(flame: u32) -> TeamBuild {
    TeamBuild {
        trait_status: vec![LineupTrait {
            id: Some(300202),
            members: 1,
            active_threshold: 1,
        }],
        phainon_flame: flame,
        ..Default::default()
    }
}
#[test]
fn thief_lowers_weighted_victory_threshold_without_a_kill() {
    for (rank, cap) in [(0, 18), (2, 28)] {
        for short in [0, 1] {
            let mut s = raw(BattleRow::Back, 2);
            let mut b = build(140802);
            b.eidolons = rank;
            s.install_lineup_with_fixed_allies(&[b], thief(10)).unwrap();
            s.max_actions = 35;
            s.max_av = 2000.;
            s.waves[0][0].initial_hp = 1.;
            s.mechanics.challenge_weights =
                [(UnitId(2), 100 - cap - short), (UnitId(3), cap + short)].into();
            let r = simulate(&s, 42).unwrap();
            assert_eq!(
                r.termination == Termination::ChallengeProgressReached,
                short == 0
            );
            assert!(state(&r, UnitId(3)).alive);
            close(
                state(&r, PHAINON).dynamic_values[&"fire_thief.stolen".into()],
                f64::from(cap),
            );
        }
    }
}
#[test]
fn front_phainon_keeps_allies_regardless_of_the_back_owners_index() {
    use BattleRow::{Back, Front};
    for reverse in [false, true] {
        let (back, front) = if reverse {
            (UnitId(1), UnitId(0))
        } else {
            (UnitId(0), UnitId(1))
        };
        let fox = UnitId(2);
        let mut roles = [
            (back, 140802, Back, 0),
            (front, 140802, Front, 0),
            (fox, 122002, Front, 1),
        ];
        if reverse {
            roles.swap(0, 1);
        }
        let mut s = scenario(
            roles.map(|(id, ..)| unit(id, 100.)).into(),
            vec![vec![unit(UnitId(3), 1.)]],
        );
        s.max_actions = 1;
        s.mechanics.ally_positions = roles
            .map(|(_, _, row, slot)| BattlePosition::Line { row, slot })
            .into();
        let lineup = roles.map(|(owner, role, ..)| CharacterBuild::new(owner, role));
        // 运营禁止相同角色重复上阵。手写场景也要保证盗火行者只有一个挑战进度来源。
        let error = super::rejected_install(&mut s, |s| s.install_lineup(&lineup, thief(0)));
        assert!(error.contains("conflicting challenge reduction"), "{error}");
        s.install_lineup(&lineup, TeamBuild::default()).unwrap();
        assert_eq!(s.allies.len(), 3);
        assert_eq!(s.allies[2].id, fox);
        assert_eq!(
            s.unit_definition(back.index()).unwrap().character.id,
            140802
        );
        assert_eq!(
            s.unit_definition(front.index()).unwrap().character.id,
            140802
        );
        assert!(s.mechanics.transformations.contains_key(&front));
        assert!(!s.mechanics.transformations.contains_key(&back));
        simulate(&s, 42).unwrap();
    }
}

#[test]
fn a_back_owner_cannot_hide_two_front_phainon_owners() {
    use BattleRow::{Back, Front};
    let mut s = super::quantum_scene(
        vec![
            (unit(UnitId(0), 100.), Back),
            (unit(UnitId(1), 100.), Front),
            (unit(UnitId(2), 100.), Front),
        ],
        1,
    );
    let lineup = [UnitId(0), UnitId(1), UnitId(2)].map(|owner| CharacterBuild::new(owner, 140802));
    let error =
        super::rejected_install(&mut s, |s| s.install_lineup(&lineup, TeamBuild::default()));
    assert_eq!(error, "multiple front Phainon owners");
}

#[test]
fn temporary_flame_preserves_front_ally_actions_and_only_counts_front_stars() {
    use BattleRow::{Back, Front};
    for (row, bonus) in [(Front, 8.), (Back, 0.)] {
        let mut s = raw(Front, 1);
        s.mechanics.ally_positions[1] = BattlePosition::Line { row, slot: 1 };
        s.allies[1].stats.speed = 300.;
        let mut healer = super::build_at(OTHER, 110502, Some(0.));
        healer.stars = 2;
        let positions = s.mechanics.ally_positions.clone();
        s.install_lineup(&[healer, build(140802)], thief(10))
            .unwrap();
        assert_eq!(s.mechanics.ally_positions, positions);
        close(
            s.mechanics.currency_wars[0].damage_bonus,
            0.02 * (10. + bonus),
        );
        if row == Front {
            s.max_actions = 1;
            let enemy = s.waves[0][0].id;
            let r = super::play(&s, &[(1, ActionKind::Basic, Some(enemy))]);
            close(state(&r, OTHER).energy, 20.);
            assert!(state(&r, enemy).hp < 1e6);
            assert!(!state(&r, PHAINON).absent && !state(&r, OTHER).absent);
        }
    }
}

#[test]
fn temporary_flame_adds_to_permanent_and_preserves_the_ally_and_sprite() {
    let mut s = raw(BattleRow::Front, 1);
    s.install_lineup(
        &[CharacterBuild::new(OTHER, 140202), build(140802)],
        thief(10),
    )
    .unwrap();
    assert_eq!(s.allies.len(), 2);
    assert_eq!(s.mechanics.memosprites[0].owner, OTHER);
    close(s.mechanics.currency_wars[0].damage_bonus, 0.36);
    close(s.mechanics.traditional_summons[0].speed, 236.);
    assert!(simulate(&s, 42).is_ok());
}
#[test]
fn back_haste_fills_missing_ally_speed_and_respects_explicit_bases() {
    let mut s = raw(BattleRow::Back, 1);
    s.mechanics.base_speed.remove(&OTHER);
    s.mechanics.base_speed.insert(PHAINON, 80.);
    let mut b = build(140802);
    b.eidolons = 1;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, PHAINON).speed, (100. + 80. * 0.05) * 2.4);
    close(state(&r, OTHER).speed, 1.05);
}

#[test]
fn back_e6_true_damage_tracks_highest_max_hp_even_when_injured() {
    let run = |rank| {
        let mut s = back(1, rank, 2);
        s.waves[0][1].stats.max_hp = 2e6;
        s.waves[0][1].initial_hp = 500000.;
        simulate(&s, 42).unwrap()
    };
    let before = run(5);
    let after = run(6);
    close(loss(&after, 0), loss(&before, 0));
    let damage = loss(&before, 0) + 500000. - state(&before, UnitId(3)).hp;
    close(
        state(&before, UnitId(3)).hp - state(&after, UnitId(3)).hp,
        damage * 0.36,
    );
}
#[test]
fn second_five_register_opening_and_attacks_on_the_executing_unit() {
    use BattleRow::{Back, Front};
    const CLARA: UnitId = UnitId(0);
    const MOON: UnitId = UnitId(1);
    const XUEYI: UnitId = UnitId(2);
    const OWNER: UnitId = UnitId(3);
    const TERRA: UnitId = UnitId(4);
    let ids = [(CLARA, 1107), (MOON, 1213), (XUEYI, 1214), (OWNER, 1408)];
    for wars in [false, true] {
        let mut rows: Vec<_> = ids.iter().map(|&(id, _)| (unit(id, 100.), Front)).collect();
        if wars {
            rows[0].1 = Back;
            rows[3].1 = Back;
            rows.push((unit(TERRA, 100.), Back));
        }
        let mut s = super::quantum_scene(rows, 2);
        for foe in &s.waves[0] {
            s.mechanics.natural_weaknesses.insert(
                foe.id,
                vec![Element::Physical, Element::Quantum, Element::Imaginary],
            );
        }
        let mut builds = ids
            .map(|(id, n)| {
                let mut b = CharacterBuild::new(id, if wars { n * 100 + 2 } else { n });
                b.technique = !wars;
                b.traces.b1 = true;
                b.ex_rank = id == MOON;
                b
            })
            .to_vec();
        let mut team = TeamBuild::default();
        if wars {
            let mut terra = CharacterBuild::new(TERRA, 141402);
            terra.eidolons = 5;
            builds.push(terra);
            builds.reverse();
            team.imbibitor_lunae = vec![ImbibitorLunaePath::Counter];
        } else {
            s.mechanics.currency_wars.clear();
        }
        s.install_lineup(&builds, team).unwrap();
        let m = &s.mechanics;
        let opening = |id: UnitId, at| {
            assert!(
                m.priority_triggers.get(&at).is_some_and(|ts| ts
                    .iter()
                    .any(|t| t.owner == EventId::Unit(id) && t.event == BattleEvent::BattleStart)),
                "{id} at {at}"
            )
        };
        let attack = |id: UnitId, key: &str| {
            assert_eq!(
                m.insert_abilities[&id][key].priority,
                InsertAbilityPriority::Attack
            )
        };
        for (id, _) in ids {
            opening(id, -80);
        }
        attack(CLARA, "clara.enhanced");
        attack(MOON, "imbibitor_lunae.ex_rank");
        attack(XUEYI, "xueyi.follow_up");
        if wars {
            opening(TERRA, -80);
            attack(MOON, "imbibitor_lunae.counter");
        } else {
            opening(MOON, -60);
            opening(XUEYI, -60);
            attack(CLARA, "clara.counter");
            attack(m.transformations[&OWNER].entity_id, "phainon.counter");
        }
        simulate(&s, 42).unwrap();
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn first_ten_mixed_rosters_replay_with_reversed_registration() {
    use BattleRow::{Back, Front};
    for guest in [(UnitId(1), 140202, Front), (UnitId(1), 100502, Front)] {
        let make = |reverse| {
            let roles = [
                (UnitId(0), 151112, Front),
                guest,
                (UnitId(2), 121302, Front),
                (UnitId(3), 121402, Front),
                (UnitId(4), 131402, Back),
                (UnitId(5), 150402, Back),
                (UnitId(6), 110702, Back),
                (UnitId(7), 141402, Back),
                (UnitId(8), 140802, Back),
            ];
            let mut s = super::quantum_scene(
                roles
                    .iter()
                    .map(|&(id, _, row)| (unit(id, 100.), row))
                    .collect(),
                3,
            );
            s.max_actions = 45;
            s.ally_skill_points.initial = 3;
            s.mechanics.base_attack.insert(UnitId(4), 7.);
            for f in &mut s.waves[0] {
                f.stats.max_hp = 1e8;
                f.initial_hp = 1e8;
                f.stats.speed = 85.;
                f.actions = vec![action("hit", vec![damage(1., Target::AllEnemies); 2])];
                s.mechanics.natural_weaknesses.insert(
                    f.id,
                    vec![Element::Physical, Element::Quantum, Element::Imaginary],
                );
            }
            let mut builds = roles.map(|(id, role, _)| CharacterBuild::new(id, role));
            if reverse {
                builds.reverse();
            }
            let mut t = thief(5);
            t.moment = Some(AhaMoment {
                speed: 100.,
                base_damage: 100.,
                ..Default::default()
            });
            t.svarog.enhancements = vec![3001, 3005, 2006];
            t.twin_dragons = Some(TwinDragonsBuild {
                imbibitor: UnitId(2),
                companion: UnitId(7),
                level_base_attack: 100.,
            });
            t.imbibitor_lunae = vec![ImbibitorLunaePath::Combo];
            s.install_lineup(&builds, t).unwrap();
            s
        };
        let original = make(false);
        let reversed = make(true);
        if guest.1 == 140202 {
            // 后台白厄的五枚火种给全队增伤，衣匠也应获得同一份增幅。
            for scene in [&original, &reversed] {
                let sprite = scene
                    .mechanics
                    .memosprites
                    .iter()
                    .find(|m| m.owner == UnitId(1))
                    .unwrap();
                close(scene.mechanics.currency_wars[1].damage_bonus, 0.15);
                close(sprite.currency_wars.as_ref().unwrap().damage_bonus, 0.15);
            }
        }
        let restored: Scenario =
            serde_json::from_slice(&serde_json::to_vec(&reversed).unwrap()).unwrap();
        for seed in [1, 42, 123] {
            let r = simulate(&original, seed).unwrap();
            assert_eq!(r.actions, 45);
            let again = simulate(&restored, seed).unwrap();
            assert!(
                serde_json::to_value(&r).unwrap() == serde_json::to_value(&again).unwrap(),
                "{} seed {}",
                guest.1,
                seed
            );
        }
    }
}
#[test]
fn group_support_counts_once_and_energy_trace_is_separate() {
    for (target, trace, expected) in [
        (Target::AllAllies, true, 2.),
        (Target::AllAllies, false, 1.),
        (Target::SelfUnit, true, 0.),
    ] {
        let mut b = build(1408);
        b.traces.b2 = trace;
        let mut s = base(b, 1);
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![action(
            "support",
            vec![
                Effect::Energy {
                    target,
                    amount: 25.,
                },
                Effect::Advance {
                    target,
                    fraction: 0.1,
                },
            ],
        )];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, PHAINON).ultimate_resource, Some(expected));
        close(state(&r, PHAINON).energy, 0.);
    }
}
#[test]
fn multiple_hits_per_enemy_skill_give_one_flame_each_cast() {
    let mut s = base(build(1408), 1);
    s.max_actions = 2;
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 250.;
    enemy.actions = vec![action(
        "double",
        vec![
            damage(1., Target::AllEnemies),
            Effect::AttackFinish,
            damage(1., Target::AllEnemies),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, PHAINON).ultimate_resource, Some(2.));
}
#[test]
fn manual_transformation_filters_actions_and_guard_counters_after_enemy() {
    let s = transformed(5);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut turns = 0;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert && d.legal.is_empty() {
            session.submit(id, None).unwrap();
            continue;
        }
        if d.legal
            .first()
            .is_some_and(|op| d.observation.units[op.actor].id == UnitId(2))
        {
            assert_eq!(turns, 3);
            let enemy = d.legal[0].clone();
            session.submit(id, Some(enemy)).unwrap();
            continue;
        }
        let choices: Vec<_> = d
            .legal
            .iter()
            .map(|op| {
                let actor = &d.observation.units[op.actor];
                assert!(!actor.absent);
                assert_eq!(actor.id, if turns == 0 { PHAINON } else { KHASLANA });
                if turns > 0 {
                    return s.mechanics.transformations[&PHAINON].entity_actions[op.action]
                        .id
                        .as_str();
                }
                s.allies[0].actions[op.action].id.as_str()
            })
            .collect();
        let pick = if turns == 0 {
            "phainon.ultimate"
        } else {
            assert_eq!(d.point, DecisionPoint::ExtraTurn);
            assert!(
                choices.contains(&"phainon.enhanced_basic") && choices.contains(&"phainon.guard")
            );
            assert_eq!(choices.contains(&"phainon.rain"), turns == 1);
            assert!(!choices.contains(&"phainon.skill"));
            if turns == 1 {
                "phainon.rain"
            } else {
                "phainon.guard"
            }
        };
        let op = d.legal[choices.iter().position(|&v| v == pick).unwrap()].clone();
        session.submit(id, Some(op)).unwrap();
        turns += 1;
    }
    assert_eq!(turns, 3);
    let r = session.into_result().unwrap();
    close(
        state(&r, KHASLANA).dynamic_values[&"phainon.fury".into()],
        0.,
    );
    close(
        state(&r, KHASLANA).dynamic_values[&"phainon.scourge".into()],
        1.,
    );
}
#[test]
fn front_only_summons_while_transformed_and_back_rank_six_flame_is_temporary() {
    for row in [BattleRow::Front, BattleRow::Back] {
        let mut s = raw(row, 1);
        let mut b = build(140802);
        b.eidolons = 6;
        let mut builds = vec![b];
        if row == BattleRow::Front {
            builds.push(CharacterBuild::new(OTHER, 140202));
        }
        s.install_lineup_with_fixed_allies(&builds, thief(10))
            .unwrap();
        let back = row == BattleRow::Back;
        assert_eq!(s.mechanics.controlled_summons["fire_thief"], back);
        close(
            s.mechanics.traditional_summons[0].speed,
            if back { 300. } else { 236. },
        );
        if !back {
            s.max_actions = 4;
            s.mechanics.resources.get_mut(&PHAINON).unwrap().initial = 6.;
        }
        let r = simulate(&s, 42).unwrap();
        if !back {
            let khaslana = s.mechanics.transformations[&PHAINON].entity_id;
            close(
                state(&r, khaslana).dynamic_values[&"fire_thief.stolen".into()],
                3.,
            );
            assert_eq!(r.summon_axes[0].owner, khaslana);
        }
    }
}
#[test]
fn front_e6_prefers_current_hp_instead_of_backline_max_hp() {
    let run = |rank| {
        let mut b = build(1408);
        b.eidolons = rank;
        let mut s = base(b, 2);
        s.max_actions = 2;
        s.mechanics.resources.get_mut(&PHAINON).unwrap().initial = 12.;
        s.waves[0][1].stats.max_hp = 2e6;
        s.waves[0][1].initial_hp = 500000.;
        simulate(&s, 42).unwrap()
    };
    let before = run(5);
    let after = run(6);
    close(state(&after, UnitId(3)).hp, state(&before, UnitId(3)).hp);
    let damage = loss(&before, 0) + 500000. - state(&before, UnitId(3)).hp;
    close(loss(&after, 0) - loss(&before, 0), damage * 0.36);
}
#[test]
fn temporary_flame_preserves_twin_dragons_and_equipment_slots() {
    let (moon, owner, companion) = (UnitId(0), UnitId(1), UnitId(2));
    use BattleRow::{Back, Front};
    let mut s = super::quantum_scene(
        vec![
            (unit(moon, 100.), Front),
            (unit(owner, 100.), Front),
            (unit(companion, 100.), Back),
        ],
        2,
    );
    let mut t = thief(0);
    t.twin_dragons = Some(TwinDragonsBuild {
        imbibitor: moon,
        companion,
        level_base_attack: 100.,
    });
    t.imbibitor_lunae = vec![ImbibitorLunaePath::Combo];
    t.trait_status.push(LineupTrait {
        id: Some(100102),
        members: 2,
        active_threshold: 2,
    });
    let mut equipped = Vec::new();
    s.install_lineup_with_equipment(
        &[
            super::build_at(owner, 140802, None),
            CharacterBuild::new(moon, 121302),
            CharacterBuild::new(companion, 141402),
        ],
        t,
        |scene, current| {
            equipped.push((scene.allies[current].id, current));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(equipped, [(moon, 0), (owner, 1), (companion, 2)]);
    assert_eq!(s.mechanics.trait_status[1].members, 2);
    assert_eq!(s.allies.len(), 3);
    close(s.mechanics.currency_wars[1].damage_bonus, 0.12);
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, companion)
        .dynamic_values
        .contains_key(&"twin_dragons.charge".into()));
}
#[test]
fn thief_with_partial_weights_is_rejected_and_inactive_trait_cannot_win() {
    let mut s = raw(BattleRow::Back, 2);
    let mut t = thief(10);
    t.trait_status[0].active_threshold = 0;
    s.install_lineup_with_fixed_allies(&[build(140802)], t)
        .unwrap();
    assert!(s.mechanics.traditional_summons.is_empty());
    close(s.mechanics.currency_wars[1].damage_bonus, 0.);
    s.mechanics.challenge_weights.insert(UnitId(2), 99);
    assert!(BattleSession::new(&s, 42).is_err());
    s.mechanics.challenge_weights.insert(UnitId(3), 1);
    s.waves[0][0].initial_hp = 1.;
    s.max_actions = 7;
    assert_eq!(
        simulate(&s, 42).unwrap().termination,
        Termination::ActionLimit
    );
}
#[test]
fn transformation_speed_and_e2_extra_turn_use_separate_clocks() {
    for (rank, expected) in [(0, 10000. / 60.), (1, 10000. / 66.), (2, 0.)] {
        let mut b = build(1408);
        b.eidolons = rank;
        b.initial_energy = Some(12.);
        let mut s = base(b, 1);
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, expected);
        close(
            state(&r, KHASLANA).dynamic_values[&"phainon.remaining".into()],
            if rank == 2 { 7. } else { 6. },
        );
    }
}
#[test]
fn front_transformation_ends_thief_and_preserves_unspent_challenge_reduction() {
    let mut s = raw(BattleRow::Front, 1);
    let mut b = build(140802);
    b.initial_energy = Some(12.);
    s.install_lineup(&[b, super::build_at(OTHER, 110502, Some(0.))], thief(0))
        .unwrap();
    let khaslana = s.mechanics.transformations[&PHAINON].entity_id;
    s.max_av = 2000.;
    s.max_actions = 60;
    s.waves[0][0].stats.max_hp = 1e10;
    s.waves[0][0].initial_hp = 1e10;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut started = false;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert && (started || d.legal.is_empty()) {
            session.submit(id, None).unwrap();
        } else {
            let pick = if !started {
                "phainon.ultimate"
            } else if d.point == DecisionPoint::ExtraTurn {
                "phainon.enhanced_basic"
            } else {
                "phainon.basic"
            };
            let op = d
                .legal
                .iter()
                .find(|op| {
                    let actor = &d.observation.units[op.actor];
                    let actions = if actor.id == khaslana {
                        &s.mechanics.transformations[&PHAINON].entity_actions
                    } else {
                        assert_eq!(actor.id, PHAINON);
                        &s.allies[0].actions
                    };
                    actions[op.action].id == pick
                })
                .unwrap()
                .clone();
            session.submit(id, Some(op)).unwrap();
            started = true;
        }
    }
    let r = session.into_result().unwrap();
    assert!(!r.summon_axes[0].present);
    assert_eq!(r.summon_axes[0].owner, PHAINON);
    close(
        state(&r, PHAINON).dynamic_values[&"fire_thief.stolen".into()],
        18.,
    );
    assert!(!state(&r, PHAINON)
        .modifiers
        .iter()
        .any(|m| m.id == "phainon.form"));
}

#[test]
fn replacement_removes_the_caster_too_and_has_its_own_health() {
    let mut s = transformed(2);
    s.allies[0].initial_hp = 321.;
    let r = simulate(&s, 42).unwrap();
    let owner = state(&r, PHAINON);
    assert!(owner.alive && owner.absent && state(&r, OTHER).absent);
    close(owner.hp, 321.);
    close(owner.max_hp, 1000.);
    let k = state(&r, KHASLANA);
    assert!(k.alive && k.ally && !k.absent);
    assert_eq!(k.form_owner, Some(PHAINON));
    close(k.max_hp, 3700.);
    assert_eq!(k.ultimate_resource, None);
}

fn monitor_exit(s: &mut Scenario) {
    // 敌方见证者在换队期间始终在场。先于 -80 的变身保命记录濒死次数。
    for (priority, event, amount) in [
        (-81, BattleEvent::BeforeIncapacitation, 1.),
        (0, BattleEvent::Death, 10.),
        (0, BattleEvent::Revive, 20.),
    ] {
        s.mechanics.register_trigger_at(
            priority,
            Trigger::new(
                s.waves[0][0].id,
                event,
                vec![Effect::Energy {
                    amount,
                    target: Target::SelfUnit,
                }],
            ),
        );
    }
}
#[test]
fn lethal_exit_dispatches_prevention_once_but_timeout_skips_it() {
    for fatal in [false, true] {
        let mut s = transformed(if fatal { 4 } else { 9 });
        monitor_exit(&mut s);
        // 变身保命在监听结束后才回血。后置探针仍能读到前置探针记录的次数。
        let mut after = Trigger::new(
            UnitId(2),
            BattleEvent::BeforeIncapacitation,
            vec![Effect::SetDynamicValue {
                key: "after_prevention".into(),
                value: battle_core::expression::Expression::TargetEnergy {
                    target: Target::SelfUnit,
                },
                target: Target::SelfUnit,
            }],
        );
        after.subject = Some(KHASLANA.into());
        s.mechanics.register_trigger_at(-79, after);
        let order: Vec<_> = s
            .mechanics
            .triggers_by_priority()
            .filter(|t| t.event == BattleEvent::BeforeIncapacitation)
            .map(|t| t.owner.clone())
            .collect();
        assert_eq!(
            order,
            [
                EventId::Unit(UnitId(2)),
                EventId::Unit(KHASLANA),
                EventId::Unit(UnitId(2))
            ]
        );
        if fatal {
            let f = &mut s.waves[0][0];
            f.stats.speed = 80.;
            f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
        }
        let r = simulate(&s, 42).unwrap();
        let witness = state(&r, UnitId(2));
        close(witness.energy, if fatal { 1. } else { 0. });
        assert_eq!(
            witness
                .dynamic_values
                .get(&"after_prevention".into())
                .copied(),
            fatal.then_some(1.)
        );
        assert!(state(&r, PHAINON).alive && state(&r, OTHER).alive);
        assert!(
            !state(&r, PHAINON).absent && !state(&r, OTHER).absent && state(&r, KHASLANA).absent
        );
        close(r.penalty_av, 0.);
    }
}
#[cfg(feature = "diagnostics")]
#[test]
fn replay_requires_the_new_actor_id_and_preserves_target_choice() {
    let khaslana = UnitId(5);
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;
    let mut s = base(build(1408), 3);
    s.mechanics.resources.get_mut(&PHAINON).unwrap().initial = 12.;
    s.max_actions = 2;
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let script = |actor: UnitId| -> ReplayScript {
        serde_json::from_value(json!({"schema_version":1,"steps":[
            {"point":"insert","choice":{"kind":"action","actor":PHAINON,"action":"phainon.ultimate"}},
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"extra_turn","choice":{"kind":"action","actor":actor,"action":"phainon.enhanced_basic","target":UnitId(4)}}
        ]})).unwrap()
    };
    assert!(replay(&file, 42, &script(PHAINON)).is_err());
    let steps = script(khaslana);
    let report = replay(&file, 42, &steps).unwrap();
    let r = report.battle_result();
    close(loss(r, 0), 0.);
    close(loss(r, 1), 13.5);
    close(loss(r, 2), 45.);
    assert!(r.events.iter().any(|e| e.kind == "action"
        && e.actor == EventId::Unit(khaslana)
        && e.action.as_deref() == Some("phainon.enhanced_basic")));
}

#[test]
fn original_team_keeps_hp_energy_and_revival_while_away() {
    let mut s = transformed(4);
    s.allies[0].initial_hp = 430.;
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 30.,
    });
    s.allies[1].initial_energy = 40.;
    s.allies[1].initial_hp = 80.;
    s.allies[1].stats.speed = 300.;
    let f = &mut s.waves[0][0];
    f.stats.speed = 80.;
    f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    let p = state(&r, PHAINON);
    assert_eq!(p.revivals_left, 1);
    close(p.hp, 430.);
    let other = state(&r, OTHER);
    close(other.hp, 80.);
    close(other.energy, 40.);
    close(other.remaining_distance, 10000.);
    close(r.elapsed_av, 125.);
    close(r.penalty_av, 0.);
}
fn with_renewal(actions: u32) -> Scenario {
    renewal(transformed(actions))
}
fn renewal(mut s: Scenario) -> Scenario {
    *s.mechanics
        .dynamic_values
        .get_mut(&PHAINON)
        .unwrap()
        .get_mut(&"phainon.cyrene_renewal".into())
        .unwrap() = 1.;
    monitor_exit(&mut s);
    let khaslana = s.mechanics.transformations[&PHAINON].entity_id;
    // 用敌方能量核对最终一击的实际执行次数和执行者。
    s.mechanics.triggers.push(Trigger {
        owner: s.waves[0][0].id.into(),
        event: BattleEvent::ActionEnd,
        subject: Some(khaslana.into()),
        action: Some("phainon.finisher".into()),
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount: 4.,
            target: Target::SelfUnit,
        }],
    });
    s
}

#[test]
fn renewal_finishes_the_first_cycle_then_keeps_the_same_entity() {
    let r = simulate(&with_renewal(10), 42).unwrap();
    close(state(&r, UnitId(2)).energy, 4.);
    assert!(state(&r, PHAINON).absent && state(&r, OTHER).absent);
    assert_eq!(
        r.units
            .iter()
            .filter(|u| u.form_owner == Some(PHAINON))
            .count(),
        1
    );
    let k = state(&r, KHASLANA);
    assert!(!k.absent);
    close(k.dynamic_values[&"phainon.remaining".into()], 7.);
    assert_eq!(state(&r, PHAINON).ultimate_resource, Some(3.));
}

#[test]
fn renewal_never_blocks_the_fatal_exit() {
    let mut s = with_renewal(4);
    let f = &mut s.waves[0][0];
    f.stats.speed = 80.;
    f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).energy, 5.);
    assert!(!state(&r, PHAINON).absent && !state(&r, OTHER).absent);
    assert!(state(&r, KHASLANA).absent);
    // 满额天裁 16×45%+450%，提前收尾剩余七回合，最终攻击仅有八分之一。
    close(loss(&r, 0), 18. * (16. * 0.45 + 4.5 + 9.6 / 8.));
}
#[test]
fn two_ultimates_do_not_reactivate_the_previous_entity_or_duplicate_passives() {
    let mut s = transformed(13);
    // 预置两次终结技费用，隔离队友充能和六魂强化。
    let resource = s.mechanics.resources.get_mut(&PHAINON).unwrap();
    resource.initial = 24.;
    resource.maximum = 24.;
    s.max_av = 4000.;
    let f = &mut s.waves[0][0];
    f.stats.speed = 8.;
    f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
    monitor_exit(&mut s);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).energy, 1.);
    assert!(!state(&r, PHAINON).absent && !state(&r, OTHER).absent);
    assert_eq!(state(&r, PHAINON).ultimate_resource, Some(0.));
    let forms: Vec<_> = r
        .units
        .iter()
        .filter(|u| u.form_owner == Some(PHAINON))
        .collect();
    assert_eq!(
        forms.iter().map(|u| u.id).collect::<Vec<_>>(),
        [KHASLANA, UnitId(4)]
    );
    assert!(forms.iter().all(|u| u.absent));
}
#[test]
fn replacement_identity_cannot_shadow_a_real_participant() {
    let mut s = transformed(2);
    s.mechanics
        .transformations
        .get_mut(&PHAINON)
        .unwrap()
        .entity_id = OTHER;
    assert!(BattleSession::new(&s, 42).is_err());
}
#[test]
fn removing_the_entity_passive_exposes_actual_death() {
    let mut s = transformed(4);
    monitor_exit(&mut s);
    let listeners = s.mechanics.priority_triggers.get_mut(&-80).unwrap();
    let index = listeners
        .iter()
        .position(|t| {
            t.owner == EventId::Unit(KHASLANA)
                && t.subject == Some(EventId::Unit(KHASLANA))
                && t.event == BattleEvent::BeforeIncapacitation
                && t.effects
                    .iter()
                    .any(|e| matches!(e, Effect::PreventFormDeath { .. }))
        })
        .expect("缺少卡厄斯兰那的变身保命监听");
    listeners.remove(index);
    let f = &mut s.waves[0][0];
    f.stats.speed = 80.;
    f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, KHASLANA).alive);
    close(state(&r, UnitId(2)).energy, 11.);
}

#[test]
fn active_thief_uses_replacements_live_progress_for_victory() {
    let mut s = raw(BattleRow::Front, 2);
    let mut b = build(140802);
    b.initial_energy = Some(12.);
    s.install_lineup(&[b, CharacterBuild::new(OTHER, 100502)], thief(0))
        .unwrap();
    s.max_actions = 4;
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.challenge_weights = [(s.waves[0][0].id, 97), (s.waves[0][1].id, 3)].into();
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.termination, Termination::ChallengeProgressReached);
    assert!(
        state(&r, s.waves[0][1].id).alive
            && !state(&r, s.mechanics.transformations[&PHAINON].entity_id).absent
    );
    close(
        state(&r, s.mechanics.transformations[&PHAINON].entity_id).dynamic_values
            [&"fire_thief.stolen".into()],
        3.,
    );
}
#[test]
fn four_party_members_return_after_a_lethal_hit_in_the_renewed_cycle() {
    let khaslana = UnitId(5);
    let mut s = renewal(transformed_party(11, true));
    let f = &mut s.waves[0][0];
    // 第八回合在 1166.67 AV 打出最终攻击，敌方在 1250 AV 命中同一个临时实体。
    f.stats.speed = 8.;
    f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 1250.);
    close(state(&r, UnitId(4)).energy, 9.);
    for id in [PHAINON, OTHER, UnitId(2), UnitId(3)] {
        let original = state(&r, id);
        assert!(original.alive && !original.absent);
        close(original.hp, 1000.);
    }
    assert_eq!(
        r.units
            .iter()
            .filter(|u| u.form_owner == Some(PHAINON))
            .count(),
        1
    );
    assert!(state(&r, khaslana).absent);
}

#[test]
fn lethal_exit_respects_the_action_budget_before_the_finisher() {
    for limit in [3, 4] {
        let mut s = transformed(limit);
        let f = &mut s.waves[0][0];
        f.stats.speed = 80.;
        f.actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, limit);
        assert_eq!(r.termination, Termination::ActionLimit);
        assert_eq!(state(&r, OTHER).absent, limit == 3);
    }
}
#[test]
fn interrupting_an_ally_does_not_extend_sunshine_timed_by_hyacine() {
    let mut s = super::quantum_scene(
        vec![
            (unit(PHAINON, 100.), BattleRow::Front),
            (unit(OTHER, 150.), BattleRow::Front),
            (unit(UnitId(2), 50.), BattleRow::Front),
        ],
        1,
    );
    s.mechanics.currency_wars.clear();
    let mut h = super::build_at(UnitId(2), 1409, None);
    h.initial_energy = Some(140.);
    s.install_lineup_with_fixed_allies(&[build(1408), h], TeamBuild::default())
        .unwrap();
    s.mechanics.resources.get_mut(&PHAINON).unwrap().initial = 15.;
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut first = true;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        let actor = if first {
            2
        } else if d.point == DecisionPoint::Insert {
            session.submit(id, None).unwrap();
            continue;
        } else {
            assert!(d.legal.iter().any(|op| op.actor == 1));
            0
        };
        let op = d
            .legal
            .iter()
            .find(|op| {
                op.actor == actor && s.allies[actor].actions[op.action].kind == ActionKind::Ultimate
            })
            .unwrap()
            .clone();
        session.submit(id, Some(op)).unwrap();
        first = false;
    }
    let r = session.into_result().unwrap();
    let ticks = |id| {
        state(&r, id)
            .modifiers
            .iter()
            .find(|m| m.id == "hyacine.sunny")
            .unwrap()
            .remaining_ticks
    };
    assert_eq!(ticks(OTHER), ticks(PHAINON));
}

#[test]
fn fire_thief_cannot_take_over_an_existing_challenge_reduction() {
    let mut s = raw(BattleRow::Back, 1);
    let install =
        |s: &mut Scenario| s.install_lineup_with_fixed_allies(&[build(140802)], thief(10));
    for holder in [OTHER, PHAINON] {
        s.mechanics.challenge_reduction = Some((holder, "other.value".into()));
        super::rejected_install(&mut s, install);
    }
    s.mechanics.challenge_reduction = None;
    install(&mut s).unwrap();
    assert_eq!(
        s.mechanics.challenge_reduction,
        Some((PHAINON, "fire_thief.stolen".into()))
    );
    simulate(&s, 42).unwrap();
}

#[test]
fn shared_finisher_excludes_a_zero_hp_enemy_before_its_forced_phase_change() {
    let run = |n, transition| {
        let mut s = back(1, 0, n);
        // 把随机弹射固定为对最低血量敌人的致命一击，保留同一动作中的均摊段。
        let first = s.allies[0]
            .actions
            .iter_mut()
            .find(|a| matches!(a.effects.first(), Some(Effect::DynamicBounce { .. })))
            .unwrap();
        if transition {
            first.effects[0] = damage(10., Target::EnemyLowestHp);
            s.waves[0][0].initial_hp = 1.;
            s.mechanics.enemy_phases.insert(
                UnitId(2),
                vec![EnemyPhase {
                    max_hp: 1000.,
                    toughness: None,
                    actions: None,
                    clear_modifiers: false,
                }],
            );
        } else {
            first.effects.remove(0);
        }
        simulate(&s, 42).unwrap()
    };
    let single = run(1, false);
    let total = loss(&single, 0);
    assert!(total > 0.);
    for n in [2, 3] {
        let r = run(n, true);
        assert_eq!(state(&r, UnitId(2)).phase, 2);
        close(state(&r, UnitId(2)).hp, 1000.);
        for i in 1..n {
            close(loss(&r, i), total / (n - 1) as f64);
        }
    }
}

#[test]
fn conflicting_transformation_state_rejects_the_whole_lineup() {
    for key in [
        "phainon.scourge",
        "phainon.spent",
        "phainon.remaining",
        "phainon.enemies",
        "phainon.fury",
        "phainon.rain_damage",
        "phainon.b2_used",
        "phainon.attacked",
        "phainon.cyrene_renewal",
        "phainon.energy_ready",
        "phainon.limbo",
        "phainon.cyrene_overflow",
    ] {
        let mut s = raw(BattleRow::Front, 1);
        s.mechanics.currency_wars.clear();
        s.mechanics
            .dynamic_values
            .entry(PHAINON)
            .or_default()
            .insert(key.into(), 3.);
        super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(&[build(1408)], TeamBuild::default())
        });
    }
}

#[test]
fn a_single_support_action_grants_one_energy_trace_bonus_even_with_two_pulses() {
    let mut b = build(1408);
    b.traces.b2 = true;
    let mut s = base(b, 1);
    s.allies[1].stats.speed = 250.;
    s.allies[1].actions = vec![action(
        "double",
        vec![
            Effect::Energy {
                target: Target::AllAllies,
                amount: 5.
            };
            2
        ],
    )];
    for actions in 1..=2 {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            state(&r, PHAINON).ultimate_resource,
            Some(2. * f64::from(actions))
        );
    }
}

#[test]
fn preexisting_stolen_progress_rejects_both_rows_without_overwriting_the_template() {
    for row in [BattleRow::Front, BattleRow::Back] {
        let mut s = raw(row, 1);
        s.mechanics
            .dynamic_values
            .entry(PHAINON)
            .or_default()
            .insert("fire_thief.stolen".into(), 3.);
        super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(&[build(140802)], thief(10))
        });
    }
}

#[test]
fn fatal_guard_goes_directly_to_finisher_while_surviving_guard_counters() {
    for fatal in [false, true] {
        let mut s = transformed(4);
        s.waves[0][0].actions = vec![action(
            "attack",
            vec![damage(if fatal { 100000. } else { 1. }, Target::AllEnemies)],
        )];
        for (id, amount) in [("phainon.counter", 1.), ("phainon.finisher", 10.)] {
            s.mechanics.triggers.push(Trigger {
                owner: UnitId(2).into(),
                event: BattleEvent::ActionEnd,
                subject: Some(KHASLANA.into()),
                action: Some(id.into()),
                uses: 0,
                expires_on: None,
                duration: 0,
                effects: vec![Effect::Energy {
                    amount,
                    target: Target::SelfUnit,
                }],
            });
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        session.submit(d.id, Some(d.legal[0].clone())).unwrap();
        let d = super::next_decision(&mut session);
        let guard = d
            .legal
            .iter()
            .find(|op| {
                s.mechanics.transformations[&PHAINON].entity_actions[op.action].id
                    == "phainon.guard"
            })
            .unwrap()
            .clone();
        let fork = session.fork().unwrap();
        for mut branch in [session, fork] {
            branch.submit(d.id, Some(guard.clone())).unwrap();
            let r = super::play_steps(&s, branch, &[]);
            close(state(&r, UnitId(2)).energy, if fatal { 10. } else { 1. });
            assert_eq!(state(&r, KHASLANA).absent, fatal);
        }
    }
}

#[test]
fn backline_snapshots_and_rank_six_damage_slots_are_exclusive() {
    for (rank, key) in [(0, "phainon.back.targets"), (6, "phainon.back.damage")] {
        let mut s = raw(BattleRow::Back, 1);
        let mut b = build(140802);
        b.eidolons = rank;
        s.mechanics
            .dynamic_values
            .entry(PHAINON)
            .or_default()
            .insert(key.into(), 3.);
        super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        });
    }
}

#[test]
fn first_eidolon_crit_buff_is_inherited_and_retained_after_normal_exit() {
    for rank in [0, 1] {
        let mut b = build(1408);
        b.eidolons = rank;
        b.initial_energy = Some(12.);
        let mut s = base(b, 1);
        s.max_av = 2000.;
        for (actions, id) in [(2, KHASLANA), (9, PHAINON)] {
            s.max_actions = actions;
            let r = simulate(&s, 42).unwrap();
            assert_eq!(
                state(&r, id).modifiers.iter().any(|m| m.id == "phainon.e1"),
                rank == 1,
                "{id}"
            );
        }
    }
}

#[test]
fn low_hp_changes_automatic_guard_but_preserves_manual_access() {
    let khaslana = UnitId(5);
    // 变身后上限 3700，天裁结束后当前生命 1000 + 740。分别保留 9% 与 11%。
    for (ratio, keep_delay, expected) in [(0.09, false, 2.), (0.11, false, 3.), (0.11, true, 2.)] {
        let cost = 1740. / 3700. - ratio;
        let mut s = base(build(1408), 3);
        s.mechanics.resources.get_mut(&PHAINON).unwrap().initial = 12.;
        s.max_actions = 3;
        let delay = keep_delay.then(|| {
            s.mechanics.auto_target_priorities.insert(
                "cw/status/keep_delay".into(),
                AutoTargetPriority::KeepActionDelay,
            );
            timed_status(
                &mut s,
                "keep_delay",
                StatusKind::Debuff,
                2,
                &[],
                None,
                Target::AllEnemies,
            )
            .unwrap()
        });
        let form = s.mechanics.transformations.get_mut(&PHAINON).unwrap();
        let rain = form
            .entity_actions
            .iter_mut()
            .find(|a| a.id == "phainon.rain")
            .unwrap();
        rain.effects.extend(delay);
        rain.effects.push(Effect::ConsumeHp {
            cost: HpCost::Max { ratio: cost },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        });
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, khaslana).dynamic_values[&"phainon.scourge".into()],
            expected,
        );
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        session.submit(d.id, Some(d.legal[0].clone())).unwrap();
        let form = &s.mechanics.transformations[&PHAINON];
        for choice in ["phainon.rain", "phainon.guard"] {
            let d = super::next_decision(&mut session);
            if choice == "phainon.guard" {
                let k = super::observed(&d, khaslana);
                close(k.hp / k.max_hp, 1740. / 3700. - cost);
            }
            let op = d
                .legal
                .iter()
                .find(|op| form.entity_actions[op.action].id == choice)
                .unwrap()
                .clone();
            session.submit(d.id, Some(op)).unwrap();
        }
    }
}

#[test]
fn automatic_return_restores_only_the_controlled_summon_to_phainon() {
    let mut s = raw(BattleRow::Front, 1);
    let mut b = build(140802);
    b.initial_energy = Some(12.);
    s.install_lineup(&[b, super::build_at(OTHER, 110502, Some(0.))], thief(0))
        .unwrap();
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "companion".into(),
        owner: PHAINON,
        speed: 1.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("wait", vec![])
        },
    });
    s.max_av = 2000.;
    s.waves[0][0].stats.max_hp = 1e10;
    s.waves[0][0].initial_hp = 1e10;
    s.max_actions = 4;
    let entering = simulate(&s, 42).unwrap();
    assert_eq!(
        entering.summon_axes[0].owner,
        s.mechanics.transformations[&PHAINON].entity_id
    );
    assert!(entering.summon_axes[0].present);
    assert_eq!(entering.summon_axes[1].owner, PHAINON);
    assert!(!entering.summon_axes[1].present);
    s.max_actions = 31;
    let returned = simulate(&s, 42).unwrap();
    assert_eq!(returned.summon_axes[0].owner, PHAINON);
    assert!(!returned.summon_axes[0].present);
    assert_eq!(returned.summon_axes[1].owner, PHAINON);
    assert!(returned.summon_axes[1].present);
}

#[test]
fn active_thief_cannot_claim_a_reserve_as_a_defeated_enemy() {
    let mut s = raw(BattleRow::Front, 2);
    let mut b = build(140802);
    b.initial_energy = Some(12.);
    s.install_lineup(&[b, super::build_at(OTHER, 110502, Some(0.))], thief(0))
        .unwrap();
    s.max_actions = 4;
    s.mechanics.queue_capacity = Some(1);
    s.mechanics.challenge_weights = [(s.waves[0][0].id, 3), (s.waves[0][1].id, 97)].into();
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.termination, Termination::ActionLimit);
    assert!(state(&r, s.waves[0][0].id).alive);
    assert!(!r.units.iter().any(|u| u.id == s.waves[0][1].id));
    close(
        state(&r, s.mechanics.transformations[&PHAINON].entity_id).dynamic_values
            [&"fire_thief.stolen".into()],
        6.,
    );
}
