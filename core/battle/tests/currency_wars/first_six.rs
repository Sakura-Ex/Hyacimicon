//! 前六名角色合队，覆盖同乘区、前后台边界和队伍装配顺序。
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use BattleRow::{Back, Front};

const AHA: UnitId = UnitId(0);
const JADE: UnitId = UnitId(1);
const AGLAEA: UnitId = UnitId(2);
const ASHVEIL: UnitId = UnitId(3);
const KAFKA: UnitId = UnitId(4);
const CLARA: UnitId = UnitId(5);
fn six(reverse: bool) -> Scenario {
    let roles = [
        (AHA, 151112, Front),
        (JADE, 131402, Back),
        (AGLAEA, 140202, Front),
        (ASHVEIL, 150402, Back),
        (KAFKA, 100502, Front),
        (CLARA, 110702, Front),
    ];
    let mut s = super::quantum_scene(
        roles
            .iter()
            .map(|&(id, _, row)| (unit(id, 100.), row))
            .collect(),
        3,
    );
    let mut builds = roles.map(|(id, role, _)| CharacterBuild::new(id, role));
    if reverse {
        builds.reverse();
    }
    s.ally_skill_points.initial = 3;
    s.max_actions = 45;
    s.mechanics.base_attack.insert(JADE, 7.);
    for f in &mut s.waves[0] {
        f.stats.max_hp = 1e9;
        f.initial_hp = 1e9;
        f.stats.speed = 85.;
        f.actions = vec![action("hit", vec![damage(1., Target::AllEnemies); 2])];
    }
    let mut team = TeamBuild {
        moment: Some(AhaMoment {
            speed: 100.,
            base_damage: 100.,
            ..Default::default()
        }),
        ..Default::default()
    };
    team.svarog.enhancements = vec![3001, 3005, 2006];
    s.install_lineup(&builds, team).unwrap();
    s
}

#[test]
fn first_five_register_opening_and_attack_priorities_by_source() {
    for reverse in [false, true] {
        let s = six(reverse);
        let m = &s.mechanics;
        for (id, action) in [
            (AHA, AHA_FOLLOW_UP),
            (JADE, JADE_FOLLOW_UP),
            (ASHVEIL, ASHVEIL_FOLLOW_UP),
            (ASHVEIL, ASHVEIL_ENHANCED_FOLLOW_UP),
            (KAFKA, KAFKA_FOLLOW_UP),
        ] {
            assert_eq!(
                m.insert_abilities[&id][action].priority,
                InsertAbilityPriority::Attack
            );
        }
        for (id, at) in [
            (AHA, -85),
            (ASHVEIL, -80),
            (AGLAEA, -80),
            (KAFKA, -80),
            (JADE, -55),
        ] {
            assert!(
                m.priority_triggers[&at]
                    .iter()
                    .any(|t| t.owner == id.into() && t.event == BattleEvent::BattleStart),
                "{id} at {at}"
            );
        }
    }
    // 本体的开场增益与秘技分开登记，避免把攻击提前到其他角色的增益之前。
    let ids = [
        (UnitId(0), 1314),
        (UnitId(1), 1402),
        (UnitId(2), 1504),
        (UnitId(3), 1005),
    ];
    let mut base = super::quantum_scene(
        ids.iter().map(|&(id, _)| (unit(id, 100.), Front)).collect(),
        1,
    );
    base.mechanics.currency_wars.clear();
    base.mechanics.base_attack.insert(UnitId(0), 7.);
    let builds = ids.map(|(id, n)| {
        let mut b = CharacterBuild::new(id, n);
        b.technique = true;
        b
    });
    base.install_lineup(&builds, TeamBuild::default()).unwrap();
    for (id, _) in ids {
        for at in [-80, -60] {
            assert!(
                base.mechanics.priority_triggers[&at]
                    .iter()
                    .any(|t| t.owner == id.into() && t.event == BattleEvent::BattleStart),
                "{id} at {at}"
            );
        }
    }
    simulate(&base, 42).unwrap();
}

#[test]
fn kafka_team_buff_respects_rows_in_a_six_character_party() {
    let mut s = six(false);
    s.max_actions = 1;
    let r = simulate(&s, 42).unwrap();
    for (id, should_apply) in [
        (KAFKA, true),
        (CLARA, true),
        (AGLAEA, true),
        (JADE, false),
        (ASHVEIL, false),
    ] {
        assert_eq!(
            state(&r, id).modifiers.iter().any(|m| m.id == KAFKA_TEAM),
            should_apply,
            "{id}"
        );
    }
}

#[test]
fn reversing_builds_preserves_the_complete_fight() {
    let a = six(false);
    let b = six(true);
    for seed in [1, 42, 123] {
        let r = simulate(&a, seed).unwrap();
        assert_eq!(r.actions, 45);
        assert!(state(&r, UnitId(6)).hp < 1e9);
        assert_eq!(
            format!("{r:?}"),
            format!("{:?}", simulate(&b, seed).unwrap())
        );
    }
}

#[test]
fn two_back_row_team_bonuses_add_in_the_same_bucket() {
    let mut s = super::quantum_scene(
        vec![
            (unit(UnitId(0), 1000.), Front),
            (unit(UnitId(1), 1.), Back),
            (unit(UnitId(2), 1.), Back),
        ],
        1,
    );
    let builds = [(UnitId(1), 131402), (UnitId(2), 110702)].map(|(owner, id)| {
        let mut b = CharacterBuild::new(owner, id);
        b.eidolons = 5;
        b.initial_energy = Some(0.);
        b
    });
    s.install_lineup_with_fixed_allies(&builds, TeamBuild::default())
        .unwrap();
    s.allies[0].actions = vec![action("probe", vec![damage(100., Target::AllEnemies)])];
    // 翡翠 3% + 3%，克拉拉 2% + 2%。用两次不同基础伤害抵消固定附伤。
    let hp = |s: &Scenario| state(&simulate(s, 42).unwrap(), UnitId(3)).hp;
    let first = hp(&s);
    s.allies[0].actions[0].effects = vec![damage(200., Target::AllEnemies)];
    close(first - hp(&s), 110.);
}

#[test]
fn garmentmaker_name_collision_is_rejected_during_atomic_install() {
    let mut s = super::quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 1);
    let lineup = [CharacterBuild::new(UnitId(0), 140202)];
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "a/garmentmaker".into(),
        owner: UnitId(0),
        speed: s.allies[0].stats.speed,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("call", vec![damage(1., Target::AllEnemies)])
        },
    });
    // 传统召唤物的轴名独立。用裁衣匠首次入场的身份预占其元素面板，检验冲突时整队回滚。
    const GARMENTMAKER: UnitId = UnitId(2);
    let profile = s.mechanics.element_profiles[&UnitId(0)].clone();
    s.mechanics.element_profiles.insert(GARMENTMAKER, profile);
    let before = format!("{s:?}");
    assert!(s
        .install_lineup_with_fixed_allies(&lineup, TeamBuild::default())
        .is_err());
    assert_eq!(format!("{s:?}"), before);
    s.mechanics.element_profiles.remove(&GARMENTMAKER);
    s.install_lineup_with_fixed_allies(&lineup, TeamBuild::default())
        .unwrap();
    assert_eq!(s.mechanics.memosprites[0].unit.id, GARMENTMAKER);
    assert_eq!(s.mechanics.traditional_summons[0].id, "a/garmentmaker");
}

#[cfg(feature = "diagnostics")]
#[test]
fn full_lineup_replays_with_the_same_summons_and_attacks() {
    let s = six(false);
    let file = battle_core::diagnostics::ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap())
        .unwrap();
    let run = |scene| serde_json::to_value(simulate(scene, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&file.battle));
}

#[test]
fn lineup_input_order_preserves_jades_back_position() {
    for jade_first in [false, true] {
        let mut s = super::quantum_scene(
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 100.), Back),
            ],
            1,
        );
        s.mechanics.currency_wars.clear();
        s.mechanics.ally_positions = [Front, Back]
            .map(|row| BattlePosition::Line { row, slot: 0 })
            .to_vec();
        let mut builds = [
            CharacterBuild::new(UnitId(0), 140202),
            CharacterBuild::new(UnitId(1), 131402),
        ];
        if jade_first {
            builds.reverse();
        }
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        assert_eq!(s.mechanics.currency_wars[1].row, Back);
        simulate(&s, 42).unwrap();
    }
}
#[test]
fn clara_and_kafka_both_scale_from_claras_white_attack() {
    use battle_core::modifiers::Property;
    let mut s = super::quantum_scene(
        vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)],
        1,
    );
    s.mechanics.currency_wars.clear();
    s.mechanics.base_attack.insert(UnitId(0), 6.);
    s.allies[0].stats.attack = 10.;
    let mut clara = CharacterBuild::new(UnitId(0), 1107);
    clara.eidolons = 2;
    clara.initial_energy = Some(110.);
    clara.traces.b3 = false;
    clara.levels.talent = 10;
    clara.levels.ultimate = 10;
    let hit = timed_status(
        &mut s,
        "accuracy",
        StatusKind::Buff,
        2,
        &[Property::EffectHit],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        subject: None,
        event: BattleEvent::BattleStart,
        uses: 1,
        action: None,
        expires_on: None,
        duration: 0,
        effects: vec![hit],
    });
    s.install_lineup(
        &[clara, CharacterBuild::new(UnitId(1), 1005)],
        TeamBuild::default(),
    )
    .unwrap();
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("attack", vec![damage(1., Target::AllEnemies)])];
    s.max_av = 60.;
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 100000. - 3.2 * (10. + 6. * 1.3));
}
#[test]
fn ashveil_rank_four_uses_base_attack_without_replacing_the_effective_panel() {
    let mut s = super::quantum_scene(
        vec![(unit(UnitId(0), 100.), Back), (unit(UnitId(1), 1.), Front)],
        1,
    );
    let mut b = CharacterBuild::new(UnitId(0), 150402);
    b.eidolons = 4;
    b.initial_energy = Some(150.);
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    for (base, expected) in [(6., 111.6), (10., 126.)] {
        s.mechanics.base_attack.insert(UnitId(0), base);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).hp, 100000. - expected * 1.24 * 1.08);
    }
}
#[test]
fn invalid_base_attack_is_rejected_before_any_action() {
    for (id, attack) in [
        (UnitId(2), 10.),
        (UnitId(0), -1.),
        (UnitId(0), f64::NAN),
        (UnitId(0), f64::INFINITY),
    ] {
        let mut s = super::quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 1);
        s.mechanics.base_attack.insert(id, attack);
        assert!(simulate(&s, 42).is_err());
    }
}

fn manual_group() -> Vec<Effect> {
    vec![
        damage(1., Target::AllEnemies),
        Effect::AttackFinish,
        damage(2., Target::AllEnemies),
        Effect::AttackFinish,
    ]
}

#[test]
fn two_finish_markers_share_one_debt_payment_and_one_bait_reward() {
    for (id, expected_hp, energy) in [(131402, 980., 0.), (150402, 1000., 8.)] {
        let mut s = super::quantum_scene(
            vec![(unit(UnitId(0), 1.), Back), (unit(UnitId(1), 800.), Front)],
            1,
        );
        let mut b = CharacterBuild::new(UnitId(0), id);
        b.initial_energy = Some(0.);
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        s.allies[1].actions = vec![action("manual", manual_group())];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, expected_hp);
        close(state(&r, UnitId(0)).energy, energy);
        close(
            state(&r, UnitId(2)).hp,
            100000. - 3. - if id == 131402 { 16. * 2. * 1.75 } else { 0. },
        );
        s.allies[1].actions[0].effects = vec![
            Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies)]
            };
            2
        ];
        let twice = simulate(&s, 42).unwrap();
        close(
            state(&twice, UnitId(1)).hp,
            1000. - 2. * (1000. - expected_hp),
        );
        close(state(&twice, UnitId(0)).energy, energy * 2.);
    }
}

#[test]
fn team_bonus_expires_with_kafka_and_is_restored_once_on_revival() {
    for (victim, revive) in [(0, false), (0, true), (1, true)] {
        let mut s = super::quantum_scene(
            vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 1.), Front)],
            1,
        );
        s.mechanics.currency_wars.clear();
        s.install_lineup_with_fixed_allies(
            &[CharacterBuild::new(UnitId(0), 1005)],
            TeamBuild::default(),
        )
        .unwrap();
        s.allies[victim].initial_hp = 1.;
        if revive {
            s.allies[victim].revival = Some(Revival {
                charges: 1,
                hp_fraction: 1.,
                av_penalty: 0.,
            });
        }
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("incoming", vec![damage(5., Target::AllEnemies)])];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            state(&r, UnitId(1))
                .modifiers
                .iter()
                .filter(|m| m.id == KAFKA_TEAM)
                .count(),
            usize::from(revive),
            "{victim} {revive}"
        );
    }
}

#[test]
fn back_clara_rank_two_and_jade_pawn_use_individual_white_attack() {
    let mut s = super::quantum_scene(
        vec![(unit(UnitId(0), 100.), Back), (unit(UnitId(1), 1.), Front)],
        1,
    );
    let mut b = CharacterBuild::new(UnitId(0), 110702);
    b.eidolons = 2;
    b.initial_energy = Some(0.);
    s.mechanics.base_attack.insert(UnitId(0), 6.);
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    close(
        state(&simulate(&s, 42).unwrap(), UnitId(2)).hp,
        100000. - (10. + 6. * 0.3) * 1.6 * 4. * 2. * 3.45,
    );
    let mut j = super::quantum_scene(
        vec![(unit(UnitId(0), 1.), Back), (unit(UnitId(1), 1000.), Front)],
        1,
    );
    j.allies[0].actions.clear();
    j.allies[1].actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
    j.mechanics.currency_wars[0].eidolons = 1;
    j.mechanics.base_attack.insert(UnitId(0), 6.);
    j.install_lineup_with_fixed_allies(
        &[{
            let mut b = CharacterBuild::new(UnitId(0), 131402);
            b.eidolons = 1;
            b.initial_energy = Some(0.);
            b
        }],
        TeamBuild::default(),
    )
    .unwrap();
    j.max_actions = 4;
    close(
        state(&simulate(&j, 42).unwrap(), UnitId(2)).hp,
        100000. - 3. - (3. * 16. + 6. * (10. + 6. * 0.05) * 1.32) * 2. * 1.8,
    );
}

#[test]
fn manual_groups_see_their_own_marks_but_completion_remembers_the_whole_attack() {
    for groups in [false, true] {
        let mut s = super::quantum_scene(
            vec![(unit(UnitId(0), 1.), Back), (unit(UnitId(1), 100.), Front)],
            1,
        );
        let mut mark = |id| {
            let mut effect = damage_mark(&mut s, id, 0.);
            if let Effect::AddModifier { target, .. } = &mut effect {
                *target = Target::AllEnemies;
            }
            effect
        };
        let first = mark("first");
        let second = mark("second");
        s.allies[1].actions = vec![action(
            "double",
            vec![
                first,
                damage(1., Target::AllEnemies),
                Effect::AttackFinish,
                Effect::RemoveModifier {
                    id: "first".into(),
                    from_any_source: true,
                    target: Target::AllEnemies,
                },
                second,
                damage(1., Target::AllEnemies),
                Effect::AttackFinish,
                Effect::RemoveModifier {
                    id: "second".into(),
                    from_any_source: true,
                    target: Target::AllEnemies,
                },
            ],
        )];
        let hit = |id: &str| Condition::TeammateAttackHitModifier { id: id.into() };
        for (event, amount, condition) in [
            (BattleEvent::AfterAttack, 1., hit("first")),
            (BattleEvent::AfterAttack, 2., hit("second")),
            (
                BattleEvent::AttackCompleted,
                10.,
                Condition::All {
                    conditions: vec![hit("first"), hit("second")],
                },
            ),
        ] {
            if !groups && event == BattleEvent::AfterAttack {
                continue;
            }
            s.mechanics.triggers.push(Trigger {
                owner: UnitId(0).into(),
                event,
                subject: Some(UnitId(1).into()),
                action: None,
                uses: 0,
                duration: 0,
                expires_on: None,
                effects: vec![Effect::Conditional {
                    condition,
                    else_effects: vec![],
                    then_effects: vec![Effect::Energy {
                        amount,
                        target: Target::SelfUnit,
                    }],
                }],
            });
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).energy, if groups { 13. } else { 10. });
        close(super::enemy_loss(&r, 0), 2.);
        assert!(state(&r, UnitId(2)).modifiers.is_empty());
    }
}
