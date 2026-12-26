//! 遗器四件套与穿戴者、队友、目标的实际结算。
use super::*;

#[test]
fn knight_boosts_shields_from_the_wearer_not_shields_received() {
    for (outer, provider, defense_scale, shield) in [
        ("synthetic-outer", 0, 1.0, 100.),
        ("103", 0, 1.15, 120.),
        ("103", 1, 1.15, 100.),
    ] {
        let mut s = dressed(outer, "synthetic-inner", 120.);
        close(
            s.allies[0].stats.defense,
            s.mechanics.base_defense[&UnitId(0)] * defense_scale,
        );
        s.allies.push(unit(UnitId(1), 100.));
        crate::common::number_enemies(&mut s);
        let recipient = 1 - provider;
        s.allies[recipient].initial_hp = 300.;
        s.allies[provider].stats.speed = 150.;
        s.allies[provider].actions[0].effects = vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            max_total: 500.,
            duration_turns: 2,
            target: Target::AllyLowestHp,
        }];
        let result = settle(&s);
        close(state(&result, s.allies[recipient].id).shield, shield);
        close(state(&result, s.allies[provider].id).shield, 0.);
    }
}

#[test]
fn eagle_advances_only_the_wearer_after_their_ultimate() {
    for (wearer_casts, av) in [(true, 75.), (false, 100.)] {
        let mut s = dressed("110", "synthetic-inner", 100.);
        s.allies[0].actions[0].effects = vec![elemental_hit(Element::Wind, 0., 100., false)];
        s.allies.push(unit(UnitId(1), 80.));
        crate::common::number_enemies(&mut s);
        neutral_target(&mut s);
        ready_ultimate(&mut s.allies[usize::from(!wearer_casts)]);
        s.max_actions = 2;
        let result = settle(&s);
        close(result.elapsed_av, av);
        close(state(&result, UnitId(2)).hp, 890.);
    }
}

#[test]
fn eagles_advance_during_its_turn_does_not_carry_into_the_next_bar() {
    // 首次普攻回满能量。当次普通回合还未收尾时插入终结技，当前行动距离已是零。
    let mut s = dressed("110", "synthetic-inner", 100.);
    s.waves[0][0].stats.speed = 40.;
    ready_ultimate(&mut s.allies[0]);
    s.allies[0].initial_energy = 0.;
    s.allies[0].actions[0].energy_gain = 100.;
    s.max_actions = 3;
    let result = settle(&s);
    close(result.elapsed_av, 200.);
    #[cfg(feature = "diagnostics")]
    {
        let trace = reload_and_run(&s, true);
        let advance = trace
            .events
            .iter()
            .find(|event| event.kind == "advance")
            .unwrap();
        let end = trace
            .events
            .iter()
            .find(|event| event.kind == "normal_turn_end")
            .unwrap();
        close(advance.av, 100.);
        close(advance.amount.unwrap(), 0.);
        assert!(advance.index < end.index);
    }
}

#[test]
fn thief_adds_both_static_tiers_and_regenerates_on_break_only() {
    for (remaining, energy, damage) in [(10., 3.15, 264.), (20., 0., 0.)] {
        let mut s = fire_break("111", "308", 150.);
        s.mechanics.toughness.insert(UnitId(1), remaining);
        let result = settle(&s);
        close(state(&result, UnitId(0)).energy, energy);
        close(1000. - state(&result, UnitId(1)).hp, damage);
    }
}

#[test]
fn thief_gives_no_energy_for_a_teammates_break() {
    let mut s = dressed("111", "synthetic-inner", 100.);
    let mut ally = unit(UnitId(1), 160.);
    ally.actions[0].effects = vec![fire_hit(0.)];
    s.allies.push(ally);
    crate::common::number_enemies(&mut s);
    fire_target(&mut s);
    let result = settle(&s);
    close(state(&result, UnitId(0)).energy, 0.);
    close(state(&result, UnitId(2)).hp, 800.);
}

fn band_scene(points: u8) -> Scenario {
    let mut s = dressed("109", "synthetic-inner", 200.);
    neutral_target(&mut s);
    // 白值 22，固定攻击加成 11。战技和普攻采用相同倍率以隔离套装效果。
    s.allies[0].stats.attack += 11.;
    let hit = elemental_hit(Element::Thunder, 1., 0., false);
    let mut skill = action("skill", vec![hit.clone()]);
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    s.allies[0].actions = vec![skill, action("basic", vec![hit])];
    s.ally_skill_points.initial = points;
    s
}

#[test]
fn band_boosts_the_triggering_skill_using_base_attack() {
    for (points, damage) in [(0, 36.30), (1, 41.14)] {
        let s = band_scene(points);
        close(1000. - state(&settle(&s), UnitId(1)).hp, damage);
    }
}

#[test]
fn band_uses_one_owner_turn_and_does_not_stack_on_successive_skills() {
    // 一次战技后改用普攻，或连续施放两次战技。
    for (points, damage) in [(1, 41.14 + 36.30), (2, 41.14 * 2.)] {
        let mut s = band_scene(points);
        s.max_actions = 2;
        close(1000. - state(&settle(&s), UnitId(1)).hp, damage);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn failed_install_does_not_leave_half_an_outfit() {
    let counts = BTreeMap::from([("109", 4), ("308", 2)]);
    let gear = RelicLoadout {
        counts: &counts,
        energy_regeneration_rate: 1.05,
        effect_hit_rate: 0.,
    };
    let mut s = scenario(
        vec![unit(UnitId(0), 120.)],
        vec![vec![unit(UnitId(1), 60.)]],
    );
    let original = serde_json::to_value(&s).unwrap();
    assert_eq!(
        gear.install(&mut s, 0).unwrap_err(),
        "missing or invalid base attack for relic wearer 0"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), original);
    s.mechanics.base_attack.insert(UnitId(0), 10.);
    gear.install(&mut s, 0).unwrap();
    // 只留下常驻属性定义作为冲突，战技状态及其监听都不能被部分写入。
    let mut s = dressed("synthetic-outer", "308", 120.);
    let occupied = serde_json::to_value(&s).unwrap();
    assert_eq!(
        gear.install(&mut s, 0).unwrap_err(),
        "duplicate relic modifier relics/0"
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), occupied);
}

#[test]
fn thief_does_not_regenerate_for_breaking_an_ally() {
    let mut s = dressed("111", "synthetic-inner", 120.);
    s.allies.push(unit(UnitId(1), 100.));
    crate::common::number_enemies(&mut s);
    s.allies[1].initial_hp = 500.;
    s.allies[1].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 10.);
    s.allies[0].actions[0].effects = vec![Effect::Toughness {
        amount: 10.,
        target: Target::AllyLowestHp,
    }];
    let result = settle(&s);
    close(state(&result, UnitId(0)).energy, 0.);
    #[cfg(feature = "diagnostics")]
    assert!(reload_and_run(&s, true)
        .events
        .iter()
        .any(|event| event.kind == "break" && event.target == Some(EventId::Unit(UnitId(1)))));
}

#[test]
fn band_refreshes_during_a_second_skill_in_the_same_turn() {
    let mut s = band_scene(1);
    s.max_actions = 2;
    let owner = UnitId(0);
    s.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        uses: 1,
        ..Trigger::new(
            owner,
            BattleEvent::BeforeSkillUse,
            vec![Effect::Request {
                kind: RequestKind::ExtraSkill,
                action: Some("skill".into()),
                target: Target::SelfUnit,
            }],
        )
    });
    let result = settle(&s);
    assert_eq!(result.actions, 2);
    assert_eq!(result.ally_skill_points, 0);
    close(result.elapsed_av, 50.);
    close(1000. - state(&result, UnitId(1)).hp, 41.14 * 2.);
}

#[test]
fn hunter_boosts_the_ultimate_and_expires_after_two_owner_turns() {
    // 固定暴击。冰伤 110，暴伤从 50% 变为 75%。终结技在首个普通回合之前施放。
    for (cast, actions, expected) in [
        (false, 1, 165.),
        (true, 1, 192.5),
        (true, 3, 577.5),
        (true, 4, 742.5),
    ] {
        let mut s = dressed("104", "synthetic-inner", 200.);
        neutral_target(&mut s);
        s.waves[0][0].stats.speed = 20.;
        s.max_actions = actions;
        let wearer = &mut s.allies[0];
        wearer.stats.crit_rate = 1.;
        if cast {
            ready_ultimate(wearer);
        }
        for action in &mut wearer.actions {
            action.effects = vec![elemental_hit(Element::Ice, 0., 100., true)];
        }
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn boxer_gains_one_stack_per_attack_and_caps_at_five() {
    // 物理普攻白值 22，固定加成 11。每次攻击后多得 1.1 点攻击，前一击不追溯。
    for (actions, sum_of_layers) in [(1, 0.), (2, 1.), (7, 20.)] {
        let mut s = dressed("105", "synthetic-inner", 200.);
        neutral_target(&mut s);
        s.waves[0][0].stats.speed = 20.;
        s.max_actions = actions;
        s.allies[0].stats.attack += 11.;
        s.allies[0].actions[0].effects = vec![elemental_hit(Element::Physical, 1., 0., false)];
        let dealt = 1000. - state(&settle(&s), UnitId(1)).hp;
        close(
            dealt,
            (33. * f64::from(actions) + 1.1 * sum_of_layers) * 1.1,
        );
    }
}

/// 让非暴击伤害等于攻击力，读出拳王已生效的层数。
fn attack_stat_hit() -> Effect {
    Effect::Damage {
        scale: Scale::Attack,
        ratio: 1.,
        flat: 0.,
        hits: 1,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

#[test]
fn boxer_counts_a_received_multi_hit_attack_once_and_ignores_idle_actions() {
    for (attacked, expected) in [(false, 22.), (true, 23.1)] {
        let mut s = dressed("105", "synthetic-inner", 100.);
        s.waves[0][0].stats.speed = 150.;
        if attacked {
            s.waves[0][0].actions[0].effects = vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 1.,
                hits: 3,
                can_crit: false,
                target: Target::AllEnemies,
            }];
        }
        s.allies[0].actions[0].effects = vec![attack_stat_hit()];
        s.max_actions = 2;
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn guard_reduces_damage_from_two_pieces_and_recovers_only_with_four() {
    // 100 点伤害先受面板的 20% 减伤，再按铁卫的独立减伤保留 92%。
    for (pieces, taken, healed, energy) in [
        (1, 80., 0., 0.),
        (2, 73.6, 0., 0.),
        (3, 73.6, 0., 0.),
        (4, 73.6, 80., 5.),
    ] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.)],
            vec![vec![unit(UnitId(1), 150.)]],
        );
        s.allies[0].initial_hp = 500.;
        s.allies[0].stats.damage_reduction = 0.20;
        s.waves[0][0].actions[0].effects = vec![damage(100., Target::AllEnemies)];
        s.max_actions = 2;
        RelicLoadout {
            counts: &BTreeMap::from([("106", pieces)]),
            energy_regeneration_rate: 1.,
            effect_hit_rate: 0.,
        }
        .install(&mut s, 0)
        .unwrap();
        let result = settle(&s);
        let wearer = state(&result, UnitId(0));
        close(wearer.hp, 500. - taken + healed);
        close(wearer.energy, energy);
    }
}

#[test]
fn guard_checks_half_hp_on_each_owner_turn_before_recovery() {
    for (hp, healed, energy) in [(501., 0., 0.), (500., 80., 5.25), (420., 160., 10.5)] {
        let mut s = dressed("106", "308", 200.);
        s.allies[0].initial_hp = hp;
        s.max_actions = 2;
        let result = settle(&s);
        let wearer = state(&result, UnitId(0));
        close(wearer.hp, hp + healed);
        close(wearer.energy, energy);
    }
}

fn spend_hp(target: Target) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Amount {
            value: Expression::Constant { value: 1. },
        },
        minimum_hp: 1.,
        target,
    }
}

#[test]
fn longevous_counts_paid_hp_costs_and_expires_after_two_owner_turns() {
    let account = trial("113", "synthetic-inner", 200., &[]);
    let hp = account.characters[0].panel.hp.total();
    close(hp, 123.2);
    // 先插入一次耗血的终结技，再用普通回合读取暴击率。最后一组没有可扣的生命。
    for (costs, start, turns, expected) in [
        (1, hp, 1, 13.),
        (2, hp, 1, 21.),
        (3, hp, 1, 21.),
        (2, hp, 3, 47.),
        (1, 1., 1, 5.),
    ] {
        let mut s = from_account(&account);
        s.waves[0][0].stats.speed = 20.;
        let wearer = &mut s.allies[0];
        wearer.stats.max_hp = hp;
        wearer.initial_hp = start;
        ready_ultimate(wearer);
        wearer.actions[1].effects = vec![spend_hp(Target::SelfUnit); costs];
        wearer.actions[0].effects = vec![crit_rate_hit()];
        s.max_actions = turns + 1;
        close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
    }
}

#[test]
fn longevous_distinguishes_ally_costs_from_enemy_costs_and_attacks() {
    for (ally, effect, expected) in [
        (true, spend_hp(Target::AllAllies), 13.),
        (true, spend_hp(Target::SelfUnit), 5.),
        (false, spend_hp(Target::AllEnemies), 5.),
        (false, damage(1., Target::AllEnemies), 13.),
    ] {
        let mut s = dressed("113", "synthetic-inner", 150.);
        s.allies[0].actions[0].effects = vec![crit_rate_hit()];
        s.allies.push(unit(UnitId(1), 60.));
        crate::common::number_enemies(&mut s);
        let actor = if ally {
            &mut s.allies[1]
        } else {
            &mut s.waves[0][0]
        };
        actor.stats.speed = 200.;
        actor.actions[0].effects = vec![effect];
        s.max_actions = 2;
        close(1000. - state(&settle(&s), UnitId(2)).hp, expected);
    }
}

#[test]
fn received_stacks_count_distinct_attacks_that_hit_the_wearer() {
    for (ally, target) in [(false, Target::AllEnemies), (true, Target::AllAllies)] {
        let hit = damage(1., target);
        for (effects, stacks) in [
            (two_hits(hit.clone(), false), 1.),
            (two_hits(hit, true), 2.),
            (vec![Effect::Toughness { amount: 1., target }], 0.),
            (vec![damage(0., target)], 1.),
        ] {
            for (outer, probe, expected) in [
                ("105", attack_stat_hit(), 22. + 1.1 * stacks),
                ("113", crit_rate_hit(), 5. + 8. * stacks),
            ] {
                let mut s = dressed(outer, "synthetic-inner", 150.);
                s.allies.push(unit(UnitId(1), 60.));
                crate::common::number_enemies(&mut s);
                let attacker = if ally {
                    &mut s.allies[1]
                } else {
                    &mut s.waves[0][0]
                };
                attacker.stats.speed = 200.;
                attacker.actions[0].effects = effects.clone();
                s.allies[0].stats.toughness_broken = false;
                s.mechanics.toughness.insert(UnitId(0), 10.);
                s.allies[0].actions[0].effects = vec![probe];
                s.max_actions = 2;
                close(1000. - state(&settle(&s), UnitId(2)).hp, expected);
            }
        }
    }
}

#[test]
fn received_stacks_exclude_self_hits_and_attacks_on_other_units() {
    // 穿戴者先打自己，随后敌人只命中队友。拳王只计一次出手，莳者没有受击层数。
    for (outer, probe, expected) in [
        ("105", attack_stat_hit(), 23.1),
        ("113", crit_rate_hit(), 5.),
    ] {
        let mut s = dressed(outer, "synthetic-inner", 150.);
        let wearer = &mut s.allies[0];
        wearer.stats.defense = 0.;
        ready_ultimate(wearer);
        wearer.actions[1].effects = vec![damage(1., Target::SelfUnit)];
        wearer.actions[0].effects = vec![probe];
        let mut ally = unit(UnitId(1), 60.);
        ally.initial_hp = 50.;
        s.allies.push(ally);
        crate::common::number_enemies(&mut s);
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions[0].effects = vec![damage(1., Target::EnemyLowestHp)];
        s.max_actions = 3;
        let result = settle(&s);
        close(state(&result, UnitId(0)).hp, 999.);
        close(state(&result, UnitId(1)).hp, 49.);
        close(1000. - state(&result, UnitId(2)).hp, expected);
    }
}

#[test]
fn received_stacks_follow_the_summon_owner_even_on_a_controlled_axis() {
    // 普通轴给主人记一次出手，受控轴保留自己的出手身份。两者受击都看实际主人。
    for (owner, controlled, attack, crit) in [
        (1, true, 23.1, 13.),
        (1, false, 23.1, 13.),
        (0, true, 22., 5.),
        (0, false, 23.1, 5.),
    ] {
        for (outer, probe, expected) in [
            ("105", attack_stat_hit(), attack),
            ("113", crit_rate_hit(), crit),
        ] {
            let mut s = dressed(outer, "synthetic-inner", 150.);
            s.allies[0].stats.defense = 0.;
            s.allies[0].actions[0].effects = vec![probe];
            s.allies.push(unit(UnitId(1), 70.));
            crate::common::number_enemies(&mut s);
            let mut strike = action("strike", two_hits(damage(1., Target::AllAllies), false));
            strike.kind = ActionKind::FollowUp;
            s.mechanics.traditional_summons.push(TraditionalSummon {
                id: "summon".into(),
                owner: UnitId(owner),
                speed: 200.,
                action: strike,
            });
            if controlled {
                s.mechanics.controlled_summons.insert("summon".into(), true);
            }
            s.max_actions = 2;
            let result = settle(&s);
            close(state(&result, UnitId(0)).hp, 998.);
            close(1000. - state(&result, UnitId(2)).hp, expected);
        }
    }
}

#[test]
fn poet_shares_the_prebattle_speed_tier_even_after_speed_changes() {
    // 账号扣除 8 点速度，穿戴者初始暴击率 5%，忆灵为 0。
    for (speed, changed, total) in [
        (94., 120., 69.),
        (95., 90., 45.),
        (109., 110., 45.),
        (110., 94., 5.),
    ] {
        let account = trial(
            "124",
            "synthetic-inner",
            100.,
            &[(Attribute::Speed, speed - 92.)],
        );
        let mut s = with_sprite(&account, crit_rate_hit());
        close(s.allies[0].stats.speed, speed);
        s.allies[0].actions[0].effects.insert(
            0,
            Effect::Speed {
                value: changed,
                target: Target::SelfUnit,
            },
        );
        close(1000. - state(&settle(&s), UnitId(1)).hp, total);
    }
    let mut s = dressed("124", "synthetic-inner", 100.);
    neutral_target(&mut s);
    s.allies[0].actions[0].effects = vec![elemental_hit(Element::Quantum, 0., 100., false)];
    close(state(&settle(&s), UnitId(1)).hp, 890.);
}
