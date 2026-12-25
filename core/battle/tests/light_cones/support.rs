//! 虚无（23006/23043）、存护（23051）、同谐（23034/23038/21018）、
//! 丰饶（21021）与欢愉（24006/22009/23054）光锥回归测试。

use super::*;
use battle_core::mechanics::attributes::Read;

#[test]
fn patience_is_all_you_need_stacks_speed_ticks_erode_dot_and_skips_reapply() {
    for (rank, spd_step, dot_ratio) in [(1u8, 0.048, 0.60), (5, 0.080, 1.00)] {
        let mut kafka = hero_unit("kafka", 100.0);
        kafka.stats.attack = 100.0;
        let mut e = enemy_unit("e", 30.0);
        e.actions = vec![idle()];
        let mut s = install_scene(
            vec![kafka],
            vec![vec![e]],
            &[build(
                "kafka",
                1005,
                Some(lc(LightConeId::PATIENCE_IS_ALL_YOU_NEED, rank)),
            )],
            TeamBuild::default(),
        );
        // 验证光锥已通过 ensure_base_speed 补齐 base_speed
        assert_eq!(s.mechanics.base_speed.get("kafka").copied(), Some(100.0));
        make_element_zero(&mut s, "e", Element::Thunder);
        replace_actions(
            &mut s,
            "kafka",
            vec![action(
                "hit",
                vec![Effect::AttackInstance {
                    effects: vec![damage(10.0, Target::AbilityTarget)],
                }],
            )],
        );
        s.max_actions = 3;
        let r3 = simulate(&s, 1).unwrap();
        let spd_id = lc_mod("kafka", LightConeId::PATIENCE_IS_ALL_YOU_NEED, "speed");
        let erode_id = lc_mod("kafka", LightConeId::PATIENCE_IS_ALL_YOU_NEED, "erode");
        assert_eq!(mod_stacks(&r3, "kafka", &spd_id), 3);
        close(state(&r3, "kafka").speed, 100.0 * (1.0 + 3.0 * spd_step));
        assert_eq!(mod_stacks(&r3, "e", &erode_id), 1);

        // 等待敌方自然回合结算游丝雷属性 DoT：
        // e(30) 在第 4 动 t=333.33 结算 DoT 并在 NormalTurnStartEnd 过期（3 击 30 + DoT）；
        // kafka 在第 5 动 t=374.1 补第 4 击并重新挂上游丝（4 击 40 + DoT）。
        let expected_dot = 100.0 * dot_ratio;
        let mut s_dot = s.clone();
        s_dot.allies.push(hero_unit("probe", 1.0));
        s_dot.max_actions = 4;
        let r4 = simulate(&s_dot, 1).unwrap();
        assert_eq!(mod_stacks(&r4, "e", &erode_id), 0);
        close(1_000_000.0 - state(&r4, "e").hp, 30.0 + expected_dot);
        s_dot.max_actions = 5;
        let r5 = simulate(&s_dot, 1).unwrap();
        let loss = 1_000_000.0 - state(&r5, "e").hp;
        assert_eq!(mod_stacks(&r5, "e", &erode_id), 1);
        close(loss, 40.0 + expected_dot);
        // 第 6 动为卡芙卡下一击前的观察或敌人 TurnEnd 已完成，直接用只打 1 次的独立场景验 1 回合过期：
        let mut s_exp = install_scene(
            vec![hero_unit("kafka", 100.0), hero_unit("probe", 1.0)],
            vec![vec![{
                let mut e2 = enemy_unit("e", 50.0);
                e2.actions = vec![idle()];
                e2
            }]],
            &[build(
                "kafka",
                1005,
                Some(lc(LightConeId::PATIENCE_IS_ALL_YOU_NEED, rank)),
            )],
            TeamBuild::default(),
        );
        make_element_zero(&mut s_exp, "e", Element::Thunder);
        replace_actions(
            &mut s_exp,
            "kafka",
            vec![action(
                "once",
                vec![Effect::AttackInstance {
                    effects: vec![damage(10.0, Target::AbilityTarget)],
                }],
            )],
        );
        // kafka(100) t=100 挂 erode；e(60) t=166.7 结算 erode 并结束回合（1 回合过期）；probe(55) t=181.8 在 kafka 第 2 动前观察。
        s_exp.allies[0].stats.speed = 100.0;
        s_exp.waves[0][0].stats.speed = 60.0;
        s_exp.allies[1].stats.speed = 55.0;
        s_exp.max_actions = 3;
        let r_exp = simulate(&s_exp, 1).unwrap();
        assert_eq!(mod_stacks(&r_exp, "e", &erode_id), 0);
        close(1_000_000.0 - state(&r_exp, "e").hp, 10.0 + expected_dot);

        // 验证重复命中不刷新/叠加游丝：通过记录 DebuffApplied 次数验证 2 次命中只触发 1 次施加。
        let mut s_once = install_scene(
            vec![hero_unit("kafka", 100.0)],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "kafka",
                1005,
                Some(lc(LightConeId::PATIENCE_IS_ALL_YOU_NEED, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(
            &mut s_once,
            "kafka",
            vec![action(
                "double_hit",
                vec![Effect::AttackInstance {
                    effects: vec![
                        damage(10.0, Target::AbilityTarget),
                        damage(10.0, Target::AbilityTarget),
                    ],
                }],
            )],
        );
        s_once.mechanics.triggers.push(Trigger {
            owner: "kafka".into(),
            event: BattleEvent::DebuffApplied,
            subject: None,
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::SetDynamicValue {
                key: "applied".into(),
                value: Expression::Add {
                    left: Box::new(Expression::VariableOrDefault {
                        key: "applied".into(),
                        default: 0.0,
                    }),
                    right: Box::new(num(1.0)),
                },
                target: Target::SelfUnit,
            }],
        });
        s_once.max_actions = 1;
        let r_once = simulate(&s_once, 1).unwrap();
        assert_eq!(
            state(&r_once, "kafka")
                .dynamic_values
                .get("applied")
                .copied(),
            Some(1.0)
        );
    }
}

#[test]
fn lies_dance_on_the_breeze_respects_170_speed_and_replaces_globally() {
    for (speed, expect_theft) in [(169.0, 0), (170.0, 1)] {
        let mut s = install_scene(
            vec![hero_unit("cipher", speed)],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "cipher",
                1406,
                Some(lc(LightConeId::LIES_DANCE_ON_THE_BREEZE, 1)),
            )],
            TeamBuild::default(),
        );
        replace_actions(
            &mut s,
            "cipher",
            vec![action(
                "hit",
                vec![Effect::AttackInstance {
                    effects: vec![damage(10.0, Target::AbilityTarget)],
                }],
            )],
        );
        s.max_actions = 1;
        let r = simulate(&s, 1).unwrap();
        assert_eq!(
            mod_stacks(
                &r,
                "e",
                &global_lc_mod(LightConeId::LIES_DANCE_ON_THE_BREEZE, "baffle")
            ),
            1
        );
        assert_eq!(
            mod_stacks(
                &r,
                "e",
                &global_lc_mod(LightConeId::LIES_DANCE_ON_THE_BREEZE, "theft")
            ),
            expect_theft
        );
    }

    let mut e = enemy_unit("e", 1.0);
    e.stats.defense = 1000.0;
    let mut s = install_scene(
        vec![hero_unit("c1", 180.0), hero_unit("c2", 175.0)],
        vec![vec![e]],
        &[
            build_no_traces(
                "c1",
                1005,
                Some(lc(LightConeId::LIES_DANCE_ON_THE_BREEZE, 1)),
            ),
            build_no_traces(
                "c2",
                1406,
                Some(lc(LightConeId::LIES_DANCE_ON_THE_BREEZE, 5)),
            ),
        ],
        TeamBuild::default(),
    );
    for id in ["c1", "c2"] {
        replace_actions(
            &mut s,
            id,
            vec![action(
                "hit",
                vec![Effect::AttackInstance {
                    effects: vec![damage(100.0, Target::AbilityTarget)],
                }],
            )],
        );
    }
    let baffle_id = global_lc_mod(LightConeId::LIES_DANCE_ON_THE_BREEZE, "baffle");
    let theft_id = global_lc_mod(LightConeId::LIES_DANCE_ON_THE_BREEZE, "theft");
    let def = |red: f64| 100.0 * (1000.0 / (1000.0 + 1000.0 * (1.0 - red)));

    s.max_actions = 2;
    let r2 = simulate(&s, 1).unwrap();
    assert_eq!(
        state(&r2, "e")
            .modifiers
            .iter()
            .filter(|m| m.id == baffle_id)
            .count(),
        1
    );
    assert_eq!(
        state(&r2, "e")
            .modifiers
            .iter()
            .filter(|m| m.id == theft_id)
            .count(),
        1
    );
    assert_eq!(mod_entry(&r2, "e", &baffle_id).unwrap().source, "c2");
    assert_eq!(mod_entry(&r2, "e", &theft_id).unwrap().source, "c2");
    close(1_000_000.0 - state(&r2, "e").hp, def(0.0) + def(0.24));

    s.max_actions = 3;
    let r3 = simulate(&s, 1).unwrap();
    assert_eq!(
        state(&r3, "e")
            .modifiers
            .iter()
            .filter(|m| m.id == baffle_id)
            .count(),
        1
    );
    assert_eq!(
        state(&r3, "e")
            .modifiers
            .iter()
            .filter(|m| m.id == theft_id)
            .count(),
        1
    );
    assert_eq!(mod_entry(&r3, "e", &baffle_id).unwrap().source, "c1");
    assert_eq!(mod_entry(&r3, "e", &theft_id).unwrap().source, "c1");
    close(
        1_000_000.0 - state(&r3, "e").hp,
        def(0.0) + def(0.24) + def(0.36),
    );
}

#[test]
fn permansor_terrae_signature_buffs_summon_allies_and_double_heals_lowest_hp() {
    for (rank, base_dmg, summon_dmg, team_heal, extra_heal) in
        [(1u8, 0.24, 0.12, 0.10, 0.10), (5, 0.48, 0.24, 0.20, 0.20)]
    {
        let mut pres = hero_unit("pres", 120.0);
        pres.initial_energy = 100.0;
        let mut with_summon = hero_unit("aglaea", 100.0);
        with_summon.initial_hp = 500.0;
        let mut plain = hero_unit("plain", 90.0);
        plain.initial_hp = 900.0;

        let mut s = install_scene(
            vec![pres, with_summon, plain],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "pres",
                1304,
                Some(lc(LightConeId::PERMANSOR_TERRAE_SIGNATURE, rank)),
            )],
            TeamBuild::default(),
        );
        s.allies[0].max_energy = 100.0;
        replace_actions(
            &mut s,
            "pres",
            vec![Action {
                id: "ult".into(),
                kind: ActionKind::Ultimate,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 100.0,
                energy_gain: 0.0,
                effects: vec![],
            }],
        );
        s.mechanics.traditional_summons.push(TraditionalSummon {
            id: "aglaea/pet".into(),
            owner: "aglaea".into(),
            speed: 1.0,
            action: Action {
                id: "tick".into(),
                kind: ActionKind::FollowUp,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 0.0,
                energy_gain: 0.0,
                effects: vec![],
            },
        });
        replace_actions(
            &mut s,
            "aglaea",
            vec![action("hit", vec![damage(100.0, Target::AbilityTarget)])],
        );
        replace_actions(
            &mut s,
            "plain",
            vec![action("hit", vec![damage(100.0, Target::AbilityTarget)])],
        );
        s.max_actions = 3;
        let r = run_manual(&s, 1, |_, point, legal, s| {
            if *point == DecisionPoint::Insert {
                legal
                    .iter()
                    .position(|op| s.allies[op.actor].id == "pres")
                    .map(|i| (i, None))
            } else {
                Some((0, None))
            }
        });
        let dmg_id = lc_mod("pres", LightConeId::PERMANSOR_TERRAE_SIGNATURE, "dmg");
        let sum_id = lc_mod(
            "pres",
            LightConeId::PERMANSOR_TERRAE_SIGNATURE,
            "summon_dmg",
        );
        assert_eq!(mod_stacks(&r, "aglaea", &dmg_id), 1);
        assert_eq!(mod_stacks(&r, "aglaea", &sum_id), 1);
        assert_eq!(mod_stacks(&r, "plain", &dmg_id), 1);
        assert_eq!(mod_stacks(&r, "plain", &sum_id), 0);
        close(
            state(&r, "aglaea").hp,
            500.0 + 100.0 * (team_heal + extra_heal),
        );
        close(state(&r, "plain").hp, 900.0 + 100.0 * team_heal);
        close(
            1_000_000.0 - state(&r, "e").hp,
            100.0 * (1.0 + base_dmg + summon_dmg) + 100.0 * (1.0 + base_dmg),
        );
    }
}

#[test]
fn a_grounded_ascent_triggers_on_single_ally_only_and_skips_aoe_and_blast() {
    let mut s = install_scene(
        vec![hero_unit("sunday", 120.0), hero_unit("aglaea", 10.0)],
        vec![vec![enemy_unit("e", 1.0)]],
        &[
            build_no_traces("sunday", 1313, Some(lc(LightConeId::A_GROUNDED_ASCENT, 1))),
            build("aglaea", 1402, None),
        ],
        TeamBuild::default(),
    );
    add_opening_err(&mut s, "sunday", 0.2);
    s.allies[0].initial_energy = 0.0;
    replace_actions(
        &mut s,
        "sunday",
        vec![Action {
            id: "single".into(),
            kind: ActionKind::Skill,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.0,
            energy_gain: 0.0,
            effects: vec![Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 1.0,
                target: Target::AbilityTarget,
            }],
        }],
    );
    s.mechanics
        .ally_target_actions
        .insert("sunday".into(), ["single".into()].into_iter().collect());
    s.mechanics.triggers.push(Trigger {
        owner: "aglaea".into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::SummonMemosprite {
            id: "aglaea/garmentmaker".into(),
        }],
    });
    s.mechanics.triggers.push(Trigger {
        owner: "sunday".into(),
        event: BattleEvent::ActionEnd,
        subject: Some("sunday".into()),
        action: Some("single".into()),
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![
            Effect::SetDynamicValue {
                key: "owner_dmg".into(),
                value: Expression::TargetAttribute {
                    target: Target::AbilityTarget,
                    stat: Attribute::DamageBonus,
                    read: Read::Total,
                },
                target: Target::SelfUnit,
            },
            Effect::SetDynamicValue {
                key: "sprite_dmg".into(),
                value: Expression::TargetAttribute {
                    target: Target::AbilityTargetMemosprite,
                    stat: Attribute::DamageBonus,
                    read: Read::Total,
                },
                target: Target::SelfUnit,
            },
        ],
    });
    s.ally_skill_points.initial = 2;
    s.max_actions = 3;
    let r = run_manual(&s, 1, |_, point, legal, s| {
        if *point == DecisionPoint::Insert {
            return None;
        }
        let idx = legal
            .iter()
            .position(|op| s.allies[op.actor].id == "sunday")
            .unwrap_or(0);
        Some((idx, Some("aglaea".into())))
    });
    let hymn_id = lc_mod("sunday", LightConeId::A_GROUNDED_ASCENT, "hymn");
    assert_eq!(mod_stacks(&r, "aglaea", &hymn_id), 2);
    assert_eq!(mod_stacks(&r, "aglaea/garmentmaker", &hymn_id), 2);
    close(state(&r, "sunday").dynamic_values["owner_dmg"], 0.30);
    close(state(&r, "sunday").dynamic_values["sprite_dmg"], 0.30);
    close(state(&r, "sunday").energy, 14.4);
    assert_eq!(r.ally_skill_points, 3);

    // 连续 4 次施放验证 3 层上限与 ExcludeFromInheritance（主人与衣匠同为 3 * 0.15 = 0.45，不双算）。
    s.max_actions = 5;
    let r_cap = run_manual(&s, 1, |_, point, legal, s| {
        if *point == DecisionPoint::Insert {
            return None;
        }
        let idx = legal
            .iter()
            .position(|op| s.allies[op.actor].id == "sunday")
            .unwrap_or(0);
        Some((idx, Some("aglaea".into())))
    });
    assert_eq!(mod_stacks(&r_cap, "aglaea", &hymn_id), 3);
    assert_eq!(mod_stacks(&r_cap, "aglaea/garmentmaker", &hymn_id), 3);
    close(state(&r_cap, "sunday").dynamic_values["owner_dmg"], 0.45);
    close(state(&r_cap, "sunday").dynamic_values["sprite_dmg"], 0.45);

    for (name, char_id, effects) in [
        (
            "aoe",
            1309,
            vec![Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 1.0,
                target: Target::AllAllies,
            }],
        ),
        (
            "blast",
            1403,
            vec![
                Effect::Heal {
                    scale: Scale::Attack,
                    ratio: 0.0,
                    flat: 1.0,
                    target: Target::AbilityTarget,
                },
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::AbilitySplash,
                        ..TargetSelection::new(TargetSide::Friendly)
                    },
                    effects: vec![Effect::Heal {
                        scale: Scale::Attack,
                        ratio: 0.0,
                        flat: 1.0,
                        target: Target::ContextTarget,
                    }],
                },
            ],
        ),
    ] {
        let mut neg = install_scene(
            vec![hero_unit("h", 120.0), hero_unit("a", 10.0)],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build_no_traces(
                "h",
                char_id,
                Some(lc(LightConeId::A_GROUNDED_ASCENT, 5)),
            )],
            TeamBuild::default(),
        );
        neg.allies[0].initial_energy = 0.0;
        replace_actions(
            &mut neg,
            "h",
            vec![Action {
                id: name.into(),
                kind: ActionKind::Skill,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 0.0,
                energy_gain: 0.0,
                effects,
            }],
        );
        neg.mechanics
            .ally_target_actions
            .insert("h".into(), [name.into()].into_iter().collect());
        neg.max_actions = 1;
        let rn = simulate(&neg, 1).unwrap();
        close(state(&rn, "h").energy, 0.0);
        assert_eq!(
            mod_stacks(
                &rn,
                "a",
                &lc_mod("h", LightConeId::A_GROUNDED_ASCENT, "hymn")
            ),
            0
        );
    }
}

#[test]
fn if_time_were_a_flower_energy_halo_memosprite_sync_and_death_cleanup() {
    for (rank, team_cd) in [(1u8, 0.48), (5, 0.96)] {
        let mut tribbie = hero_unit("tribbie", 100.0);
        tribbie.initial_energy = 0.0;
        tribbie.stats.crit_rate = 1.0;
        tribbie.stats.crit_damage = 0.5;
        let mut s = install_scene(
            vec![tribbie, hero_unit("aglaea", 90.0)],
            vec![vec![enemy_unit("e", 1.0)]],
            &[
                build_no_traces(
                    "tribbie",
                    1403,
                    Some(lc(LightConeId::IF_TIME_WERE_A_FLOWER, rank)),
                ),
                build("aglaea", 1402, None),
            ],
            TeamBuild::default(),
        );
        add_opening_err(&mut s, "tribbie", 0.2);
        s.allies[0].max_energy = 120.0;
        replace_actions(
            &mut s,
            "tribbie",
            vec![action(
                "fua",
                vec![Effect::AttackInstance {
                    effects: vec![Effect::ElementalDamage {
                        scale: Scale::Attack,
                        ratio: num(0.0),
                        flat: num(100.0),
                        element: battle_core::elements::DamageElement::Fixed {
                            element: Element::Quantum,
                        },
                        attack_type: AttackType::Insert,
                        can_crit: true,
                        target: Target::AbilityTarget,
                    }],
                }],
            )],
        );
        s.mechanics.triggers.push(Trigger {
            owner: "aglaea".into(),
            event: BattleEvent::ActionEnd,
            subject: Some("tribbie".into()),
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::SummonMemosprite {
                id: "aglaea/garmentmaker".into(),
            }],
        });
        make_element_zero(&mut s, "e", Element::Quantum);
        s.max_actions = 1;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, "tribbie").energy, 39.6);
        let halo_id = lc_mod(
            "tribbie",
            LightConeId::IF_TIME_WERE_A_FLOWER,
            "presage_team",
        );
        assert_eq!(mod_stacks(&r, "tribbie", &halo_id), 1);
        assert_eq!(mod_stacks(&r, "aglaea", &halo_id), 1);
        assert_eq!(mod_stacks(&r, "aglaea/garmentmaker", &halo_id), 1);
        close(
            1_000_000.0 - state(&r, "e").hp,
            100.0 * (1.0 + 0.5 + team_cd),
        );
    }

    let mut tribbie = hero_unit("tribbie", 100.0);
    tribbie.stats.max_hp = 100.0;
    tribbie.initial_hp = 100.0;
    tribbie.initial_energy = 0.0;
    let mut e = enemy_unit("e", 200.0);
    e.actions = vec![action("nuke", vec![damage(500.0, Target::AllEnemies)])];
    let mut s_die = install_scene(
        vec![tribbie, hero_unit("ally", 1.0)],
        vec![vec![e]],
        &[build(
            "tribbie",
            1403,
            Some(lc(LightConeId::IF_TIME_WERE_A_FLOWER, 5)),
        )],
        TeamBuild::default(),
    );
    let presage_id = lc_mod("tribbie", LightConeId::IF_TIME_WERE_A_FLOWER, "presage");
    let halo_id = lc_mod(
        "tribbie",
        LightConeId::IF_TIME_WERE_A_FLOWER,
        "presage_team",
    );
    s_die.max_actions = 1;
    let r_die = simulate(&s_die, 1).unwrap();
    assert!(!state(&r_die, "tribbie").alive);
    assert!(state(&r_die, "ally").alive);
    assert_eq!(mod_stacks(&r_die, "tribbie", &presage_id), 0);
    assert_eq!(mod_stacks(&r_die, "ally", &halo_id), 0);

    // 自身复活后不应出现 presage 残留而 presage_team 缺失的割裂状态。
    let mut s_rev = s_die;
    s_rev.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 0.0,
    });
    s_rev.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    let r_rev = simulate(&s_rev, 1).unwrap();
    assert!(state(&r_rev, "tribbie").alive);
    assert_eq!(mod_stacks(&r_rev, "tribbie", &presage_id), 0);
    assert_eq!(mod_stacks(&r_rev, "ally", &halo_id), 0);
}

#[test]
fn dance_dance_dance_advances_all_allies_by_16_and_24_percent() {
    for (rank, frac) in [(1u8, 0.16), (5, 0.24)] {
        let mut h = hero_unit("h", 100.0);
        h.initial_energy = 100.0;
        let mut s = install_scene(
            vec![h, hero_unit("ally", 90.0)],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "h",
                1309,
                Some(lc(LightConeId::DANCE_DANCE_DANCE, rank)),
            )],
            TeamBuild::default(),
        );
        s.allies[0].max_energy = 100.0;
        replace_actions(
            &mut s,
            "h",
            vec![Action {
                id: "ult".into(),
                kind: ActionKind::Ultimate,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 100.0,
                energy_gain: 0.0,
                effects: vec![],
            }],
        );
        // h 在 t=0 插入施放终结技后停止：ally 剩余距离从 10_000 直接缩短 10_000 * frac。
        s.max_actions = 1;
        let r = run_manual(&s, 1, |_, point, legal, s| {
            if *point == DecisionPoint::Insert {
                legal
                    .iter()
                    .position(|op| s.allies[op.actor].id == "h")
                    .map(|i| (i, None))
            } else {
                Some((0, None))
            }
        });
        let ally = state(&r, "ally");
        close(ally.remaining_distance, 10_000.0 * (1.0 - frac));
        close(
            ally.remaining_distance / ally.speed,
            (10_000.0 / 90.0) * (1.0 - frac),
        );
    }
}

#[test]
fn quid_pro_quo_skips_self_high_energy_and_zero_max_energy() {
    for (rank, base_energy) in [(1u8, 8.0), (5, 16.0)] {
        let mut healer = hero_unit("healer", 100.0);
        healer.initial_energy = 0.0;
        let mut high = hero_unit("high", 50.0);
        high.max_energy = 100.0;
        high.initial_energy = 50.0;
        let mut zero_cap = hero_unit("zero", 50.0);
        zero_cap.max_energy = 0.0;
        zero_cap.initial_energy = 0.0;
        let mut eligible = hero_unit("target", 50.0);
        eligible.max_energy = 100.0;
        eligible.initial_energy = 49.0;

        let mut s = install_scene(
            vec![healer, high, zero_cap, eligible],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "healer",
                1105,
                Some(lc(LightConeId::QUID_PRO_QUO, rank)),
            )],
            TeamBuild::default(),
        );
        add_opening_err(&mut s, "target", 0.25);
        replace_actions(&mut s, "healer", vec![idle()]);
        s.max_actions = 1;
        let r = simulate(&s, 99).unwrap();
        close(state(&r, "healer").energy, 0.0);
        close(state(&r, "high").energy, 50.0);
        close(state(&r, "zero").energy, 0.0);
        close(state(&r, "target").energy, 49.0 + base_energy * 1.25);
    }
}

#[test]
fn elation_cones_cover_single_target_party_count_aha_and_yao_guang_flat_energy() {
    let slow_moment = TeamBuild {
        moment: Some(AhaMoment {
            speed: 1.0,
            base_damage: 100.0,
            ..Default::default()
        }),
        ..Default::default()
    };

    // 24006 黑塔商店欢愉五星：验证单体友方战技/终结技精确欢愉度增量（S1 12% / S5 24%）、群体反例与 2 回合过期
    for (rank, expected_elation) in [(1u8, 0.12), (5, 0.24)] {
        let elation_id = lc_mod("sw", LightConeId::ELATION_HERTA_SHOP, "elation");
        let make_24006 = |char_id: u32, act: Action, ally_targeted: bool| {
            let sw = hero_unit("sw", 120.0);
            let mut s = install_scene(
                vec![sw, hero_unit("ally", 10.0), hero_unit("probe", 55.0)],
                vec![vec![enemy_unit("e", 1.0)]],
                &[build(
                    "sw",
                    char_id,
                    Some(lc(LightConeId::ELATION_HERTA_SHOP, rank)),
                )],
                slow_moment.clone(),
            );
            s.allies[0].max_energy = 100.0;
            s.allies[0].initial_energy = 100.0;
            let act_id = act.id.clone();
            replace_actions(
                &mut s,
                "sw",
                vec![
                    act,
                    action("basic", vec![damage(0.0, Target::AbilityTarget)]),
                ],
            );
            if ally_targeted {
                s.mechanics
                    .ally_target_actions
                    .insert("sw".into(), [act_id.clone()].into_iter().collect());
            }
            s.mechanics.triggers.push(Trigger {
                owner: "sw".into(),
                event: BattleEvent::ActionEnd,
                subject: Some("sw".into()),
                action: Some(act_id),
                uses: 1,
                expires_on: None,
                duration: 0,
                effects: vec![Effect::SetDynamicValue {
                    key: "ally_elation".into(),
                    value: Expression::TargetAttribute {
                        target: Target::AbilityTarget,
                        stat: Attribute::Elation,
                        read: Read::Total,
                    },
                    target: Target::SelfUnit,
                }],
            });
            s
        };

        let single_heal = |id: &str, kind: ActionKind| Action {
            id: id.into(),
            kind,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: if kind == ActionKind::Ultimate {
                100.0
            } else {
                0.0
            },
            energy_gain: 0.0,
            effects: vec![Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 1.0,
                target: Target::AbilityTarget,
            }],
        };

        let mut s_skill = make_24006(1506, single_heal("single", ActionKind::Skill), true);
        s_skill.max_actions = 1;
        let r_skill = run_manual(&s_skill, 1, |_, point, _, _| {
            if *point == DecisionPoint::Insert {
                return None;
            }
            Some((0, Some("ally".into())))
        });
        assert_eq!(mod_stacks(&r_skill, "ally", &elation_id), 1);
        close(
            state(&r_skill, "sw")
                .dynamic_values
                .get("ally_elation")
                .copied()
                .unwrap_or(-1.0),
            expected_elation,
        );

        // 2 回合过期验证（TickUnit::Owner 跟随受增益者 ally 回合结束计时）：
        // sw(120)@83.3 施放 single；ally(100)@100.0 第 1 回合结束仍剩 1 层；
        // sw(120)@166.7 施放 basic；ally(100)@200.0 第 2 回合结束过期；probe(45)@222.2 观察到 0 层。
        let mut s_exp = s_skill.clone();
        s_exp.allies[1].stats.speed = 100.0;
        s_exp.allies[2].stats.speed = 45.0;
        let run_exp = |max_actions: u32| {
            let mut sc = s_exp.clone();
            sc.max_actions = max_actions;
            let mut used_skill = false;
            run_manual(&sc, 1, |_, point, legal, s| {
                if *point == DecisionPoint::Insert {
                    return None;
                }
                if !used_skill {
                    if let Some(i) = legal
                        .iter()
                        .position(|op| s.allies[op.actor].actions[op.action].id == "single")
                    {
                        used_skill = true;
                        return Some((i, Some("ally".into())));
                    }
                }
                let idx = legal
                    .iter()
                    .position(|op| s.allies[op.actor].actions[op.action].id == "basic")
                    .unwrap_or(0);
                Some((idx, None))
            })
        };
        assert_eq!(mod_stacks(&run_exp(3), "ally", &elation_id), 1);
        assert_eq!(mod_stacks(&run_exp(5), "ally", &elation_id), 0);

        // 终结技单体友方触发验证（1502 使用常规能量终结技）
        let mut s_ult = make_24006(1502, single_heal("single_ult", ActionKind::Ultimate), true);
        s_ult.max_actions = 1;
        let r_ult = run_manual(&s_ult, 1, |_, point, legal, s| {
            if *point == DecisionPoint::Insert {
                legal
                    .iter()
                    .position(|op| s.allies[op.actor].actions[op.action].id == "single_ult")
                    .map(|i| (i, Some("ally".into())))
            } else {
                Some((0, None))
            }
        });
        assert_eq!(mod_stacks(&r_ult, "ally", &elation_id), 1);
        close(
            state(&r_ult, "sw")
                .dynamic_values
                .get("ally_elation")
                .copied()
                .unwrap_or(-1.0),
            expected_elation,
        );

        // 群体友方反例：不满足 SingleAllyTarget，不挂载欢愉度增益
        let mut s_aoe = make_24006(
            1506,
            Action {
                id: "aoe".into(),
                kind: ActionKind::Skill,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 0.0,
                energy_gain: 0.0,
                effects: vec![Effect::Heal {
                    scale: Scale::Attack,
                    ratio: 0.0,
                    flat: 1.0,
                    target: Target::AllAllies,
                }],
            },
            true,
        );
        s_aoe.max_actions = 1;
        let r_aoe = run_manual(&s_aoe, 1, |_, point, _, _| {
            if *point == DecisionPoint::Insert {
                return None;
            }
            Some((0, Some("ally".into())))
        });
        assert_eq!(mod_stacks(&r_aoe, "sw", &elation_id), 0);
        assert_eq!(mod_stacks(&r_aoe, "ally", &elation_id), 0);
    }

    // 22009 欢愉活动四星：2 名欢愉（8009+1511 阿哈），S1: 2*0.06+0.12=0.24；S5: 2*0.10+0.20=0.40
    for (rank, expected_cd) in [(1u8, 0.24), (5, 0.40)] {
        let mut tb = hero_unit("tb", 120.0);
        tb.stats.crit_rate = 1.0;
        tb.stats.crit_damage = 0.5;
        let mut s = install_scene(
            vec![tb, hero_unit("aha", 1.0)],
            vec![vec![enemy_unit("e", 1.0)]],
            &[
                build_no_traces("tb", 8009, Some(lc(LightConeId::ELATION_EVENT, rank))),
                build_no_traces("aha", 1511, None),
            ],
            elation_team(),
        );
        replace_actions(
            &mut s,
            "tb",
            vec![action(
                "hit",
                vec![Effect::Damage {
                    scale: Scale::Attack,
                    ratio: 1.0,
                    flat: 0.0,
                    hits: 1,
                    can_crit: true,
                    target: Target::AbilityTarget,
                }],
            )],
        );
        s.max_actions = 1;
        let r = simulate(&s, 1).unwrap();
        close(
            1_000_000.0 - state(&r, "e").hp,
            100.0 * (1.0 + 0.5 + expected_cd),
        );
    }

    // 22009 阵亡撤销与自身复活重新挂载
    let cd_id = lc_mod("tb", LightConeId::ELATION_EVENT, "cd");
    let mut tb_die = hero_unit("tb", 100.0);
    tb_die.stats.max_hp = 100.0;
    tb_die.initial_hp = 100.0;
    let mut e_nuke = enemy_unit("e", 200.0);
    e_nuke.actions = vec![action("nuke", vec![damage(500.0, Target::AllEnemies)])];
    let mut s_22009_die = install_scene(
        vec![tb_die, hero_unit("aha", 1.0)],
        vec![vec![e_nuke]],
        &[
            build_no_traces("tb", 8009, Some(lc(LightConeId::ELATION_EVENT, 5))),
            build_no_traces("aha", 1511, None),
        ],
        elation_team(),
    );
    s_22009_die.max_actions = 1;
    let r_22009_die = simulate(&s_22009_die, 1).unwrap();
    assert!(!state(&r_22009_die, "tb").alive);
    assert_eq!(mod_stacks(&r_22009_die, "tb", &cd_id), 0);

    let mut s_22009_rev = s_22009_die;
    s_22009_rev.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 0.0,
    });
    s_22009_rev.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    let r_22009_rev = simulate(&s_22009_rev, 1).unwrap();
    assert!(state(&r_22009_rev, "tb").alive);
    assert_eq!(mod_stacks(&r_22009_rev, "tb", &cd_id), 1);

    // 23054 爻光专武：开场与第二波均为固定 15 能量（不受 ERR 缩放），验证 aura 充能效率与 CR/CD 数值
    for (rank, cr, cd, err_bonus) in [(1u8, 0.10, 0.30, 0.12), (5, 0.14, 0.60, 0.20)] {
        let mut yg = hero_unit("yg", 120.0);
        yg.initial_energy = 0.0;
        let mut w1 = enemy_unit("w1", 1.0);
        w1.stats.max_hp = 50.0;
        w1.initial_hp = 50.0;
        let mut s = install_scene(
            vec![yg, hero_unit("ally", 10.0)],
            vec![vec![w1], vec![enemy_unit("w2", 1.0)]],
            &[build_no_traces(
                "yg",
                1502,
                Some(lc(LightConeId::YAO_GUANG_SIGNATURE, rank)),
            )],
            elation_team(),
        );
        add_opening_err(&mut s, "yg", 0.5);
        replace_actions(
            &mut s,
            "yg",
            vec![action("kill", vec![damage(100.0, Target::AbilityTarget)])],
        );
        s.max_actions = 1;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, "yg").energy, 30.0);
        let crit_id = lc_mod("yg", LightConeId::YAO_GUANG_SIGNATURE, "team_crit");
        assert_eq!(mod_stacks(&r, "yg", &crit_id), 1);
        assert_eq!(mod_stacks(&r, "ally", &crit_id), 1);

        // 由非欢愉队友出手（banger == 0），隔离验证 team_crit 提供的全队 CR/CD，并验证 aura 提供 err_bonus。
        let mut yg_err = hero_unit("yg", 10.0);
        yg_err.initial_energy = 0.0;
        let mut ally_hit = hero_unit("ally", 120.0);
        ally_hit.stats.crit_rate = 1.0 - cr;
        ally_hit.stats.crit_damage = 0.5;
        ally_hit.actions = vec![action(
            "hit",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.0,
                flat: 0.0,
                hits: 1,
                can_crit: true,
                target: Target::AbilityTarget,
            }],
        )];
        let mut sh = install_scene(
            vec![yg_err, ally_hit],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build_no_traces(
                "yg",
                1502,
                Some(lc(LightConeId::YAO_GUANG_SIGNATURE, rank)),
            )],
            elation_team(),
        );
        sh.mechanics.triggers.push(Trigger {
            owner: "yg".into(),
            event: BattleEvent::ActionEnd,
            subject: Some("ally".into()),
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::RegenerateEnergy {
                amount: num(10.0),
                target: Target::SelfUnit,
            }],
        });
        sh.max_actions = 1;
        let rh = simulate(&sh, 3).unwrap();
        close(1_000_000.0 - state(&rh, "e").hp, 100.0 * (1.0 + 0.5 + cd));
        close(state(&rh, "yg").energy, 15.0 + 10.0 * (1.0 + err_bonus));
    }

    // 23054 MemospriteEnter 同步验证：衣匠仅继承一次 team_crit 暴伤（ExcludeFromInheritance）。
    let aura_id = lc_mod("yg", LightConeId::YAO_GUANG_SIGNATURE, "aura");
    let crit_id = lc_mod("yg", LightConeId::YAO_GUANG_SIGNATURE, "team_crit");
    let mut s_memo = install_scene(
        vec![hero_unit("yg", 120.0), hero_unit("aglaea", 10.0)],
        vec![vec![enemy_unit("e", 1.0)]],
        &[
            build_no_traces("yg", 1502, Some(lc(LightConeId::YAO_GUANG_SIGNATURE, 5))),
            build_no_traces("aglaea", 1402, None),
        ],
        slow_moment.clone(),
    );
    replace_actions(&mut s_memo, "yg", vec![idle()]);
    s_memo.mechanics.triggers.push(Trigger {
        owner: "aglaea".into(),
        event: BattleEvent::ActionEnd,
        subject: Some("yg".into()),
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::SummonMemosprite {
            id: "aglaea/garmentmaker".into(),
        }],
    });
    s_memo.mechanics.triggers.push(Trigger {
        owner: "aglaea".into(),
        event: BattleEvent::MemospriteEnter,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![
            Effect::SetDynamicValue {
                key: "owner_cd".into(),
                value: Expression::TargetAttribute {
                    target: Target::SelfUnit,
                    stat: Attribute::CritDamage,
                    read: Read::Total,
                },
                target: Target::SelfUnit,
            },
            Effect::SetDynamicValue {
                key: "sprite_cd".into(),
                value: Expression::TargetAttribute {
                    target: Target::OwnedMemosprite,
                    stat: Attribute::CritDamage,
                    read: Read::Total,
                },
                target: Target::SelfUnit,
            },
        ],
    });
    s_memo.max_actions = 1;
    let r_memo = simulate(&s_memo, 1).unwrap();
    assert_eq!(mod_stacks(&r_memo, "aglaea", &crit_id), 1);
    assert_eq!(mod_stacks(&r_memo, "aglaea/garmentmaker", &crit_id), 1);
    close(state(&r_memo, "aglaea").dynamic_values["owner_cd"], 1.10);
    close(state(&r_memo, "aglaea").dynamic_values["sprite_cd"], 1.10);

    // 23054 真实爻光（1502）终结技刷新：3 回合过期后施放真实终结技，应重新挂上 aura 与 team_crit
    let mut yg_real = hero_unit("yg", 120.0);
    yg_real.initial_energy = 0.0;
    let mut s_real = install_scene(
        vec![yg_real, hero_unit("ally", 35.0)],
        vec![vec![enemy_unit("e", 1.0)]],
        &[build_no_traces(
            "yg",
            1502,
            Some(lc(LightConeId::YAO_GUANG_SIGNATURE, 5)),
        )],
        slow_moment,
    );
    // 第 3 回合 TurnEnd 之后才补充能量，确保先验证自然过期再触发真实终结技刷新。
    s_real.mechanics.triggers.push(Trigger {
        owner: "yg".into(),
        event: BattleEvent::TurnEnd,
        subject: Some("yg".into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![
            Effect::SetDynamicValue {
                key: "turns".into(),
                value: Expression::Add {
                    left: Box::new(Expression::VariableOrDefault {
                        key: "turns".into(),
                        default: 0.0,
                    }),
                    right: Box::new(num(1.0)),
                },
                target: Target::SelfUnit,
            },
            Effect::Conditional {
                condition: Condition::Compare {
                    left: Expression::VariableOrDefault {
                        key: "turns".into(),
                        default: 0.0,
                    },
                    comparison: Comparison::Equal,
                    right: num(3.0),
                },
                then_effects: vec![Effect::DynamicEnergy {
                    amount: num(180.0),
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            },
        ],
    });
    s_real.max_actions = 4;
    let r_exp = run_manual(&s_real, 1, |_, point, legal, s| {
        if *point == DecisionPoint::Insert {
            return None;
        }
        let idx = legal
            .iter()
            .position(|op| s.allies[op.actor].actions[op.action].kind == ActionKind::Basic)
            .unwrap_or(0);
        Some((idx, None))
    });
    assert_eq!(mod_stacks(&r_exp, "yg", &aura_id), 0);
    assert_eq!(mod_stacks(&r_exp, "ally", &crit_id), 0);

    let r_ref = run_manual(&s_real, 1, |_, point, legal, s| {
        if *point == DecisionPoint::Insert {
            legal
                .iter()
                .position(|op| {
                    s.allies[op.actor].id == "yg"
                        && s.allies[op.actor].actions[op.action].kind == ActionKind::Ultimate
                })
                .map(|i| (i, None))
        } else {
            let idx = legal
                .iter()
                .position(|op| s.allies[op.actor].actions[op.action].kind == ActionKind::Basic)
                .unwrap_or(0);
            Some((idx, None))
        }
    });
    assert_eq!(mod_stacks(&r_ref, "yg", &aura_id), 1);
    assert_eq!(mod_stacks(&r_ref, "yg", &crit_id), 1);
    assert_eq!(mod_stacks(&r_ref, "ally", &crit_id), 1);

    // 阵亡撤销 23054 自身 aura 与全队双暴光环；自身复活后无割裂残留。
    let mut yg_die = hero_unit("yg", 100.0);
    yg_die.stats.max_hp = 100.0;
    yg_die.initial_hp = 100.0;
    yg_die.initial_energy = 0.0;
    let mut e = enemy_unit("e", 200.0);
    e.actions = vec![action("nuke", vec![damage(500.0, Target::AllEnemies)])];
    let mut s_die = install_scene(
        vec![yg_die, hero_unit("ally", 1.0)],
        vec![vec![e]],
        &[build(
            "yg",
            1502,
            Some(lc(LightConeId::YAO_GUANG_SIGNATURE, 5)),
        )],
        elation_team(),
    );
    s_die.max_actions = 1;
    let r_die = simulate(&s_die, 1).unwrap();
    assert!(!state(&r_die, "yg").alive);
    assert!(state(&r_die, "ally").alive);
    assert_eq!(mod_stacks(&r_die, "yg", &aura_id), 0);
    assert_eq!(mod_stacks(&r_die, "ally", &crit_id), 0);

    let mut s_rev = s_die;
    s_rev.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 0.0,
    });
    s_rev.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    let r_rev = simulate(&s_rev, 1).unwrap();
    assert!(state(&r_rev, "yg").alive);
    assert_eq!(mod_stacks(&r_rev, "yg", &aura_id), 0);
    assert_eq!(mod_stacks(&r_rev, "ally", &crit_id), 0);
}
