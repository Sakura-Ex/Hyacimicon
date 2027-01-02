mod attack_source;

use crate::common;

use battle_core::{
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use common::*;

fn summon(result: &BattleResult) -> &SummonAxisResult {
    result
        .summon_axes
        .iter()
        .find(|s| s.id == "summon")
        .unwrap()
}

fn opening_summon() -> Scenario {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    input.max_av = 140.0;
    let mut strike = action("summon_strike", vec![damage(40.0, Target::EnemyLowestHp)]);
    strike.kind = ActionKind::FollowUp;
    input.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: UnitId(0),
        speed: 80.0,
        action: strike,
    });
    input
}

#[test]
fn summons_reject_conflicting_centers_even_before_activation() {
    let mut s = opening_summon();
    s.mechanics.traditional_summons[0].action.effects = vec![
        area_energy(TargetPattern::Single, TargetSide::Friendly, 4.),
        area_energy(TargetPattern::Single, TargetSide::Opposing, 4.),
    ];
    assert_conflicting_centers(&s, "summon_strike");

    s.mechanics
        .controlled_summons
        .insert("summon".into(), false);
    assert_conflicting_centers(&s, "summon_strike");
}

#[test]
fn a_summon_can_use_both_sides_with_a_team_area_or_a_new_window() {
    let team = area_energy(TargetPattern::All, TargetSide::Friendly, 4.);
    let ally = area_energy(TargetPattern::Blast, TargetSide::Friendly, 4.);
    let enemy = area_energy(TargetPattern::Single, TargetSide::Opposing, 4.);
    let next = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    for effects in [vec![team, enemy.clone()], vec![ally, next, enemy]] {
        let mut s = opening_summon();
        s.max_actions = 1;
        let summon = &mut s.mechanics.traditional_summons[0];
        summon.speed = 200.;
        summon.action.effects = effects;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(0)).energy, 4.);
        close(state(&r, UnitId(1)).energy, 4.);
    }
}

#[test]
fn summons_without_designation_center_friendly_skills_on_the_lowest_hp_ally() {
    let owner = UnitId(0);
    let mut ally = unit(UnitId(1), 1.);
    ally.initial_hp = 250.;
    let mut s = scenario(vec![unit(owner, 1.), ally], vec![vec![unit(UnitId(2), 1.)]]);
    s.max_actions = 1;
    for pattern in [TargetPattern::Single, TargetPattern::Blast] {
        let mut cast = action(
            "aid",
            vec![
                Effect::Conditional {
                    condition: Condition::Audience {
                        audience: SkillAudience::SingleAlly,
                    },
                    then_effects: vec![Effect::Energy {
                        target: Target::SelfUnit,
                        amount: 1.,
                    }],
                    else_effects: vec![],
                },
                area_energy(pattern, TargetSide::Friendly, 4.),
            ],
        );
        cast.kind = ActionKind::FollowUp;
        s.mechanics.traditional_summons = vec![TraditionalSummon {
            id: "summon".into(),
            owner,
            speed: 150.,
            action: cast,
        }];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).energy, 4.);
        close(
            state(&r, owner).energy,
            if pattern == TargetPattern::Blast {
                5.
            } else {
                1.
            },
        );
        close(state(&r, UnitId(2)).energy, 0.);
    }
}

#[test]
fn reused_observations_keep_all_summon_names_and_stable_ties() {
    let mut input = opening_summon();
    let summons = &mut input.mechanics.traditional_summons;
    for (id, speed) in [("slow", 40.), ("another", 80.)] {
        let mut extra = summons[0].clone();
        extra.id = id.into();
        extra.action.id = format!("{id}_strike");
        extra.speed = speed;
        summons.push(extra);
    }

    let mut session = BattleSession::new(&input, 42).unwrap();
    for turn in 0..2 {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected a decision before the first summon action")
        };
        let axes: Vec<_> = d
            .observation
            .axis
            .iter()
            .filter_map(|position| {
                if let EventId::Axis(name) = &position.id {
                    assert_eq!(position.summon_owner, Some(UnitId(0)));
                    Some((name.as_str(), position.waiting_av.unwrap()))
                } else {
                    None
                }
            })
            .collect();
        let elapsed = 100. * f64::from(turn);
        assert_eq!(
            axes,
            [
                ("summon", 125. - elapsed),
                ("another", 125. - elapsed),
                ("slow", 250. - elapsed)
            ]
        );
        if turn == 0 {
            let id = d.id;
            session.submit(id, None).unwrap();
        }
    }
}

#[test]
fn attack_from_other_unit_uses_the_summon_owner_even_on_a_controlled_axis() {
    for controlled in [false, true] {
        let mut input = opening_summon();
        input.allies.push(unit(UnitId(1), 90.));
        number_enemies(&mut input);
        input.max_actions = 1;
        let strike = &mut input.mechanics.traditional_summons[0];
        strike.speed = 200.;
        strike.action.effects = vec![damage(1., Target::AllAllies)];
        if controlled {
            input
                .mechanics
                .controlled_summons
                .insert("summon".into(), true);
        }

        // 两人都被命中。无论行动轴归属如何，只有主人的队友收到来自其他单位的攻击。
        let source = if controlled {
            EventId::Axis("summon".into())
        } else {
            UnitId(0).into()
        };
        for listener in [UnitId(0), UnitId(1)] {
            let mut observe = Trigger::new(
                listener,
                BattleEvent::AttackCompleted,
                vec![Effect::Conditional {
                    condition: Condition::AttackFromOtherUnit,
                    then_effects: vec![Effect::Energy {
                        amount: 10.,
                        target: Target::SelfUnit,
                    }],
                    else_effects: vec![],
                }],
            );
            observe.subject = Some(source.clone());
            input.mechanics.register_trigger(observe);
        }
        let result = simulate(&input, 42).unwrap();
        close(state(&result, UnitId(0)).hp, 999.);
        close(state(&result, UnitId(1)).hp, 999.);
        close(state(&result, UnitId(0)).energy, 0.);
        close(state(&result, UnitId(1)).energy, 10.);
    }
}

#[test]
fn summon_uses_owner_stats_and_stacks_but_independent_memosprite_does_not_stack_for_owner() {
    use battle_core::{
        expression::Expression,
        modifiers::{ModifierDefinition, StackMode},
    };
    let mut input = opening_summon();
    input.allies[0].stats.attack = 50.0;
    input.allies[0].actions = vec![action("owner_hit", vec![damage(10.0, Target::AllEnemies)])];
    let mut sprite = unit(UnitId(1), 90.0);
    sprite.actions = vec![action("sprite_hit", vec![damage(20.0, Target::AllEnemies)])];
    input.allies.push(sprite);
    crate::common::number_enemies(&mut input);
    let panel = CurrencyWarsPanel {
        damage_bonus: 0.5,
        lucky_hit_rate: 1.0,
        ..Default::default()
    };
    input.mechanics.currency_wars = vec![panel.clone(), panel];
    input.mechanics.traditional_summons[0].action.effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 1.0,
        flat: 0.0,
        hits: 1,
        can_crit: true,
        target: Target::AllEnemies,
    }];
    input.mechanics.modifier_definitions.insert(
        "equipment".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 10,
            lifetime: None,
            properties: vec![],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::Hit,
        subject: Some(UnitId(0).into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::AddModifier {
            id: "equipment".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::SelfUnit,
        }],
    });
    let result = simulate(&input, 42).unwrap();
    // 主人 15，忆灵 30，传统召唤物按主人攻击力和幸运一击结算 150。
    close(state(&result, UnitId(2)).hp, 805.0);
    assert_eq!(state(&result, UnitId(0)).modifiers[0].stacks, 2);
    assert!(state(&result, UnitId(1)).modifiers.is_empty());
    // 截止到忆灵行动后、传统召唤物行动前，只有主人自己的命中计入装备。
    input.max_av = 120.0;
    let before_summon = simulate(&input, 42).unwrap();
    close(state(&before_summon, UnitId(2)).hp, 955.0);
    assert_eq!(state(&before_summon, UnitId(0)).modifiers[0].stacks, 1);
    assert!(summon(&result).modifiers.is_empty());
}

#[test]
fn two_summons_shift_independently_and_leave_the_owner_shield_clock_alone() {
    let mut input = opening_summon();
    input.allies[0].actions = vec![action(
        "ward",
        vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 20.0,
            max_total: 20.0,
            duration_turns: 1,
            target: Target::SelfUnit,
        }],
    )];
    let mut fast = input.mechanics.traditional_summons[0].clone();
    fast.id = "fast".into();
    fast.speed = 160.0;
    fast.action.id = "fast_strike".into();
    fast.action.effects = vec![
        damage(15.0, Target::EnemyLowestHp),
        Effect::Speed {
            value: 60.0,
            target: Target::SelfUnit,
        },
        Effect::AdvanceNext {
            fraction: 0.25,
            target: Target::SelfUnit,
        },
    ];
    input.mechanics.traditional_summons.push(fast);
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.units.len(), 2);
    assert_eq!(result.summon_axes.len(), 2);
    assert_eq!(result.actions, 3);
    close(state(&result, UnitId(1)).hp, 945.0);
    let owner = state(&result, UnitId(0));
    close(owner.shield, 20.0);
    close(owner.remaining_distance, 6000.0);
    close(summon(&result).remaining_distance, 8800.0);
    let fast = &result.summon_axes[1];
    assert_eq!(fast.owner, UnitId(0));
    close(fast.speed, 60.0);
    // AV 62.5 行动，下一条从 7500 距离开始，以 60 速推进至 AV 140。
    close(fast.remaining_distance, 2850.0);
    #[cfg(feature = "diagnostics")]
    {
        let report = battle_core::diagnostics::simulate(&input, 42, true).unwrap();
        let shifts: Vec<_> = report
            .events
            .iter()
            .filter(|e| matches!(e.kind.as_str(), "speed" | "advance"))
            .map(|e| (e.actor.clone(), e.target.clone()))
            .collect();
        assert_eq!(
            shifts,
            vec![
                (
                    EventId::Axis("fast".into()),
                    Some(EventId::Axis("fast".into()))
                );
                2
            ]
        );
    }
}

#[test]
fn ally_advance_selects_the_owner_and_only_its_own_summons() {
    for (scope, owner_moves, summons_move) in [
        (AxisScope::Primary, true, false),
        (AxisScope::Summons, false, true),
        (AxisScope::All, true, true),
    ] {
        let mut input = opening_summon();
        input.max_av = 51.0;
        input.allies[0].initial_hp = 500.0;
        let mut support = unit(UnitId(1), 200.0);
        support.actions = vec![action(
            "pull",
            vec![Effect::AdvanceAxes {
                fraction: 1.0,
                target: Target::AllyLowestHp,
                scope,
            }],
        )];
        input.allies.push(support);
        crate::common::number_enemies(&mut input);
        let mut second = input.mechanics.traditional_summons[0].clone();
        second.id = "second".into();
        let mut other = second.clone();
        other.id = "other".into();
        other.owner = UnitId(1);
        // 第一个召唤物属于第二名角色，确保两个表的编号不能互换。
        input.mechanics.traditional_summons.insert(0, other);
        input.mechanics.traditional_summons.push(second);
        let result = simulate(&input, 42).unwrap();
        close(
            state(&result, UnitId(0)).remaining_distance,
            if owner_moves { 9900.0 } else { 4900.0 },
        );
        assert_eq!(result.summon_axes.len(), 3);
        for bar in &result.summon_axes {
            let owner = if bar.id == "other" {
                UnitId(1)
            } else {
                UnitId(0)
            };
            assert_eq!(bar.owner, owner);
            close(
                bar.remaining_distance,
                if summons_move && owner == UnitId(0) {
                    9920.0
                } else {
                    5920.0
                },
            );
        }
        close(
            state(&result, UnitId(2)).hp,
            if summons_move { 920.0 } else { 1000.0 },
        );
    }
}

#[test]
fn opening_summon_runs_at_125_without_a_policy_choice() {
    let input = opening_summon();
    let mut session = BattleSession::new(&input, 42).unwrap();
    let mut manual_turns = vec![];
    while let BattleStep::Decision(decision) = session.advance().unwrap() {
        if decision.observation.now == 0.0 {
            let summon = decision
                .observation
                .axis
                .iter()
                .find(|entry| entry.id == EventId::Axis("summon".into()))
                .unwrap();
            assert_eq!(summon.summon_owner, Some(UnitId(0)));
            close(summon.waiting_av.unwrap(), 125.0);
        }
        if decision.point != DecisionPoint::Insert {
            manual_turns.push(decision.observation.now);
        }
        let (id, choice) = (decision.id, decision.legal.first().cloned());
        session.submit(id, choice).unwrap();
    }
    let stepped = session.into_result().unwrap();
    let automatic = simulate(&input, 42).unwrap();
    assert_eq!(manual_turns, [100.0]);
    for result in [stepped, automatic] {
        assert_eq!(result.actions, 2);
        assert_eq!(result.termination, Termination::AvBudgetExhausted);
        close(result.elapsed_av, 140.0);
        close(state(&result, UnitId(1)).hp, 960.0);
        close(summon(&result).remaining_distance, 8800.0);
        assert_eq!(summon(&result).owner, UnitId(0));
    }
}

#[test]
fn summon_victory_stops_before_turn_end_can_kill_its_owner() {
    let mut input = opening_summon();
    input.max_av = 200.0;
    input.waves[0][0].initial_hp = 40.0;
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::TurnEnd,
        subject: Some(EventId::Axis("summon".into())),
        action: None,
        uses: 1,
        effects: vec![damage(1000.0, Target::SelfUnit)],
        expires_on: None,
        duration: 0,
    });

    let victory = simulate(&input, 42).unwrap();
    assert_eq!(victory.outcome, Outcome::Victory);
    assert_eq!(victory.termination, Termination::EnemiesDefeated);
    close(victory.elapsed_av, 125.0);
    close(victory.remaining_av, 75.0);
    close(state(&victory, UnitId(0)).hp, 1000.0);
    assert!(!state(&victory, UnitId(1)).alive);

    // Leave the enemy alive to verify that the same turn-end listener is lethal.
    input.waves[0][0].initial_hp = 41.0;
    let defeat = simulate(&input, 42).unwrap();
    assert_eq!(defeat.outcome, Outcome::Defeat);
    assert_eq!(defeat.termination, Termination::AlliesDefeated);
    close(defeat.elapsed_av, 125.0);
    close(state(&defeat, UnitId(0)).hp, 0.0);
    close(state(&defeat, UnitId(1)).hp, 1.0);
}

#[test]
fn owner_loss_dismisses_the_summon_but_immediate_revival_preserves_its_axis() {
    for revives in [false, true] {
        let mut input = opening_summon();
        input.allies.push(unit(UnitId(1), 1.0));
        crate::common::number_enemies(&mut input);
        if revives {
            input.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 1.0,
                av_penalty: 0.0,
            });
        }
        let enemy = &mut input.waves[0][0];
        enemy.stats.speed = 10000.0 / 110.0;
        enemy.actions = vec![action("sweep", vec![damage(1000.0, Target::AllEnemies)])];

        // Keep the witness alive in both cases so time advances past AV 125.
        input.allies[1].stats.max_hp = 2000.0;
        input.allies[1].initial_hp = 2000.0;
        let result = simulate(&input, 42).unwrap();
        assert_eq!(result.termination, Termination::AvBudgetExhausted);
        assert_eq!(state(&result, UnitId(0)).alive, revives);
        let summon = summon(&result);
        assert_eq!(summon.present, revives);

        close(
            summon.remaining_distance,
            if revives { 8800.0 } else { 1200.0 },
        );
        close(
            state(&result, UnitId(2)).hp,
            if revives { 960.0 } else { 1000.0 },
        );

        if !revives {
            input.allies.pop();
            crate::common::number_enemies(&mut input);
            let defeated = simulate(&input, 42).unwrap();
            assert_eq!(defeated.termination, Termination::AlliesDefeated);
            close(defeated.elapsed_av, 110.0);
        }
    }
}

#[test]
fn rejects_opening_summons_that_cannot_be_scheduled_unambiguously() {
    let input = opening_summon();
    let mut invalid = input.clone();
    invalid
        .mechanics
        .traditional_summons
        .push(invalid.mechanics.traditional_summons[0].clone());
    let error = simulate(&invalid, 42).unwrap_err();
    assert!(error.contains("duplicate traditional summon ID"));

    let mut invalid = input.clone();
    invalid.mechanics.traditional_summons[0].owner = UnitId(1);
    let error = simulate(&invalid, 42).unwrap_err();
    assert!(error.contains("unknown ally owner"));

    let mut invalid = input.clone();
    invalid.mechanics.traditional_summons[0].speed = 0.0;
    let error = simulate(&invalid, 42).unwrap_err();
    assert!(error.contains("finite positive speed"));

    let mut invalid = input;
    invalid.mechanics.traditional_summons[0].action.sp_cost = 1;
    let error = simulate(&invalid, 42).unwrap_err();
    assert!(error.contains("resource-free follow-up"));
}

#[cfg(feature = "diagnostics")]
#[test]
fn diagnostic_fixture_matches_the_in_memory_input() {
    use battle_core::diagnostics::{simulate, ScenarioFile};

    let fixture = include_bytes!("../../examples/opening-summon.json");
    let decoded = ScenarioFile::from_slice(fixture).unwrap();
    let from_file = simulate(&decoded.battle, 42, true).unwrap();
    let from_memory = simulate(&opening_summon(), 42, true).unwrap();
    assert_eq!(
        serde_json::to_value(&from_file).unwrap(),
        serde_json::to_value(&from_memory).unwrap()
    );

    let boundaries: Vec<_> = from_file
        .events
        .iter()
        .filter(|event| {
            event.actor == EventId::Axis("summon".into())
                && matches!(
                    event.kind.as_str(),
                    "normal_turn_start" | "action_end" | "normal_turn_end"
                )
        })
        .map(|event| (event.kind.as_str(), event.av))
        .collect();
    assert_eq!(
        boundaries,
        [
            ("normal_turn_start", 125.0),
            ("action_end", 125.0),
            ("normal_turn_end", 125.0)
        ]
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn automatic_turn_at_deadline_refills_after_action_before_turn_end() {
    let mut input = opening_summon();
    input.max_av = 125.0;
    input.mechanics.unit_before_cycle = true;
    input.mechanics.queue_capacity = Some(1);
    input.waves[0].push(unit(UnitId(2), 1.0));
    input.mechanics.traditional_summons[0].action.effects = vec![
        damage(1000.0, Target::AllEnemies),
        damage(500.0, Target::AllEnemies),
    ];
    input.mechanics.triggers.push(Trigger {
        owner: EventId::Axis("summon".into()),
        event: BattleEvent::TurnEnd,
        subject: Some(EventId::Axis("summon".into())),
        action: None,
        uses: 1,
        effects: vec![damage(17.0, Target::AllEnemies)],
        expires_on: None,
        duration: 0,
    });
    let result = battle_core::diagnostics::simulate(&input, 42, true).unwrap();
    assert_eq!(result.actions, 2);
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    close(state(&result, UnitId(2)).hp, 983.0);
    let events: Vec<_> = result
        .events
        .iter()
        .filter(|event| {
            event.kind == "queue_spawn"
                || event.kind == "cycle_end"
                || (event.actor == EventId::Axis("summon".into())
                    && matches!(event.kind.as_str(), "action_end" | "normal_turn_end"))
        })
        .map(|event| event.kind.as_str())
        .collect();
    assert_eq!(
        events,
        ["action_end", "queue_spawn", "normal_turn_end", "cycle_end"]
    );
}

#[test]
fn generic_ally_buffs_and_random_enemy_attacks_exclude_the_summon() {
    let mut input = opening_summon();
    input.allies[0].actions = vec![action(
        "ward",
        vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 20.0,
            max_total: 20.0,
            duration_turns: 2,
            target: Target::AllAllies,
        }],
    )];
    let enemy = &mut input.waves[0][0];
    enemy.stats.speed = 10000.0 / 110.0;
    enemy.actions = vec![action("hit", vec![damage(10.0, Target::EnemyRandomTaunt)])];
    for seed in 0..32 {
        let result = simulate(&input, seed).unwrap();
        close(state(&result, UnitId(0)).shield, 10.0);
        assert_eq!(
            result.units.iter().map(|u| u.id).collect::<Vec<_>>(),
            [UnitId(0), UnitId(1)]
        );
        assert_eq!(result.summon_axes.len(), 1);
        assert_eq!(summon(&result).owner, UnitId(0));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn pursued_hit_can_dismiss_the_summon_without_running_its_queued_action() {
    use battle_core::{
        elements::{DamageElement, Element, ElementProfile},
        expression::Expression,
    };
    let mut input = opening_summon();
    input.allies.push(unit(UnitId(1), 1.0));
    crate::common::number_enemies(&mut input);
    input.allies[1].stats.max_hp = 2000.0;
    input.allies[1].initial_hp = 2000.0;
    let profile = ElementProfile {
        damage_bonus: Element::ALL.into_iter().map(|e| (e, 0.0)).collect(),
        resistance: Element::ALL.into_iter().map(|e| (e, 0.0)).collect(),
    };
    for id in [UnitId(0), UnitId(2)] {
        input.mechanics.element_profiles.insert(id, profile.clone());
    }
    input.mechanics.traditional_summons[0].action.effects = vec![
        Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some("summon_strike".into()),
            target: Target::SelfUnit,
        },
        Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 0.0 },
            flat: Expression::Constant { value: 40.0 },
            element: DamageElement::Fixed {
                element: Element::Physical,
            },
            attack_type: AttackType::Pursued,
            can_crit: false,
            target: Target::AbilityTarget,
        },
    ];
    input.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(2)),
        event: BattleEvent::Hit,
        subject: Some(EventId::Unit(UnitId(0))),
        action: None,
        uses: 1,
        effects: vec![Effect::Conditional {
            condition: Condition::HitAttackType {
                attack_type: AttackType::Pursued,
            },
            then_effects: vec![damage(1000.0, Target::AllEnemies)],
            else_effects: vec![],
        }],
        expires_on: None,
        duration: 0,
    });

    let result = battle_core::diagnostics::simulate(&input, 42, true).unwrap();
    assert!(!state(&result, UnitId(0)).alive);
    assert!(!summon(&result).present);
    assert_eq!(result.actions, 2);
    let events: Vec<_> = result
        .events
        .iter()
        .filter(|e| {
            e.actor == EventId::Axis("summon".into())
                && matches!(
                    e.kind.as_str(),
                    "request_queued"
                        | "summon_despawn"
                        | "action_end"
                        | "normal_turn_end"
                        | "request_invalid"
                )
        })
        .map(|e| e.kind.as_str())
        .collect();
    assert_eq!(
        events,
        [
            "request_queued",
            "summon_despawn",
            "action_end",
            "normal_turn_end"
        ]
    );
}

#[test]
fn all_enemies_condition_ignores_a_summons_self_modifier() {
    use battle_core::{
        expression::Expression,
        modifiers::{ModifierDefinition, StackMode},
    };
    let mut input = opening_summon();
    input.mechanics.modifier_definitions.insert(
        "mark".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: EventId::Axis("summon".into()),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![Effect::AddModifier {
            id: "mark".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::SelfUnit,
        }],
        expires_on: None,
        duration: 0,
    });
    let enemy = &mut input.waves[0][0];
    enemy.stats.speed = 10000.0 / 110.0;
    enemy.actions = vec![action(
        "marked_attack",
        vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: "mark".into(),
                target: Target::AllEnemies,
            },
            then_effects: vec![damage(90.0, Target::EnemyLowestHp)],
            else_effects: vec![damage(10.0, Target::EnemyLowestHp)],
        }],
    )];
    let result = simulate(&input, 42).unwrap();
    assert_eq!(summon(&result).modifiers[0].id, "mark");
    close(state(&result, UnitId(0)).hp, 990.0);
}

#[cfg(feature = "diagnostics")]
#[test]
fn pending_action_runs_before_summon_turn_end_unless_action_limit_stops_it() {
    let mut input = opening_summon();
    let mut follow_up = action("owner_follow_up", vec![damage(20.0, Target::EnemyLowestHp)]);
    follow_up.kind = ActionKind::FollowUp;
    input.allies[0].actions.push(follow_up);
    input.mechanics.traditional_summons[0]
        .action
        .effects
        .push(Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some("owner_follow_up".into()),
            target: Target::AllyLowestHp,
        });
    input.mechanics.triggers.push(Trigger {
        owner: EventId::Axis("summon".into()),
        event: BattleEvent::TurnEnd,
        subject: Some(EventId::Axis("summon".into())),
        action: None,
        uses: 1,
        effects: vec![damage(1000.0, Target::EnemyLowestHp)],
        expires_on: None,
        duration: 0,
    });
    for (action_limit, expected_actions) in [(1000, 3), (2, 2)] {
        input.max_actions = action_limit;
        let result = battle_core::diagnostics::simulate(&input, 42, true).unwrap();
        let termination = if action_limit == 2 {
            close(state(&result, UnitId(1)).hp, 960.0);
            Termination::ActionLimit
        } else {
            Termination::EnemiesDefeated
        };
        assert_eq!(result.termination, termination);
        assert_eq!(result.actions, expected_actions);
        close(result.elapsed_av, 125.0);
        let markers: Vec<_> = result
            .events
            .iter()
            .filter_map(|event| {
                if event.kind == "action" {
                    event.action.as_deref()
                } else if event.kind == "normal_turn_end"
                    && event.actor == EventId::Axis("summon".into())
                {
                    Some("summon_turn_end")
                } else if event.kind == "normal_turn_interrupted"
                    && event.actor == EventId::Axis("summon".into())
                {
                    Some("summon_turn_interrupted")
                } else {
                    None
                }
            })
            .collect();
        let expected = if action_limit == 2 {
            vec!["wait", "summon_strike", "summon_turn_interrupted"]
        } else {
            vec![
                "wait",
                "summon_strike",
                "owner_follow_up",
                "summon_turn_end",
            ]
        };
        assert_eq!(markers, expected);
    }
}

#[test]
fn an_active_summon_cannot_set_an_invalid_axis_speed() {
    for speed in [-80.0, 0.0, f64::INFINITY] {
        let mut input = opening_summon();
        input.mechanics.traditional_summons[0]
            .action
            .effects
            .push(Effect::Speed {
                value: speed,
                target: Target::SelfUnit,
            });
        let error = simulate(&input, 42).unwrap_err();
        assert_eq!(
            error,
            "traditional summon summon needs finite positive speed"
        );
    }
}

#[test]
fn departed_summon_keeps_its_last_modifier_state() {
    use battle_core::{
        expression::Expression,
        modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
    };
    let mut input = opening_summon();
    input.allies.push(unit(UnitId(1), 1.0));
    crate::common::number_enemies(&mut input);
    let enemy = &mut input.waves[0][0];
    enemy.stats.speed = 10000.0 / 110.0;
    enemy.actions = vec![action(
        "knockout",
        vec![damage(1000.0, Target::EnemyLowestHp)],
    )];

    input.mechanics.modifier_definitions.insert(
        "opening_mark".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::CycleEnd,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
            properties: vec![],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: EventId::Axis("summon".into()),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![Effect::AddModifier {
            id: "opening_mark".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::SelfUnit,
        }],
        expires_on: None,
        duration: 0,
    });
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    let summon = summon(&result);
    assert!(!summon.present);
    assert_eq!(summon.modifiers[0].remaining_ticks, Some(1));
}

#[test]
fn action_ticks_distinguish_the_owner_from_a_summon_using_the_same_name() {
    let mut s = opening_summon();
    let buff = timed_status(
        &mut s,
        "clock",
        StatusKind::Buff,
        4,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.allies[0].actions = vec![action("summon_strike", vec![buff])];
    for (tick_owner, expected) in [(false, 3), (true, 2)] {
        if tick_owner {
            s.mechanics.turn_ticks_on_actor.insert(UnitId(0));
        }
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2);
        let m = state(&r, UnitId(0))
            .modifiers
            .iter()
            .find(|m| m.id == "cw/status/clock")
            .unwrap();
        // 自然回合扣一次，显式登记主人后再扣一次。召唤物的同名动作不扣。
        assert_eq!(m.remaining_ticks, Some(expected), "tick_owner={tick_owner}");
    }
    for invalid in [UnitId(2), UnitId(usize::MAX)] {
        s.mechanics.turn_ticks_on_actor = [invalid].into();
        assert!(simulate(&s, 42)
            .unwrap_err()
            .contains("turn_ticks_on_actor"));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn actor_clock_rejects_axis_names_and_strings_as_unit_ids() {
    let mut input = serde_json::to_value(opening_summon()).unwrap();
    for name in ["summon", "", "0"] {
        input["mechanics"]["turn_ticks_on_actor"] = serde_json::json!([name]);
        assert!(serde_json::from_value::<Scenario>(input.clone()).is_err());
    }
    input["mechanics"]["turn_ticks_on_actor"] = serde_json::json!([0]);
    serde_json::from_value::<Scenario>(input).unwrap();
}

#[test]
fn summon_with_the_designation_action_uses_the_owners_teammate_rule() {
    let mut s = opening_summon();
    s.allies.push(unit(UnitId(1), 90.));
    number_enemies(&mut s);
    s.max_av = 60.;
    let summon = &mut s.mechanics.traditional_summons[0];
    summon.speed = 200.;
    summon.action.effects = vec![Effect::SetDynamicValue {
        key: "selected".into(),
        target: Target::AbilityTarget,
        value: battle_core::expression::Expression::Constant { value: 1. },
    }];
    let name = summon.action.id.clone();
    s.allies[0].actions.extend([
        Action {
            kind: ActionKind::Skill,
            ..action(&name, vec![])
        },
        Action {
            kind: ActionKind::Elation,
            ..action("finale", vec![])
        },
    ]);
    damage_mark(&mut s, "designated", 0.);
    s.mechanics
        .ally_target_actions
        .insert(UnitId(0), [name.clone()].into_iter().collect());
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 1.,
        bonus_source: None,
        bonuses: Default::default(),
        elation: Default::default(),
        emanator_status: None,
        performers: vec![],
    });
    s.mechanics.finale = Some(FinaleRules {
        owner: UnitId(0),
        action: "finale".into(),
        enhanced: false,
        borrow: None,
        team_merrymaking: 0.,
        ally_banger_ratio: 0.,
        speed_tiers: vec![],
        promotion: None,
        reward: None,
        designation: Some(DesignationRules {
            action: name,
            status: "designated".into(),
            refresh_sp: 0,
            weights: Default::default(),
            elements: Default::default(),
            attack_alias: AttackType::Direct,
            elation: 0.,
            crit_damage: 0.,
        }),
    });
    let result = simulate(&s, 42).unwrap();
    assert_eq!(
        state(&result, UnitId(1))
            .dynamic_values
            .get(&"selected".into()),
        Some(&1.)
    );
    assert!(!state(&result, UnitId(2))
        .dynamic_values
        .contains_key(&"selected".into()));
}

fn control(active: bool, immediate: bool) -> Effect {
    Effect::ControlSummon {
        id: "summon".into(),
        active,
        immediate,
    }
}

/// 原部署按主人通知命中。另一名单位登记的命中末尾任务也要沿用本次部署。
#[test]
fn a_third_party_hit_response_tracks_the_summon_deployment() {
    for (replace, register_first) in [(false, false), (true, false), (true, true)] {
        let mut s = opening_summon();
        s.mechanics.controlled_summons.insert("summon".into(), true);
        let observer = Trigger::new(
            UnitId(1),
            BattleEvent::Hit,
            vec![Effect::AtHitEnd {
                root: true,
                effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            }],
        );
        let change = Trigger::new(
            UnitId(0),
            BattleEvent::Hit,
            vec![control(false, false), control(true, false)],
        );
        s.mechanics.triggers = match (replace, register_first) {
            (false, _) => vec![observer],
            (true, false) => vec![change, observer],
            (true, true) => vec![observer, change],
        };
        // 同一轴上的后序监听也不能以新部署接管旧命中。
        s.mechanics.register_trigger(Trigger {
            owner: EventId::Axis("summon".into()),
            ..Trigger::new(
                UnitId(0),
                BattleEvent::Hit,
                vec![Effect::Energy {
                    amount: 2.,
                    target: Target::EventTarget,
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        assert!(summon(&r).present);
        close(state(&r, UnitId(1)).hp, 960.);
        close(state(&r, UnitId(1)).energy, if replace { 0. } else { 3. });
    }
}

#[test]
fn withdrawing_cancels_only_commands_for_that_deployment() {
    for resume_again in [false, true] {
        let mut s = opening_summon();
        s.max_av = 110.;
        s.mechanics.controlled_summons.insert("summon".into(), true);
        let mut effects = vec![
            control(true, true),
            Effect::ResumeSummon,
            control(false, false),
            control(true, false),
        ];
        if resume_again {
            effects.extend([Effect::ResumeSummon, Effect::ResumeSummon]);
        }
        s.allies[0].actions = vec![action("order", effects)];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, if resume_again { 2 } else { 1 });
        close(
            state(&r, UnitId(1)).hp,
            if resume_again { 960. } else { 1000. },
        );
        assert!(summon(&r).present);
        close(summon(&r).remaining_distance, 9200.);
    }
}

#[test]
fn a_withdrawn_cast_cannot_resume_the_replacement() {
    let mut s = opening_summon();
    s.max_actions = 3;
    s.mechanics.controlled_summons.insert("summon".into(), true);
    s.mechanics.traditional_summons[0].action.effects.extend([
        control(false, false),
        control(true, false),
        Effect::ResumeSummon,
    ]);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(1)).hp, 960.);
    close(summon(&r).remaining_distance, 8800.);
}

#[test]
fn the_old_cast_cannot_move_or_request_an_action_for_the_replacement() {
    let mut s = opening_summon();
    s.mechanics.controlled_summons.insert("summon".into(), true);
    s.max_actions = 4;
    s.mechanics.traditional_summons[0].action.effects.extend([
        control(false, false),
        control(true, false),
        Effect::AdvanceByTurn {
            target: Target::SelfUnit,
            fraction: 1.,
        },
        Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some("summon_strike".into()),
            target: Target::SelfUnit,
        },
    ]);
    // 首次自然行动在 125 AV，新部署只走过余下的 15 AV。
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(1)).hp, 960.);
    close(summon(&r).remaining_distance, 8800.);
}

#[test]
fn an_immediate_copy_borrows_the_action_without_consuming_an_active_axis() {
    for deploy in [false, true] {
        let mut s = opening_summon();
        s.max_av = 110.;
        let copy = |immediate| Effect::DeploySingleUseSummon {
            action: "summon_strike".into(),
            immediate,
        };
        s.mechanics.traditional_summons[0].action.effects.extend([
            Effect::Advance {
                target: Target::SelfUnit,
                fraction: 1.,
            },
            Effect::DismissSummon,
        ]);
        let mut effects = vec![copy(true)];
        if deploy {
            effects.push(copy(false));
        }
        s.allies[0].actions = vec![action("order", effects)];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2);
        close(state(&r, UnitId(1)).hp, 960.);
        assert_eq!(summon(&r).present, deploy);
        close(
            summon(&r).remaining_distance,
            if deploy { 9200. } else { 10000. },
        );
    }
}

#[test]
fn only_pending_resumptions_coalesce_and_immediate_commands_still_stack() {
    let command = Effect::ControlSummon {
        id: "summon".into(),
        active: true,
        immediate: true,
    };
    for first in [true, false] {
        let mut s = opening_summon();
        s.max_av = 110.;
        s.mechanics.controlled_summons.insert("summon".into(), true);
        let mut effects = vec![
            command.clone(),
            Effect::ResumeSummon,
            command.clone(),
            Effect::ResumeSummon,
        ];
        if first {
            effects.reverse();
        }
        s.allies[0].actions = vec![action("command", effects)];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 4);
        close(state(&r, UnitId(1)).hp, 880.);
    }
}

#[test]
fn wave_change_clears_summon_commands_but_keeps_the_natural_axis() {
    let mut s = opening_summon();
    s.waves.push(vec![unit(UnitId(2), 1.)]);
    s.mechanics.controlled_summons.insert("summon".into(), true);
    s.allies[0].actions = vec![action(
        "command",
        vec![
            Effect::ControlSummon {
                id: "summon".into(),
                active: true,
                immediate: true,
            },
            Effect::ResumeSummon,
            damage(1200., Target::AllEnemies),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    assert_eq!((r.actions, r.waves_cleared), (2, 1));
    close(state(&r, UnitId(2)).hp, 960.);
}

#[test]
fn player_can_register_during_summon_or_enemy_without_overtaking_the_action() {
    for enemy in [false, true] {
        let mut s = opening_summon();
        s.allies[0].stats.speed = 10.;
        if enemy {
            s.mechanics.traditional_summons.clear();
            s.waves[0][0].stats.speed = 80.;
            s.waves[0][0].actions = vec![action("hit", vec![damage(40., Target::AllEnemies)])];
        }
        let mut ult = action("finish", vec![damage(1100., Target::AllEnemies)]);
        ult.kind = ActionKind::Ultimate;
        ult.energy_cost = 100.;
        s.allies[0].initial_energy = 100.;
        s.allies[0].actions.push(ult);
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        let BattleStep::Decision(d) = player.advance().unwrap() else {
            panic!()
        };
        let id = d.id;
        player.submit(id, None).unwrap();
        let BattleStep::Decision(d) = player.advance().unwrap() else {
            panic!()
        };
        assert_eq!(d.point, DecisionPoint::Insert);
        close(d.observation.now, 125.);
        for unit in &d.observation.units {
            close(unit.hp, 1000.);
        }
        let (id, op) = (d.id, d.legal[0].clone());
        let mut branch = player.fork().unwrap();
        for session in [&mut player, &mut branch] {
            session.submit(id, Some(op.clone())).unwrap();
            let BattleStep::Finished(r) = session.advance().unwrap() else {
                panic!()
            };
            close(state(r, UnitId(0)).hp, if enemy { 960. } else { 1000. });
            assert_eq!(r.actions, 2);
            assert_eq!(r.outcome, Outcome::Victory);
        }
    }
}
