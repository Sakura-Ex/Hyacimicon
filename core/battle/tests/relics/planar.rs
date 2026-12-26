//! 位面饰品的触发时点与实时门槛。
use super::*;

#[test]
fn vonwacq_checks_live_speed_only_at_battle_start() {
    for (speed, distance) in [(119., 10000.), (120., 6000.), (121., 6000.)] {
        let mut s = dressed("101", "308", speed);
        s.allies[0].actions[0].energy_gain = 20.;
        s.allies[0].actions[0].effects = vec![Effect::Energy {
            amount: 10.,
            target: Target::SelfUnit,
        }];
        let result = settle(&s);
        close(result.elapsed_av, distance / speed);
        close(state(&result, UnitId(0)).energy, 31.);
        assert_eq!(result.ally_skill_points, 4);
    }
    for (priority, expected) in [
        (priority::EnterBattle::EarlyBuff, 50.),
        (priority::EnterBattle::LateBuff, 10000. / 120.),
    ] {
        let mut s = dressed("synthetic-outer", "308", 119.);
        s.mechanics.register_trigger_at(
            priority as i32,
            Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::Speed {
                    value: 120.,
                    target: Target::SelfUnit,
                }],
            ),
        );
        close(settle(&s).elapsed_av, expected);
    }
}

fn personal_shield(scale: Scale) -> Effect {
    Effect::Shield {
        scale,
        ratio: 1.,
        flat: 0.,
        max_total: 5000.,
        duration_turns: 2,
        target: Target::SelfUnit,
    }
}

#[test]
fn station_rechecks_speed_and_uses_base_attack() {
    // 角色和光锥攻击白值 20 + 2。固定加成不能再吃百分比。
    for (initial, new_speed, rate) in [
        (119., 119., 0.12),
        (100., 120., 0.24),
        (121., 119., 0.12),
        (120., 260., 0.24),
    ] {
        let mut s = dressed("synthetic-outer", "301", initial);
        s.allies[0].stats.attack += 11.;
        s.allies[0].actions[0].effects = vec![
            Effect::Speed {
                value: new_speed,
                target: Target::SelfUnit,
            },
            personal_shield(Scale::Attack),
        ];
        close(
            state(&settle(&s), UnitId(0)).shield,
            22. * (1. + rate) + 11.,
        );
    }
}

#[test]
fn belobog_rechecks_effect_hit_rate_and_uses_base_defense() {
    use battle_core::modifiers::Property;

    for (hit, buff, remove, rate) in [
        (0.49, false, false, 0.15),
        (0.50, false, false, 0.30),
        (f64::MAX, false, false, 0.30),
        (0.49, true, false, 0.30),
        (0.49, true, true, 0.15),
    ] {
        let mut s = dressed_with_hit("synthetic-outer", "304", 120., hit);
        s.allies[0].stats.defense += 9.;
        let mut effects = Vec::new();
        if buff {
            effects.push(
                crate::common::timed_status(
                    &mut s,
                    "hit_boost",
                    StatusKind::Buff,
                    1,
                    &[Property::EffectHit],
                    None,
                    Target::SelfUnit,
                )
                .unwrap(),
            );
        }
        if remove {
            effects.push(Effect::RemoveModifier {
                id: "cw/status/hit_boost".into(),
                from_any_source: false,
                target: Target::SelfUnit,
            });
        }
        effects.push(personal_shield(Scale::Defense));
        s.allies[0].actions[0].effects = effects;
        close(state(&settle(&s), UnitId(0)).shield, 33. * (1. + rate) + 9.);
    }
}

#[test]
fn talia_uses_current_speed_when_the_wearer_breaks() {
    // 火击破基数 200。常驻 16% 由账号传入，达标才另加 20%。
    for (initial, speed, expected) in [(145., 144., 232.), (144., 145., 272.), (145., 300., 272.)] {
        let mut s = fire_break("synthetic-outer", "307", initial);
        s.allies[0].actions[0].effects.insert(
            0,
            Effect::Speed {
                value: speed,
                target: Target::SelfUnit,
            },
        );
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn glamoth_applies_only_the_highest_active_damage_bonus() {
    for (speed, expected) in [
        (134., 100.),
        (135., 112.),
        (159., 112.),
        (160., 118.),
        (330., 118.),
    ] {
        let mut s = dressed("synthetic-outer", "311", 160.);
        close(s.allies[0].stats.attack, 22. * 1.12);
        s.allies[0].actions[0].effects = vec![
            Effect::Speed {
                value: speed,
                target: Target::SelfUnit,
            },
            damage(100., Target::EnemyLowestHp),
        ];
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn differentiator_waits_for_the_first_attack_and_covers_all_its_hits() {
    for (crit_damage, attacks, expected) in [(1.19, 1, 10.), (1.20, 1, 130.), (1.21, 2, 140.)] {
        let mut s = dressed("synthetic-outer", "305", 200.);
        let wearer = &mut s.allies[0];
        close(wearer.stats.crit_damage, 0.66);
        wearer.stats.crit_damage = crit_damage;
        // 开场插入的终结技不攻击，随后每次普攻连续读两次暴击率。
        ready_ultimate(wearer);
        wearer.actions[0].effects = vec![crit_rate_hit(), crit_rate_hit()];
        s.max_actions = 1 + attacks;
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn conflicting_planar_buff_leaves_cavern_buff_uninstalled() {
    let mut s = dressed("synthetic-outer", "305", 120.);
    let before = serde_json::to_value(&s).unwrap();
    let error = RelicLoadout {
        counts: &BTreeMap::from([("104", 4), ("305", 2)]),
        energy_regeneration_rate: 1.,
        effect_hit_rate: 0.,
    }
    .install(&mut s, 0)
    .unwrap_err();
    assert_eq!(error, "duplicate relic modifier relics/0/305");
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
}

#[test]
fn sigonia_counts_each_enemy_defeated_by_an_ally_up_to_ten() {
    for (defeated, expected) in [(0, 150.), (1, 154.), (9, 186.), (10, 190.), (11, 190.)] {
        let mut s = dressed("synthetic-outer", "313", 150.);
        let wearer = &mut s.allies[0];
        close(wearer.stats.crit_rate, 0.09);
        wearer.stats.crit_rate = 1.;
        wearer.actions[0].effects = vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            hits: 1,
            can_crit: true,
            target: Target::AllEnemies,
        }];
        // 队友先打全体，只有第一个敌人活下来承受穿戴者的暴击。
        let mut ally = unit(UnitId(1), 200.);
        ally.actions[0].effects = vec![damage(1., Target::AllEnemies)];
        s.allies.push(ally);
        for _ in 0..defeated {
            let mut enemy = unit(UnitId(0), 60.);
            enemy.initial_hp = 1.;
            s.waves[0].push(enemy);
        }
        crate::common::number_enemies(&mut s);
        s.max_actions = 2;
        let result = settle(&s);
        for i in 0..defeated {
            close(state(&result, UnitId(3 + i)).hp, 0.);
        }
        close(999. - state(&result, UnitId(2)).hp, expected);
    }
}

#[test]
fn institute_uses_max_energy_above_two_hundred_and_caps_the_bonus() {
    // 自带 50% 增伤。能量上限取开战值，与当前能量无关。系数沿用套装表精度。
    for (limit, initial, expected) in [
        (199., 0., 150.),
        (200., 200., 150.),
        (201., 0., 150.199_999_99),
        (250., 0., 159.999_999_5),
        (250., 250., 159.999_999_5),
        (360., 0., 181.999_998_4),
        (500., 0., 182.),
    ] {
        let mut s = dressed("synthetic-outer", "328", 160.);
        let wearer = &mut s.allies[0];
        wearer.max_energy = limit;
        wearer.initial_energy = initial;
        wearer.stats.damage_bonus = 0.5;
        wearer.actions[0].effects = vec![damage(100., Target::EnemyLowestHp)];
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn institute_starts_at_the_character_buff_phase() {
    for (phase, expected) in [
        (priority::EnterBattle::EarlyBuff, 100.),
        (priority::EnterBattle::LateBuff, 132.),
    ] {
        let mut s = dressed("synthetic-outer", "328", 160.);
        s.allies[0].max_energy = 500.;
        s.mechanics.register_trigger_at(
            phase as i32,
            Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![damage(100., Target::AllEnemies)],
            ),
        );
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn fleeting_elation_reads_the_opening_panel_and_only_advances_once() {
    for (elation, distance) in [(0.39, 10000.), (0.40, 6000.), (0.41, 6000.)] {
        let account = trial(
            "synthetic-outer",
            "329",
            100.,
            &[(Attribute::Elation, elation)],
        );
        let mut s = from_account(&account);
        close(s.allies[0].stats.speed, 106.);
        // 只让穿戴者行动两次。阿哈轴提供欢愉度，但本场轮不到它出手。
        s.waves[0][0].stats.speed = 20.;
        s.mechanics.ally_positions = vec![BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        }];
        s.allies[0].actions.push(Action {
            kind: ActionKind::Elation,
            ..action("elation", vec![])
        });
        s.mechanics.aha_moment = Some(AhaMoment {
            speed: 1.,
            base_damage: 1.,
            elation: BTreeMap::from([(UnitId(0), account.characters[0].panel.elation)]),
            performers: vec![AhaPerformer {
                owner: UnitId(0),
                number: 1,
                action: "elation".into(),
                promoted_action: None,
            }],
            ..Default::default()
        });
        close(settle(&s).elapsed_av, distance / 106.);
        s.max_actions = 2;
        close(settle(&s).elapsed_av, (distance + 10000.) / 106.);
    }
}

#[test]
fn pan_cosmic_uses_base_attack_and_caps_the_conversion() {
    // 白值 22，固定攻击加成 11。二件的 10% 效果命中只由账号提供一次。
    for (hit, expected) in [(0., 33.55), (0.3, 35.2), (0.9, 38.5), (1.2, 38.5)] {
        let mut s = dressed_with_hit("synthetic-outer", "303", 160., hit);
        s.allies[0].stats.attack += 11.;
        s.allies[0].actions[0].effects = vec![personal_shield(Scale::Attack)];
        close(state(&settle(&s), UnitId(0)).shield, expected);
    }
}

#[test]
fn pan_cosmic_refreshes_basic_hit_at_skill_boundaries() {
    use battle_core::{
        mechanics::attributes::{Attribute, Layer},
        modifiers::Property,
    };

    for (property, after) in [
        (Property::EffectHit, 27.5),
        (
            Property::Snapshot {
                target: Attribute::EffectHit,
                layer: Layer::Extra,
            },
            24.2,
        ),
    ] {
        let mut s = dressed_with_hit("synthetic-outer", "303", 160., 0.30);
        let buff = crate::common::timed_status(
            &mut s,
            "hit_boost",
            StatusKind::Buff,
            1,
            &[property],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        // 动作中途增加命中。同一动作的伤害仍用旧攻击力，动作收尾的盾用更新值。
        s.allies[0].actions[0].effects = vec![
            buff,
            Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.,
                flat: 0.,
                hits: 1,
                can_crit: false,
                target: Target::AllEnemies,
            },
        ];
        s.mechanics.register_trigger_at(
            1,
            Trigger::new(
                UnitId(0),
                BattleEvent::ActionEnd,
                vec![personal_shield(Scale::Attack)],
            ),
        );
        let result = settle(&s);
        close(1000. - state(&result, UnitId(1)).hp, 24.2);
        close(state(&result, UnitId(0)).shield, after);
        // 单回合命中已经过期，下一次攻击也不能取前一回合的快照。
        s.max_actions = 2;
        close(1000. - state(&settle(&s), UnitId(1)).hp, 48.4);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn pan_cosmic_requires_base_attack_before_installing_other_effects() {
    let mut s = scenario(
        vec![unit(UnitId(0), 150.)],
        vec![vec![unit(UnitId(1), 60.)]],
    );
    let original = serde_json::to_value(&s).unwrap();
    let gear = RelicLoadout {
        counts: &BTreeMap::from([("104", 4), ("303", 2)]),
        energy_regeneration_rate: 1.,
        effect_hit_rate: 0.1,
    };
    assert_eq!(
        gear.install(&mut s, 0).unwrap_err(),
        "missing or invalid base attack for relic wearer 0"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), original);
    s.mechanics.base_attack.insert(UnitId(0), 10.);
    gear.install(&mut s, 0).unwrap();
}

#[test]
fn boxer_and_differentiator_wait_for_the_whole_attack() {
    // 前两组都属于首次攻击时，两次暴击率均为 65%，收尾后只叠一层拳王。
    for (separate, damage, attack) in [(false, 130., 23.1), (true, 70., 24.2)] {
        let mut s = dressed("105", "305", 160.);
        s.allies[0].stats.crit_damage = 1.2;
        let mut effects = two_hits(crit_rate_hit(), separate);
        effects.push(personal_shield(Scale::Attack));
        s.allies[0].actions[0].effects = effects;
        let result = settle(&s);
        close(1000. - state(&result, UnitId(1)).hp, damage);
        close(state(&result, UnitId(0)).shield, attack);
    }
}

#[test]
fn bone_collection_shares_the_wearers_live_max_hp_threshold() {
    use battle_core::{mechanics::attributes::Attribute::CritDamage, modifiers::Property};
    // 穿戴者暴伤 50%，忆灵 100%。临时上限在穿戴者行动结束时或下一回合失效。
    for (hp, turns, expected) in [
        (4999., 0, 150.),
        (5000., 0, 206.),
        (5001., 0, 206.),
        (4999., 1, 178.),
        (4999., 2, 206.),
    ] {
        let account = trial(
            "synthetic-outer",
            "319",
            160.,
            &[(Attribute::Hp, hp - 123.2)],
        );
        let mut s = with_sprite(&account, stat_hit(CritDamage));
        let panel_hp = account.characters[0].panel.hp.total();
        close(panel_hp, hp);
        s.allies[0].stats.max_hp = panel_hp;
        if turns > 0 {
            let raise = crate::common::timed_status(
                &mut s,
                "hp",
                StatusKind::Buff,
                turns,
                &[Property::MaxHpFlat],
                None,
                Target::SelfUnit,
            )
            .unwrap();
            s.allies[0].actions[0].effects.insert(1, raise);
        }
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn giant_tree_heals_at_the_highest_live_wearer_speed_tier() {
    // 穿戴者先治疗自己，再变速。忆灵随后治疗同一目标，自身 300 速度不决定档位。
    for (start, changed, total) in [
        (134., 135., 212.),
        (135., 179., 224.),
        (179., 180., 232.),
        (180., 134., 220.),
        (181., 181., 240.),
    ] {
        let account = trial(
            "synthetic-outer",
            "320",
            100.,
            &[(Attribute::Speed, start - 106.)],
        );
        let heal = Effect::Heal {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            target: Target::AllyLowestHp,
        };
        let mut s = with_sprite(&account, heal);
        let owner = &mut s.allies[0];
        close(owner.stats.speed, start);
        owner.initial_hp = 500.;
        owner.actions[0].effects.push(Effect::Speed {
            value: changed,
            target: Target::SelfUnit,
        });
        close(state(&settle(&s), UnitId(0)).hp, 500. + total);
    }
}

fn spend(points: f64) -> Effect {
    Effect::SkillPoints {
        amount: Expression::Constant { value: -points },
    }
}

#[test]
fn livestream_counts_actual_costs_from_the_wearer_only() {
    use battle_core::mechanics::attributes::Attribute::CritDamage;
    // 先支付施放费用，再按实际余额扣点。队友在同回合扣掉的点数不计入。
    for (cost, ally_spend, deduction, expected) in [
        (1, 0., 2., 98.),
        (0, 0., 4., 98.),
        (1, 1., 2., 66.),
        (0, 1., 3., 66.),
    ] {
        let mut s = dressed("synthetic-outer", "324", 200.);
        s.allies.push(unit(UnitId(1), 50.));
        crate::common::number_enemies(&mut s);
        let mut skill = action("pay", vec![spend(deduction), stat_hit(CritDamage)]);
        skill.kind = ActionKind::Skill;
        skill.sp_cost = cost;
        s.allies[0].actions = vec![skill, crate::common::idle()];
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::ActionStart,
            vec![spend(ally_spend)],
        ));
        let result = settle(&s);
        assert_eq!(result.ally_skill_points, 0);
        close(1000. - state(&result, UnitId(2)).hp, expected);
    }
}

fn check_livestream_turn_start(register: impl Fn(&mut Scenario, UnitId)) {
    use battle_core::mechanics::attributes::Attribute::CritDamage;

    // 本人行动消耗 2 点。另 1 点也由本人支付，只改变它属于哪个自然回合。
    let account = trial("synthetic-outer", "324", 200., &[]);
    for (subject, expected) in [(UnitId(0), 98.), (UnitId(1), 66.)] {
        let mut s = with_panel(&account, None);
        s.allies.push(unit(UnitId(1), 150.));
        crate::common::number_enemies(&mut s);
        s.max_actions = 2;
        s.allies[0].actions[0].effects = vec![spend(2.)];
        register(&mut s, subject);
        equip_trial(&mut s, 0, &account, &[]);
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(1).into()),
            ..Trigger::new(
                UnitId(0),
                BattleEvent::ActionStart,
                vec![stat_hit(CritDamage)],
            )
        });
        let result = settle(&s);
        assert_eq!(result.ally_skill_points, 0);
        close(1000. - state(&result, UnitId(2)).hp, expected);
    }
}

#[test]
fn livestream_resets_before_turn_start_costs_in_either_turn() {
    use priority::PhaseOne;

    for phase in [
        PhaseOne::BeforeDamage,
        PhaseOne::Default,
        PhaseOne::AfterDamage,
    ] {
        check_livestream_turn_start(|s, subject| {
            s.mechanics.register_trigger_at(
                phase as i32,
                Trigger {
                    subject: Some(subject.into()),
                    ..Trigger::new(UnitId(0), BattleEvent::TurnStart, vec![spend(1.)])
                },
            );
        });
    }
}

#[test]
fn livestream_counts_modifier_costs_in_the_holders_turn() {
    // 状态在普通监听前响应。持有者决定时点，施加者始终是付款的穿戴者。
    check_livestream_turn_start(|s, holder| {
        let mark = crate::common::timed_status(
            s,
            "turn_cost",
            StatusKind::Buff,
            2,
            &[],
            None,
            Target::ContextTarget,
        )
        .unwrap();
        s.mechanics.modifier_triggers.insert(
            "cw/status/turn_cost".into(),
            vec![ModifierTrigger {
                event: BattleEvent::TurnStart,
                effects: vec![spend(1.)],
            }],
        );
        let mut selection = TargetSelection::new(TargetSide::Friendly);
        selection.area = TargetArea::AllyIncludingUnselectable(holder);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::WithTargets {
                selection,
                effects: vec![mark],
            }],
        ));
    });
}

#[test]
fn livestream_resets_at_turn_start_and_lasts_three_wearer_turns() {
    use battle_core::mechanics::attributes::Attribute::CritDamage;
    // 每回合消耗 1 点不能跨回合累加。首回合消耗 3 点时，第四次出手已无加成。
    for (cost, total) in [(1., 264.), (3., 360.)] {
        let mut s = dressed("synthetic-outer", "324", 200.);
        s.waves[0][0].stats.speed = 20.;
        s.allies[0].actions[0].effects = vec![spend(cost), stat_hit(CritDamage)];
        s.max_actions = 4;
        close(1000. - state(&settle(&s), UnitId(1)).hp, total);
    }
}

fn paired(
    set: &str,
    team: [RelicTeammate<account_core::reference::GamePath>; 2],
    reserve: bool,
) -> Scenario {
    let account = trial("synthetic-outer", set, 150., &[]);
    let mut s = with_panel(&account, None);
    s.allies.push(unit(UnitId(1), 100.));
    crate::common::number_enemies(&mut s);
    s.mechanics.ally_positions = [BattleRow::Front, BattleRow::Back]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    if reserve {
        s.mechanics.roster_only.insert(1);
    }
    equip_trial(&mut s, 0, &account, &team);
    s
}

#[test]
fn izumo_needs_another_participant_with_the_same_known_path() {
    use account_core::reference::GamePath::{Mage, Rogue};
    for (paths, reserve, expected) in [
        ([Some(Rogue), Some(Rogue)], false, 17.),
        ([Some(Rogue), Some(Mage)], false, 5.),
        ([Some(Rogue), Some(Rogue)], true, 5.),
        ([None, None], false, 5.),
    ] {
        let mut s = paired(
            "314",
            paths.map(|path| RelicTeammate {
                path,
                astral_express: false,
                effect_resistance: 0.,
            }),
            reserve,
        );
        close(s.allies[0].stats.attack, 22. * 1.12);
        s.allies[0].actions[0].effects = vec![crit_rate_hit()];
        close(1000. - state(&settle(&s), UnitId(2)).hp, expected);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn missing_team_data_rejects_the_loadout_before_any_writes() {
    let mut s = scenario(
        vec![unit(UnitId(0), 150.)],
        vec![vec![unit(UnitId(1), 80.)]],
    );
    let before = serde_json::to_value(&s).unwrap();
    let gear = RelicLoadout {
        counts: &BTreeMap::from([("104", 4), ("314", 2)]),
        energy_regeneration_rate: 1.1,
        effect_hit_rate: 0.2,
    };
    assert_eq!(
        gear.install(&mut s, 0).unwrap_err(),
        "relic team length 0 does not match roster length 1"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    let invalid = RelicTeammate {
        path: Some(1),
        astral_express: false,
        effect_resistance: f64::NAN,
    };
    assert_eq!(
        gear.install_with_team(&mut s, 0, &[invalid]).unwrap_err(),
        "invalid effect resistance for 0"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    gear.install_with_team(
        &mut s,
        0,
        &[RelicTeammate {
            path: Some(1),
            astral_express: false,
            effect_resistance: 0.,
        }],
    )
    .unwrap();
    assert_eq!(s.mechanics.modifier_definitions.len(), 2);
}

#[test]
fn star_launch_requires_the_wearer_and_another_express_participant() {
    use battle_core::mechanics::attributes::Attribute::CritDamage;
    for (members, reserve, expected) in [
        ([true, true], false, 82.),
        ([true, false], false, 50.),
        ([false, true], false, 50.),
        ([true, true], true, 50.),
    ] {
        let team = members.map(|astral_express| RelicTeammate {
            path: None,
            astral_express,
            effect_resistance: 0.,
        });
        let mut s = paired("327", team, reserve);
        close(s.allies[0].stats.crit_rate, 0.13);
        s.allies[0].actions[0].effects = vec![stat_hit(CritDamage)];
        close(1000. - state(&settle(&s), UnitId(2)).hp, expected);
    }
}

#[test]
fn lushaka_follows_the_first_slot_and_revokes_only_the_dead_wearers_share() {
    // 阵容下标 1 在第一个编队格时，以该队员白值 50 计算。面板另有固定攻击 60。
    for (wearer_first, second_set, dies, expected) in [
        (true, false, false, 110.),
        (false, false, false, 116.),
        (false, true, false, 122.),
        (false, true, true, 116.),
    ] {
        let account = trial("synthetic-outer", "317", 150., &[]);
        let mut s = with_panel(&account, None);
        let mut first = unit(UnitId(1), 200.);
        first.stats.attack = 110.;
        first.actions[0].effects = vec![personal_shield(Scale::Attack)];
        s.allies.push(first);
        s.allies.push(unit(UnitId(2), 80.));
        crate::common::number_enemies(&mut s);
        s.mechanics.base_attack.insert(UnitId(1), 50.);
        let slots = if wearer_first { [0, 1, 2] } else { [1, 0, 2] };
        s.mechanics.ally_positions = slots
            .map(|slot| BattlePosition::Line {
                row: BattleRow::Front,
                slot,
            })
            .into();
        let wearer = &account.characters[0];
        let counts = wearer.relics.set_counts(&account.owned_relics).unwrap();
        let loadout = RelicLoadout {
            counts: &counts,
            energy_regeneration_rate: wearer.panel.energy_regeneration_rate,
            effect_hit_rate: wearer.panel.effect_hit_rate,
        };
        loadout.install(&mut s, 0).unwrap();
        if second_set {
            loadout.install(&mut s, 2).unwrap();
        }
        s.allies[0].actions[0].energy_gain = 20.;
        if dies {
            s.allies[0].initial_hp = 1.;
            s.waves[0][0].stats.speed = 250.;
            s.waves[0][0].actions[0].effects = vec![damage(100., Target::EnemyLowestHp)];
        }
        s.max_actions = 2;
        let result = settle(&s);
        close(state(&result, UnitId(1)).shield, expected);
        if dies {
            close(state(&result, UnitId(0)).hp, 0.);
        } else {
            close(state(&result, UnitId(0)).energy, 21.);
        }
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn lushaka_checks_the_recipients_base_attack_before_installing() {
    let mut s = scenario(
        vec![unit(UnitId(0), 120.), unit(UnitId(1), 100.)],
        vec![vec![unit(UnitId(2), 20.)]],
    );
    let before = serde_json::to_value(&s).unwrap();
    let gear = RelicLoadout {
        counts: &BTreeMap::from([("104", 4), ("317", 2)]),
        energy_regeneration_rate: 1.05,
        effect_hit_rate: 0.,
    };
    assert_eq!(
        gear.install(&mut s, 1).unwrap_err(),
        "missing or invalid base attack for first character 0"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    s.mechanics.base_attack.insert(UnitId(0), 10.);
    gear.install(&mut s, 1).unwrap();
}

#[test]
fn keel_counts_the_panel_once_and_rechecks_temporary_resistance() {
    use battle_core::{mechanics::attributes::Attribute as Stat, modifiers::Property};
    for (extra, total) in [(0.19, 278.), (0.20, 300.), (0.21, 302.)] {
        let account = trial(
            "synthetic-outer",
            "310",
            150.,
            &[(Attribute::EffectResistance, extra)],
        );
        let mut s = from_account(&account);
        let raise = crate::common::timed_status(
            &mut s,
            "res",
            StatusKind::Buff,
            1,
            &[Property::EffectRes],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        // 每回合先读抵抗与暴伤，再临时提高抵抗并重读暴伤。增益在回合收尾失效。
        s.allies[0].actions[0].effects = vec![
            stat_hit(Stat::EffectRes),
            stat_hit(Stat::CritDamage),
            raise,
            stat_hit(Stat::CritDamage),
        ];
        s.max_actions = 2;
        close(1000. - state(&settle(&s), UnitId(1)).hp, total);
    }
}

#[test]
fn keel_grants_one_share_to_the_sprite_on_top_of_inherited_stats() {
    use battle_core::mechanics::attributes::Attribute::CritDamage;
    let account = trial(
        "synthetic-outer",
        "310",
        150.,
        &[(Attribute::EffectResistance, 0.20)],
    );
    let mut s = with_sprite(&account, stat_hit(CritDamage));
    s.mechanics.memosprite_inheritance.insert(
        UnitId(2),
        vec![MemospriteInheritance {
            stat: InheritedStat::CritDamage,
            mode: InheritanceMode::Dynamic,
            ratio: 1.,
        }],
    );
    // 穿戴者 50 + 10，忆灵 100 + 50 + 10。
    close(state(&settle(&s), UnitId(1)).hp, 780.);
}

#[test]
fn keel_tracks_each_source_through_defeat_and_revival() {
    use battle_core::mechanics::attributes::Attribute::CritDamage;
    for (dies, revives, expected) in [
        (false, false, 120.),
        (true, false, 110.),
        (true, true, 120.),
    ] {
        let account = trial(
            "synthetic-outer",
            "310",
            100.,
            &[(Attribute::EffectResistance, 0.20)],
        );
        let mut s = with_panel(&account, None);
        s.allies.push(unit(UnitId(1), 150.));
        crate::common::number_enemies(&mut s);
        let team = [0, 1].map(|_| RelicTeammate {
            path: None,
            astral_express: false,
            effect_resistance: account.characters[0].panel.effect_resistance,
        });
        for i in 0..2 {
            equip_trial(&mut s, i, &account, &team);
        }
        s.allies[1].actions[0].effects = vec![stat_hit(CritDamage)];
        if dies {
            s.waves[0][0].stats.speed = 200.;
            s.waves[0][0].actions[0].effects = vec![damage(100., Target::EnemyLowestHp)];
            s.allies[0].initial_hp = 1.;
            s.max_actions = 2;
        }
        if revives {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 1.,
                av_penalty: 1.,
            });
            s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
        }
        let result = settle(&s);
        assert_eq!(state(&result, UnitId(0)).hp == 0., dies && !revives);
        close(1000. - state(&result, UnitId(2)).hp, expected);
    }
}

#[test]
fn fleet_uses_live_source_speed_and_each_recipient_base_attack() {
    for (start, changed, second, own_shield, other_shield) in [
        (119., 120., false, 22., 114.),
        (120., 119., false, 23.76, 110.),
        (135., 135., true, 25.52, 118.),
    ] {
        let account = trial("synthetic-outer", "302", start, &[]);
        let mut s = with_panel(&account, None);
        let hp = account.characters[0].panel.hp.total();
        close(hp, 123.2);
        s.allies[0].stats.max_hp = hp;
        s.allies[0].initial_hp = 0.5;
        s.allies[0].actions[0].effects = vec![
            personal_shield(Scale::Attack),
            Effect::Speed {
                value: changed,
                target: Target::SelfUnit,
            },
        ];
        let mut ally = unit(UnitId(1), if second { 120. } else { 110. });
        ally.stats.attack = 110.;
        ally.actions[0].effects = vec![personal_shield(Scale::Attack)];
        s.allies.push(ally);
        crate::common::number_enemies(&mut s);
        s.mechanics.base_attack.insert(UnitId(1), 50.);
        equip_trial(&mut s, 0, &account, &[]);
        if second {
            equip_trial(&mut s, 1, &account, &[]);
        }
        s.max_actions = 2;
        let result = settle(&s);
        close(state(&result, UnitId(0)).shield, own_shield);
        close(state(&result, UnitId(1)).shield, other_shield);
    }
}

#[test]
fn fleet_uses_the_sprite_base_attack_once() {
    let account = trial("synthetic-outer", "302", 150., &[]);
    let mut sprite = unit(UnitId(2), 300.);
    sprite.stats.attack = 30.;
    sprite.actions[0].effects = vec![personal_shield(Scale::Attack)];
    let mut s = with_panel(&account, Some(sprite));
    s.mechanics.memosprite_inheritance.insert(
        UnitId(2),
        vec![MemospriteInheritance {
            stat: InheritedStat::Attack,
            mode: InheritanceMode::Dynamic,
            ratio: 1.,
        }],
    );
    s.allies[0].actions[0].effects = vec![Effect::SummonMemosprite { id: UnitId(2) }];
    equip_trial(&mut s, 0, &account, &[]);
    s.max_actions = 2;
    // 忆灵面板 30，继承主人攻击 22，再按自身模板攻击 30 获得 2.4。
    close(state(&settle(&s), UnitId(2)).shield, 54.4);
}

#[test]
fn fleet_stops_on_silent_defeat_and_recovers_on_revival() {
    for (revive, expected) in [(false, 10.), (true, 10.8)] {
        let account = trial("synthetic-outer", "302", 150., &[]);
        let mut s = with_panel(&account, None);
        let mut ally = unit(UnitId(1), 100.);
        ally.actions[0].effects = vec![personal_shield(Scale::Attack)];
        s.allies.push(ally);
        crate::common::number_enemies(&mut s);
        s.mechanics.base_attack.insert(UnitId(1), 10.);
        s.allies[0].actions[0].effects = vec![Effect::ForceDefeatSelf];
        if revive {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 1.,
                av_penalty: 1.,
            });
            s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
        }
        equip_trial(&mut s, 0, &account, &[]);
        s.max_actions = 2;
        let result = settle(&s);
        assert_eq!(state(&result, UnitId(0)).hp > 0., revive);
        close(state(&result, UnitId(1)).shield, expected);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn fleet_checks_all_recipients_before_installing_the_first() {
    let mut s = scenario(
        vec![unit(UnitId(0), 150.), unit(UnitId(1), 100.)],
        vec![vec![unit(UnitId(2), 20.)]],
    );
    s.mechanics.base_attack.insert(UnitId(0), 10.);
    let gear = RelicLoadout {
        counts: &BTreeMap::from([("104", 4), ("302", 2)]),
        energy_regeneration_rate: 1.,
        effect_hit_rate: 0.,
    };
    let before = serde_json::to_value(&s).unwrap();
    assert_eq!(
        gear.install(&mut s, 0).unwrap_err(),
        "missing or invalid base attack for fleet recipient 1"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    s.mechanics.base_attack.insert(UnitId(1), 10.);
    s.allies[1].id = UnitId(0);
    let duplicate = serde_json::to_value(&s).unwrap();
    assert_eq!(
        gear.install(&mut s, 0).unwrap_err(),
        "unit IDs follow scenario order: expected 1, got 0 in ally slot 1"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), duplicate);
    s.allies[1].id = UnitId(1);
    gear.install(&mut s, 0).unwrap();
}

#[test]
fn team_bonuses_stop_even_when_the_wearer_falls_without_a_death_event() {
    use battle_core::mechanics::attributes::Attribute::CritDamage;

    for set in ["317", "310"] {
        let account = trial(
            "synthetic-outer",
            set,
            150.,
            &[(Attribute::EffectResistance, 0.20)],
        );
        let mut s = with_panel(&account, None);
        let mut first = unit(UnitId(1), 100.);
        first.stats.attack = 20.;
        first.actions[0].effects = vec![personal_shield(Scale::Attack), stat_hit(CritDamage)];
        s.allies.push(first);
        crate::common::number_enemies(&mut s);
        s.mechanics.base_attack.insert(UnitId(1), 10.);
        s.mechanics.ally_positions = [1, 0]
            .map(|slot| BattlePosition::Line {
                row: BattleRow::Front,
                slot,
            })
            .into();
        let team = [0, 1].map(|_| RelicTeammate {
            path: None,
            astral_express: false,
            effect_resistance: account.characters[0].panel.effect_resistance,
        });
        s.allies[0].actions[0].effects = vec![Effect::ForceDefeatSelf];
        equip_trial(&mut s, 0, &account, &team);
        s.max_actions = 2;
        let result = settle(&s);
        close(state(&result, UnitId(0)).hp, 0.);
        close(state(&result, UnitId(1)).shield, 20.);
        close(1000. - state(&result, UnitId(2)).hp, 100.);
    }
}
