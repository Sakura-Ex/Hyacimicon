//! 毁灭（6 件）、智识（23028）、记忆（23036）与巡猎（23056）光锥回归测试。

use super::*;

#[test]
fn something_irreplaceable_heals_and_expires_after_own_turn_flag() {
    for (rank, heal_atk, dmg_bonus) in [(1u8, 0.08, 0.24), (3, 0.10, 0.32), (5, 0.12, 0.40)] {
        let mut p = hero_unit("p", 100.0);
        p.initial_hp = 500.0;
        p.stats.attack = 100.0;
        p.stats.defense = 0.0;
        let mut e = enemy_unit("e", 150.0);
        e.stats.attack = 10.0;
        e.actions = vec![action("bonk", vec![damage(10.0, Target::AbilityTarget)])];
        let mut s = install_scene(
            vec![p],
            vec![vec![e]],
            &[build(
                "p",
                1213,
                Some(lc(LightConeId::SOMETHING_IRREPLACEABLE, rank)),
            )],
            TeamBuild::default(),
        );
        let dmg_id = lc_mod("p", LightConeId::SOMETHING_IRREPLACEABLE, "dmg");
        s.max_actions = 1;
        let r_after_hit = simulate(&s, 1).unwrap();
        close(state(&r_after_hit, "p").hp, 490.0 + 100.0 * heal_atk);
        assert_eq!(mod_stacks(&r_after_hit, "p", &dmg_id), 1);

        s.max_actions = 2;
        replace_actions(
            &mut s,
            "p",
            vec![action("basic", vec![damage(100.0, Target::AbilityTarget)])],
        );
        s.mechanics.register_trigger_at(
            10,
            Trigger {
                owner: "p".into(),
                event: BattleEvent::TurnEnd,
                subject: Some("p".into()),
                action: None,
                uses: 1,
                expires_on: None,
                duration: 0,
                effects: vec![Effect::Conditional {
                    condition: Condition::HasModifier {
                        id: dmg_id.clone(),
                        target: Target::SelfUnit,
                    },
                    then_effects: vec![Effect::SetDynamicValue {
                        key: "dmg_after_turn_end".into(),
                        value: num(1.0),
                        target: Target::SelfUnit,
                    }],
                    else_effects: vec![Effect::SetDynamicValue {
                        key: "dmg_after_turn_end".into(),
                        value: num(0.0),
                        target: Target::SelfUnit,
                    }],
                }],
            },
        );
        // 第 3 次动作使第 2 回合的 TurnEnd 完整收尾（敌方速度 101 保证我方回合结束后才轮到敌方第 2 动）
        s.waves[0][0].stats.speed = 101.0;
        s.max_actions = 3;
        let r_after_own_turn = simulate(&s, 1).unwrap();
        close(
            1_000_000.0 - state(&r_after_own_turn, "e").hp,
            100.0 * (1.0 + dmg_bonus),
        );
        assert_eq!(
            state(&r_after_own_turn, "p")
                .dynamic_values
                .get("dmg_after_turn_end")
                .copied(),
            Some(0.0)
        );

        // 反例验证：己方回合内击杀敌人挂上 dmg (flag=0)，在本回合 TurnEnd 不应被移除。
        let mut p_kill = hero_unit("p", 100.0);
        p_kill.initial_hp = 500.0;
        p_kill.stats.attack = 100.0;
        let mut weak = enemy_unit("e1", 1.0);
        weak.stats.max_hp = 50.0;
        weak.initial_hp = 50.0;
        let mut s_kill = install_scene(
            vec![p_kill],
            vec![vec![weak, enemy_unit("e2", 1.0)]],
            &[build(
                "p",
                1213,
                Some(lc(LightConeId::SOMETHING_IRREPLACEABLE, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(
            &mut s_kill,
            "p",
            vec![action("kill", vec![damage(100.0, Target::AbilityTarget)])],
        );
        s_kill.max_actions = 1;
        let r_kill = simulate(&s_kill, 1).unwrap();
        close(state(&r_kill, "p").hp, 500.0 + 100.0 * heal_atk);
        assert_eq!(mod_stacks(&r_kill, "p", &dmg_id), 1);
    }
}

#[test]
fn brighter_than_the_sun_stacks_on_basic_up_to_two_and_scales_atk_err() {
    for (rank, atk_ratio, err_bonus) in [(1u8, 0.18, 0.06), (5, 0.30, 0.10)] {
        let mut p = hero_unit("p", 100.0);
        p.stats.attack = 100.0;
        p.initial_energy = 0.0;
        let mut s = install_scene(
            vec![p],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build_no_traces(
                "p",
                1213,
                Some(lc(LightConeId::BRIGHTER_THAN_THE_SUN, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(
            &mut s,
            "p",
            vec![action(
                "basic",
                vec![Effect::RegenerateEnergy {
                    amount: num(10.0),
                    target: Target::SelfUnit,
                }],
            )],
        );
        let call_id = lc_mod("p", LightConeId::BRIGHTER_THAN_THE_SUN, "call");
        s.max_actions = 1;
        let r1 = simulate(&s, 1).unwrap();
        assert_eq!(mod_stacks(&r1, "p", &call_id), 1);
        close(state(&r1, "p").energy, 10.0 * (1.0 + err_bonus));

        s.max_actions = 3;
        let r3 = simulate(&s, 1).unwrap();
        assert_eq!(mod_stacks(&r3, "p", &call_id), 2);
        replace_actions(
            &mut s,
            "p",
            vec![action(
                "basic",
                vec![Effect::Damage {
                    scale: Scale::Attack,
                    ratio: 1.0,
                    flat: 0.0,
                    hits: 1,
                    can_crit: false,
                    target: Target::AbilityTarget,
                }],
            )],
        );
        s.max_actions = 2;
        let rd = simulate(&s, 1).unwrap();
        close(
            1_000_000.0 - state(&rd, "e").hp,
            100.0 * (1.0 + atk_ratio) + 100.0 * (1.0 + 2.0 * atk_ratio),
        );
    }
}

#[test]
fn flame_of_blood_checks_500_hp_threshold_floor_1_and_cleans_up_on_action_end() {
    for (rank, cost_ratio, base_dmg, extra_dmg) in [(1u8, 0.06, 0.30, 0.30), (5, 0.08, 0.50, 0.50)]
    {
        let skill_action = vec![Action {
            id: "skill".into(),
            kind: ActionKind::Skill,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.0,
            energy_gain: 0.0,
            effects: vec![damage(100.0, Target::AbilityTarget)],
        }];
        let base_id = lc_mod("p", LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH, "base");
        let extra_id = lc_mod("p", LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH, "extra");

        // 用例 A：MaxHP 5000 -> 耗血 300/400 (<= 500)，仅享 base_dmg
        let mut p_low = hero_unit("p", 100.0);
        p_low.stats.max_hp = 5000.0;
        p_low.initial_hp = 5000.0;
        let mut s_low = install_scene(
            vec![p_low],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "p",
                1205,
                Some(lc(LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(&mut s_low, "p", skill_action.clone());
        s_low.max_actions = 1;
        let r_low = simulate(&s_low, 1).unwrap();
        close(state(&r_low, "p").hp, 5000.0 * (1.0 - cost_ratio));
        close(
            1_000_000.0 - state(&r_low, "e").hp,
            100.0 * (1.0 + base_dmg),
        );
        assert_eq!(mod_stacks(&r_low, "p", &base_id), 0);
        assert_eq!(mod_stacks(&r_low, "p", &extra_id), 0);

        // 用例 B：MaxHP 10000 -> 耗血 600/800 (> 500)，同时享 base_dmg + extra_dmg
        let mut p_hi = hero_unit("p", 100.0);
        p_hi.stats.max_hp = 10_000.0;
        p_hi.initial_hp = 10_000.0;
        let mut s_hi = install_scene(
            vec![p_hi],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "p",
                1205,
                Some(lc(LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(&mut s_hi, "p", skill_action.clone());
        s_hi.max_actions = 1;
        let r_hi = simulate(&s_hi, 1).unwrap();
        close(state(&r_hi, "p").hp, 10_000.0 * (1.0 - cost_ratio));
        close(
            1_000_000.0 - state(&r_hi, "e").hp,
            100.0 * (1.0 + base_dmg + extra_dmg),
        );
        assert_eq!(mod_stacks(&r_hi, "p", &base_id), 0);
        assert_eq!(mod_stacks(&r_hi, "p", &extra_id), 0);

        // 用例 C：当前生命为 1 点时耗血保底为 1，不会自杀且不触发 >500 额外增伤
        let mut p_one = hero_unit("p", 100.0);
        p_one.stats.max_hp = 10_000.0;
        p_one.initial_hp = 1.0;
        let mut s_one = install_scene(
            vec![p_one],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "p",
                1205,
                Some(lc(LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(&mut s_one, "p", skill_action);
        s_one.max_actions = 1;
        let r_one = simulate(&s_one, 1).unwrap();
        close(state(&r_one, "p").hp, 1.0);
        close(
            1_000_000.0 - state(&r_one, "e").hp,
            100.0 * (1.0 + base_dmg),
        );

        // 用例 D：回归 BLOCKING #1——光锥耗血 <=500（300/400），但技能自身随后耗血 1000 (>500)，不得误触发 extra
        let mut p_self = hero_unit("p", 100.0);
        p_self.stats.max_hp = 5000.0;
        p_self.initial_hp = 5000.0;
        let mut s_self = install_scene(
            vec![p_self],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "p",
                1205,
                Some(lc(LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(
            &mut s_self,
            "p",
            vec![Action {
                id: "self_cost_skill".into(),
                kind: ActionKind::Skill,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 0.0,
                energy_gain: 0.0,
                effects: vec![
                    Effect::ConsumeHp {
                        cost: HpCost::Amount { value: num(1000.0) },
                        minimum_hp: 1.0,
                        target: Target::SelfUnit,
                    },
                    damage(100.0, Target::AbilityTarget),
                ],
            }],
        );
        s_self.max_actions = 1;
        let r_self = simulate(&s_self, 1).unwrap();
        close(state(&r_self, "p").hp, 5000.0 * (1.0 - cost_ratio) - 1000.0);
        close(
            1_000_000.0 - state(&r_self, "e").hp,
            100.0 * (1.0 + base_dmg),
        );
        assert_eq!(mod_stacks(&r_self, "p", &base_id), 0);
        assert_eq!(mod_stacks(&r_self, "p", &extra_id), 0);
    }
}

#[test]
fn thus_burns_the_dawn_def_ignore_ult_timing_and_phainon_inheritance() {
    for (rank, def_ign, sun_dmg) in [(1u8, 0.18, 0.60), (5, 0.36, 1.32)] {
        let mut p = hero_unit("p", 100.0);
        p.initial_energy = 100.0;
        let mut e = enemy_unit("e", 1.0);
        e.stats.defense = 1000.0;
        let mut s = install_scene(
            vec![p],
            vec![vec![e]],
            &[build(
                "p",
                1213,
                Some(lc(LightConeId::THUS_BURNS_THE_DAWN, rank)),
            )],
            TeamBuild::default(),
        );
        s.allies[0].max_energy = 100.0;
        replace_actions(
            &mut s,
            "p",
            vec![
                Action {
                    id: "ult".into(),
                    kind: ActionKind::Ultimate,
                    sp_cost: 0,
                    sp_gain: 0,
                    energy_cost: 100.0,
                    energy_gain: 0.0,
                    effects: vec![damage(100.0, Target::AbilityTarget)],
                },
                action("fua", vec![damage(100.0, Target::AbilityTarget)]),
            ],
        );
        s.mechanics.triggers.push(Trigger {
            owner: "p".into(),
            event: BattleEvent::ActionEnd,
            subject: Some("p".into()),
            action: Some("ult".into()),
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("fua".into()),
                target: Target::SelfUnit,
            }],
        });
        s.max_actions = 2;
        let r = simulate(&s, 1).unwrap();
        let def_mult = 1000.0 / (1000.0 + 1000.0 * (1.0 - def_ign));
        let ult_loss = 100.0 * def_mult;
        let fua_loss = 100.0 * (1.0 + sun_dmg) * def_mult;
        close(1_000_000.0 - state(&r, "e").hp, ult_loss + fua_loss);
        assert_eq!(
            mod_stacks(
                &r,
                "p",
                &lc_mod("p", LightConeId::THUS_BURNS_THE_DAWN, "blazing_sun")
            ),
            1
        );

        // 白厄（1408）变身卡厄斯兰那：BeforeSkillUse 挂上的 blazing_sun 与 def_ignore 均被变身实体继承。
        let mut ph = hero_unit("p", 100.0);
        ph.stats.attack = 100.0;
        ph.initial_energy = 12.0;
        let team = TeamBuild::default();
        let mut sp = install_scene(
            vec![ph],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "p",
                1408,
                Some(lc(LightConeId::THUS_BURNS_THE_DAWN, rank)),
            )],
            team,
        );
        sp.mechanics
            .natural_weaknesses
            .insert("e".into(), vec![Element::Physical]);
        sp.max_actions = 2;
        let rp = run_manual(&sp, 42, |_, point, legal, _| {
            if *point == DecisionPoint::Insert {
                legal.iter().position(|op| op.actor == 0).map(|i| (i, None))
            } else {
                Some((0, None))
            }
        });
        let khaslana = rp
            .units
            .iter()
            .find(|u| u.id == "p/khaslana")
            .expect("khaslana entity should exist");
        assert!(khaslana
            .modifiers
            .iter()
            .any(|m| m.id == lc_mod("p", LightConeId::THUS_BURNS_THE_DAWN, "def_ignore")));
        assert!(khaslana
            .modifiers
            .iter()
            .any(|m| m.id == lc_mod("p", LightConeId::THUS_BURNS_THE_DAWN, "blazing_sun")));
    }
}

#[test]
fn on_the_fall_of_an_aeon_and_indelible_promise_scale_s1_to_s5() {
    // 24000 记一位星神的陨落
    for (rank, atk_step, break_dmg) in [(1u8, 0.08, 0.12), (5, 0.16, 0.24)] {
        let mut p = hero_unit("p", 100.0);
        p.stats.attack = 100.0;
        let mut s = install_scene(
            vec![p],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "p",
                1213,
                Some(lc(LightConeId::ON_THE_FALL_OF_AN_AEON, rank)),
            )],
            TeamBuild::default(),
        );
        set_toughness(&mut s, "e", 10.0);
        make_element_zero(&mut s, "e", Element::Physical);
        // 第 1 次攻击完成削韧并触发击破伤害与 dmg 状态；第 2 次攻击同时吃到 2 层攻击力与 break_dmg 增伤。
        replace_actions(
            &mut s,
            "p",
            vec![action(
                "hit",
                vec![Effect::AttackInstance {
                    effects: vec![
                        Effect::Damage {
                            scale: Scale::Attack,
                            ratio: 1.0,
                            flat: 0.0,
                            hits: 1,
                            can_crit: false,
                            target: Target::AbilityTarget,
                        },
                        Effect::ElementalToughness {
                            amount: 10.0,
                            element: Element::Physical,
                            ignore_weakness: 1.0,
                            efficiency: 0.0,
                            super_break: None,
                            break_damage: BreakDamage {
                                level_multiplier: 10.0,
                                break_effect: 0.0,
                                stance_unit: 10.0,
                            },
                            target: Target::AbilityTarget,
                        },
                    ],
                }],
            )],
        );
        s.max_actions = 1;
        let r1 = simulate(&s, 1).unwrap();
        assert_eq!(
            mod_stacks(
                &r1,
                "p",
                &lc_mod("p", LightConeId::ON_THE_FALL_OF_AN_AEON, "atk")
            ),
            1
        );
        assert_eq!(
            mod_stacks(
                &r1,
                "p",
                &lc_mod("p", LightConeId::ON_THE_FALL_OF_AN_AEON, "dmg")
            ),
            1
        );
        // 核验第 2 次攻击相对第 1 次击破后的精准伤害差值：100*(1+2*atk_step)*(1+break_dmg)
        s.max_actions = 2;
        let r2 = simulate(&s, 1).unwrap();
        let hit2 = (1_000_000.0 - state(&r2, "e").hp) - (1_000_000.0 - state(&r1, "e").hp);
        close(hit2, 100.0 * (1.0 + 2.0 * atk_step) * (1.0 + break_dmg));

        // 叠满 4 层验证上限及数值
        s.max_actions = 5;
        let r5 = simulate(&s, 1).unwrap();
        assert_eq!(
            mod_stacks(
                &r5,
                "p",
                &lc_mod("p", LightConeId::ON_THE_FALL_OF_AN_AEON, "atk")
            ),
            4
        );
    }

    // 21042 铭记于心的约定：终结技前挂 2 回合暴击率（S1 15% / S5 30%），用 100% 暴击门槛断言
    for (rank, expected_cr) in [(1u8, 0.15), (5, 0.30)] {
        let mut p = hero_unit("p", 100.0);
        p.stats.crit_rate = 1.0 - expected_cr;
        p.stats.crit_damage = 1.0;
        p.initial_energy = 100.0;
        let mut s = install_scene(
            vec![p],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build(
                "p",
                1213,
                Some(lc(LightConeId::INDELIBLE_PROMISE, rank)),
            )],
            TeamBuild::default(),
        );
        s.allies[0].max_energy = 100.0;
        replace_actions(
            &mut s,
            "p",
            vec![Action {
                id: "ult".into(),
                kind: ActionKind::Ultimate,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 100.0,
                energy_gain: 0.0,
                effects: vec![Effect::Damage {
                    scale: Scale::Attack,
                    ratio: 1.0,
                    flat: 0.0,
                    hits: 1,
                    can_crit: true,
                    target: Target::AbilityTarget,
                }],
            }],
        );
        s.max_actions = 1;
        let r = simulate(&s, 7).unwrap();
        assert_eq!(
            mod_stacks(&r, "p", &lc_mod("p", LightConeId::INDELIBLE_PROMISE, "cr")),
            1
        );
        close(1_000_000.0 - state(&r, "e").hp, 200.0);
    }
}

#[test]
fn yet_hope_is_priceless_steps_crit_damage_and_grants_scoped_def_ignore() {
    for (rank, fua_step, def_ign) in [(1u8, 0.12, 0.20), (5, 0.20, 0.36)] {
        for (cd, stacks) in [
            (1.20, 0.0),
            (1.39, 0.0),
            (1.40, 1.0),
            (1.60, 2.0),
            (2.00, 4.0),
            (2.40, 4.0),
        ] {
            let mut p = hero_unit("p", 100.0);
            p.stats.crit_damage = cd;
            let mut e = enemy_unit("e", 1.0);
            e.stats.defense = 1000.0;
            let mut s = install_scene(
                vec![p],
                vec![vec![e]],
                &[build_no_traces(
                    "p",
                    1314,
                    Some(lc(LightConeId::YET_HOPE_IS_PRICELESS, rank)),
                )],
                TeamBuild::default(),
            );
            make_element_zero(&mut s, "e", Element::Quantum);
            replace_actions(
                &mut s,
                "p",
                vec![action(
                    "fua",
                    vec![Effect::AttackInstance {
                        effects: vec![Effect::ElementalDamage {
                            scale: Scale::Attack,
                            ratio: num(1.0),
                            flat: num(0.0),
                            element: battle_core::elements::DamageElement::Fixed {
                                element: Element::Quantum,
                            },
                            attack_type: AttackType::Insert,
                            can_crit: false,
                            target: Target::AbilityTarget,
                        }],
                    }],
                )],
            );
            s.max_actions = 1;
            let r = simulate(&s, 1).unwrap();
            let def_mult = 1000.0 / (1000.0 + 1000.0 * (1.0 - def_ign));
            let expected = 100.0 * (1.0 + fua_step * stacks) * def_mult;
            close(1_000_000.0 - state(&r, "e").hp, expected);
            assert_eq!(
                mod_stacks(
                    &r,
                    "p",
                    &lc_mod("p", LightConeId::YET_HOPE_IS_PRICELESS, "fua_dmg")
                ),
                0
            );
            assert_eq!(
                mod_stacks(
                    &r,
                    "p",
                    &lc_mod("p", LightConeId::YET_HOPE_IS_PRICELESS, "def_ignore")
                ),
                1
            );
        }

        // 核验 Ultimate（含 UltimateAsFollowUp 仅计入一次）、Skill/Basic 排除及嵌套 AttackInstance 不提前清 fua_dmg。
        let def_mult = 1000.0 / (1000.0 + 1000.0 * (1.0 - def_ign));
        let base_def = 1000.0 / 2000.0;
        let q_hit = |attack_type: AttackType| Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: num(1.0),
            flat: num(0.0),
            element: battle_core::elements::DamageElement::Fixed {
                element: Element::Quantum,
            },
            attack_type,
            can_crit: false,
            target: Target::AbilityTarget,
        };
        let make_scope = |cd: f64, act: Action, ult_as_fua: bool| {
            let mut p = hero_unit("p", 100.0);
            p.stats.crit_damage = cd;
            p.initial_energy = 100.0;
            let mut e = enemy_unit("e", 1.0);
            e.stats.defense = 1000.0;
            let mut s = install_scene(
                vec![p],
                vec![vec![e]],
                &[build_no_traces(
                    "p",
                    1314,
                    Some(lc(LightConeId::YET_HOPE_IS_PRICELESS, rank)),
                )],
                TeamBuild::default(),
            );
            s.allies[0].max_energy = 100.0;
            make_element_zero(&mut s, "e", Element::Quantum);
            replace_actions(&mut s, "p", vec![act]);
            if ult_as_fua {
                s.mechanics.modifier_definitions.insert(
                    "test/ult_as_fua".into(),
                    ModifierDefinition {
                        stack_mode: StackMode::ReplaceBySource,
                        max_stacks: 1,
                        lifetime: None,
                        properties: vec![PropertyChange {
                            property: Property::UltimateAsFollowUp,
                            value: num(1.0),
                        }],
                    },
                );
                s.mechanics.triggers.push(Trigger {
                    owner: "p".into(),
                    event: BattleEvent::BattleStart,
                    subject: None,
                    action: None,
                    uses: 1,
                    expires_on: None,
                    duration: 0,
                    effects: vec![Effect::AddModifier {
                        id: "test/ult_as_fua".into(),
                        stacks: num(1.0),
                        target: Target::SelfUnit,
                    }],
                });
            }
            s.max_actions = 1;
            s
        };
        let ult_act = Action {
            id: "ult".into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 100.0,
            energy_gain: 0.0,
            effects: vec![q_hit(AttackType::Ultimate)],
        };
        let r_ult = simulate(&make_scope(1.20, ult_act.clone(), false), 1).unwrap();
        close(1_000_000.0 - state(&r_ult, "e").hp, 100.0 * def_mult);

        let r_ult_fua = simulate(&make_scope(1.40, ult_act, true), 1).unwrap();
        close(
            1_000_000.0 - state(&r_ult_fua, "e").hp,
            100.0 * (1.0 + fua_step) * def_mult,
        );

        let skill_act = Action {
            id: "skill".into(),
            kind: ActionKind::Skill,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.0,
            energy_gain: 0.0,
            effects: vec![q_hit(AttackType::Direct)],
        };
        let r_skill = simulate(&make_scope(2.00, skill_act, false), 1).unwrap();
        close(1_000_000.0 - state(&r_skill, "e").hp, 100.0 * base_def);

        let nested_act = action(
            "nested",
            vec![Effect::AttackInstance {
                effects: vec![
                    Effect::AttackInstance {
                        effects: vec![q_hit(AttackType::Insert)],
                    },
                    q_hit(AttackType::Insert),
                ],
            }],
        );
        let r_nested = simulate(&make_scope(1.60, nested_act, false), 1).unwrap();
        close(
            1_000_000.0 - state(&r_nested, "e").hp,
            2.0 * 100.0 * (1.0 + 2.0 * fua_step) * def_mult,
        );
        assert_eq!(
            mod_stacks(
                &r_nested,
                "p",
                &lc_mod("p", LightConeId::YET_HOPE_IS_PRICELESS, "fua_dmg")
            ),
            0
        );

        // 2 回合过期后，施放普攻应重新刷新 def_ignore。
        let mut s_ref = make_scope(
            1.20,
            action("basic", vec![q_hit(AttackType::Direct)]),
            false,
        );
        s_ref.max_actions = 3;
        let r_ref = simulate(&s_ref, 1).unwrap();
        assert_eq!(
            mod_stacks(
                &r_ref,
                "p",
                &lc_mod("p", LightConeId::YET_HOPE_IS_PRICELESS, "def_ignore")
            ),
            1
        );
        close(1_000_000.0 - state(&r_ref, "e").hp, 3.0 * 100.0 * base_def);
    }
}

#[test]
fn time_woven_into_gold_shares_brocade_with_garmentmaker_and_boosts_basic_only() {
    let make_scene = |cone, crit_rate: f64| {
        let mut ag = hero_unit("aglaea", 350.0);
        ag.stats.crit_rate = crit_rate;
        ag.stats.crit_damage = 0.5;
        ag.stats.attack = 100.0;
        let mut s = install_scene(
            vec![ag],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build_no_traces("aglaea", 1402, cone)],
            TeamBuild::default(),
        );
        s.allies[0].initial_energy = s.allies[0].max_energy;
        s.mechanics.base_speed.insert("aglaea".into(), 350.0);
        s.mechanics
            .natural_weaknesses
            .insert("e".into(), vec![Element::Thunder]);
        s
    };

    let brocade_id = lc_mod("aglaea", LightConeId::TIME_WOVEN_INTO_GOLD, "brocade");
    let basic_id = lc_mod("aglaea", LightConeId::TIME_WOVEN_INTO_GOLD, "basic_dmg");

    let run_real = |s: &Scenario, max_actions: u32| {
        let mut s = s.clone();
        s.max_actions = max_actions;
        let mut summoned = false;
        run_manual(&s, 1, |_, point, legal, s| {
            if *point == DecisionPoint::Insert {
                if !summoned {
                    return None;
                }
                legal
                    .iter()
                    .position(|op| s.allies[op.actor].actions[op.action].id == "aglaea.ultimate")
                    .map(|i| (i, None))
            } else {
                let pick = ["aglaea.enhanced_basic", "aglaea.skill", "aglaea.basic"]
                    .into_iter()
                    .find_map(|id| {
                        legal
                            .iter()
                            .position(|op| s.allies[op.actor].actions[op.action].id == id)
                    })
                    .unwrap_or(0);
                if s.allies[legal[pick].actor].actions[legal[pick].action].id == "aglaea.skill" {
                    summoned = true;
                }
                Some((pick, None))
            }
        })
    };

    // SPD=350（衣匠 122.5），在至高之姿倒计时（100 SPD，t=128.57）前确认 brocade=6 且主仆共享 basic_dmg。
    let s_lc = make_scene(Some(lc(LightConeId::TIME_WOVEN_INTO_GOLD, 5)), 0.0);
    let s_base = make_scene(None, 0.0);

    let r6 = run_real(&s_lc, 6);
    assert!(state(&r6, "aglaea/garmentmaker").alive);
    assert_eq!(mod_stacks(&r6, "aglaea", &brocade_id), 6);
    assert_eq!(mod_stacks(&r6, "aglaea/garmentmaker", &brocade_id), 6);
    assert_eq!(mod_stacks(&r6, "aglaea", &basic_id), 1);
    assert_eq!(mod_stacks(&r6, "aglaea/garmentmaker", &basic_id), 1);

    let step_for = |s: &Scenario, actor_id: &str| {
        let other = if actor_id == "aglaea" {
            "aglaea/garmentmaker"
        } else {
            "aglaea"
        };
        (7..=12)
            .find(|&n| {
                let curr = run_real(s, n);
                state(&curr, "aglaea/garmentmaker").alive
                    && state(&curr, actor_id).remaining_distance == 0.0
                    && state(&curr, other).remaining_distance > 0.0
            })
            .unwrap_or_else(|| panic!("missing action for {actor_id} while Garmentmaker alive"))
    };
    let delta = |s: &Scenario, step: u32| {
        let a = run_real(s, step - 1);
        let b = run_real(s, step);
        (1_000_000.0 - state(&b, "e").hp) - (1_000_000.0 - state(&a, "e").hp)
    };

    let basic_step = step_for(&s_lc, "aglaea");
    let sprite_step = step_for(&s_lc, "aglaea/garmentmaker");
    assert_eq!(step_for(&s_base, "aglaea"), basic_step);
    assert_eq!(step_for(&s_base, "aglaea/garmentmaker"), sprite_step);

    // 连携普攻：主人直伤 180 + 衣匠连携直伤 180 均吃 1.90x；织线附加伤害 25.5 不吃。
    close(delta(&s_base, basic_step), 180.0 + 180.0 + 25.5);
    close(delta(&s_lc, basic_step), (180.0 + 180.0) * 1.90 + 25.5);

    // 衣匠战技（Skill）不受 BasicDamageBonus 增幅。
    close(delta(&s_base, sprite_step), 99.0);
    close(delta(&s_lc, sprite_step), 99.0);

    // 暴击模式下验证衣匠仅获得一次 brocade 暴伤（+90%），未因动态继承双算。
    let s_lc_crit = make_scene(Some(lc(LightConeId::TIME_WOVEN_INTO_GOLD, 5)), 1.0);
    let s_base_crit = make_scene(None, 1.0);
    close(delta(&s_base_crit, sprite_step), 99.0 * 1.5);
    close(delta(&s_lc_crit, sprite_step), 99.0 * (1.0 + 0.5 + 0.9));
}

#[test]
fn ashveil_signature_activates_on_opening_every_4_fua_syncs_waves_and_cleans_on_death() {
    for (rank, atk_ratio, vuln_val) in [(1u8, 0.40, 0.20), (5, 0.80, 0.30)] {
        let mut s = install_scene(
            vec![hero_unit("ash", 100.0)],
            vec![vec![enemy_unit("w1", 1.0)], vec![enemy_unit("w2", 1.0)]],
            &[build_no_traces(
                "ash",
                1504,
                Some(lc(LightConeId::ASHVEIL_SIGNATURE, rank)),
            )],
            TeamBuild::default(),
        );
        let vuln_id = lc_mod("ash", LightConeId::ASHVEIL_SIGNATURE, "vuln");
        let atk_id = lc_mod("ash", LightConeId::ASHVEIL_SIGNATURE, "atk");
        replace_actions(
            &mut s,
            "ash",
            vec![action(
                "fua",
                vec![Effect::AttackInstance {
                    effects: vec![Effect::ElementalDamage {
                        scale: Scale::Attack,
                        ratio: num(1.0),
                        flat: num(0.0),
                        element: battle_core::elements::DamageElement::Fixed {
                            element: Element::Physical,
                        },
                        attack_type: AttackType::Insert,
                        can_crit: false,
                        target: Target::AbilityTarget,
                    }],
                }],
            )],
        );
        make_element_zero(&mut s, "w1", Element::Physical);
        make_element_zero(&mut s, "w2", Element::Physical);
        s.mechanics
            .element_profiles
            .entry("ash".into())
            .or_insert_with(|| ElementProfile {
                damage_bonus: Default::default(),
                resistance: Default::default(),
            })
            .damage_bonus
            .insert(Element::Physical, 0.0);
        s.waves[0][0].stats.max_hp = 50.0;
        s.waves[0][0].initial_hp = 50.0;
        s.max_actions = 1;
        let rw = simulate(&s, 1).unwrap();
        assert_eq!(mod_stacks(&rw, "ash", &atk_id), 1);
        assert_eq!(mod_stacks(&rw, "w2", &vuln_id), 1);

        // EnemyReinforced 补位同步验证：w1 击破退场后候补 w2 进场应立即获得 vuln。
        let mut w1_re = enemy_unit("w1", 1.0);
        w1_re.stats.max_hp = 50.0;
        w1_re.initial_hp = 50.0;
        let mut s_re = install_scene(
            vec![hero_unit("ash", 100.0)],
            vec![vec![w1_re, enemy_unit("w2", 1.0)]],
            &[build_no_traces(
                "ash",
                1504,
                Some(lc(LightConeId::ASHVEIL_SIGNATURE, rank)),
            )],
            TeamBuild::default(),
        );
        s_re.mechanics.queue_capacity = Some(1);
        replace_actions(
            &mut s_re,
            "ash",
            vec![action("kill", vec![damage(1000.0, Target::AbilityTarget)])],
        );
        s_re.max_actions = 1;
        let r_re = simulate(&s_re, 1).unwrap();
        assert_eq!(mod_stacks(&r_re, "ash", &atk_id), 1);
        assert_eq!(mod_stacks(&r_re, "w2", &vuln_id), 1);

        let mut s_cnt = install_scene(
            vec![hero_unit("ash", 100.0)],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build_no_traces(
                "ash",
                1504,
                Some(lc(LightConeId::ASHVEIL_SIGNATURE, rank)),
            )],
            TeamBuild::default(),
        );
        replace_actions(
            &mut s_cnt,
            "ash",
            vec![action(
                "fua",
                vec![Effect::AttackInstance {
                    effects: vec![Effect::ElementalDamage {
                        scale: Scale::Attack,
                        ratio: num(1.0),
                        flat: num(0.0),
                        element: battle_core::elements::DamageElement::Fixed {
                            element: Element::Physical,
                        },
                        attack_type: AttackType::Insert,
                        can_crit: false,
                        target: Target::AbilityTarget,
                    }],
                }],
            )],
        );
        make_element_zero(&mut s_cnt, "e", Element::Physical);
        s_cnt
            .mechanics
            .element_profiles
            .entry("ash".into())
            .or_insert_with(|| ElementProfile {
                damage_bonus: Default::default(),
                resistance: Default::default(),
            })
            .damage_bonus
            .insert(Element::Physical, 0.0);
        // s_exp 插入一名 SPD=26 的观察队友在 t=384.6 行动（介于 ash 第 3 回合 TurnEnd@300 与第 4 回合@400 之间），
        // 确保第 3 回合 TurnEnd 已结算并清除 atk 与 vuln。
        let mut s_exp = s_cnt.clone();
        s_exp.allies.push(hero_unit("probe", 26.0));
        s_exp.max_actions = 4;
        let r3 = simulate(&s_exp, 1).unwrap();
        assert_eq!(mod_stacks(&r3, "ash", &atk_id), 0);
        assert_eq!(mod_stacks(&r3, "e", &vuln_id), 0);
        s_cnt.max_actions = 4;
        let r4 = simulate(&s_cnt, 1).unwrap();
        assert_eq!(mod_stacks(&r4, "ash", &atk_id), 1);
        assert_eq!(mod_stacks(&r4, "e", &vuln_id), 1);
        // 前 3 击同时吃 atk_ratio 与 vuln_val，第 4 击时两者已过期、击后才重新激活。
        close(
            1_000_000.0 - state(&r4, "e").hp,
            3.0 * 100.0 * (1.0 + atk_ratio) * (1.0 + vuln_val) + 100.0,
        );
    }

    let atk_id = lc_mod("ash", LightConeId::ASHVEIL_SIGNATURE, "atk");
    let vuln_id = lc_mod("ash", LightConeId::ASHVEIL_SIGNATURE, "vuln");
    let mut ash = hero_unit("ash", 100.0);
    ash.stats.max_hp = 100.0;
    ash.initial_hp = 100.0;
    let mut e = enemy_unit("e", 200.0);
    e.actions = vec![action("nuke", vec![damage(500.0, Target::AllEnemies)])];
    let mut s_die = install_scene(
        vec![ash, hero_unit("ally", 1.0)],
        vec![vec![e]],
        &[build(
            "ash",
            1504,
            Some(lc(LightConeId::ASHVEIL_SIGNATURE, 5)),
        )],
        TeamBuild::default(),
    );
    s_die.max_actions = 1;
    let r_die = simulate(&s_die, 1).unwrap();
    assert!(!state(&r_die, "ash").alive);
    assert!(state(&r_die, "ally").alive);
    assert_eq!(mod_stacks(&r_die, "ash", &atk_id), 0);
    assert_eq!(mod_stacks(&r_die, "e", &vuln_id), 0);

    // 自身复活后不应残留割裂的 atk（Death 已一并撤销 atk 与 vuln）。
    let mut s_rev = s_die;
    s_rev.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 0.0,
    });
    s_rev.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    let r_rev = simulate(&s_rev, 1).unwrap();
    assert!(state(&r_rev, "ash").alive);
    assert_eq!(mod_stacks(&r_rev, "ash", &atk_id), 0);
    assert_eq!(mod_stacks(&r_rev, "e", &vuln_id), 0);
}
