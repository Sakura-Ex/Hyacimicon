use crate::common::*;
use battle_core::{engine::simulate, model::*};
#[test]
fn repeated_enemy_entry_inherits_hp_and_keeps_previous_life() {
    let mut wolf = unit(UnitId(1), 150.);
    wolf.stats.max_hp = 1250.;
    wolf.initial_hp = 700.;
    wolf.actions = vec![action(
        "call",
        vec![Effect::SummonEnemy {
            nearest_end: true,
            inherit_hp: true,
            delay_ratio: 0.8,
        }],
    )];
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("clear", vec![damage(800., Target::EnemyLowestHp)])];
    let mut s = scenario(vec![hero], vec![vec![wolf, unit(UnitId(2), 10.)]]);
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.max_actions = 1;
    let r = simulate(&s, 7).unwrap();
    let first = state(&r, UnitId(2));
    close(first.hp, 700.);
    close(first.max_hp, 1250.);
    close(first.remaining_distance, 8000.);
    s.allies[0].actions = vec![action("clear", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 3;
    let r = simulate(&s, 7).unwrap();
    assert_eq!(r.units.len(), 3);
    close(state(&r, UnitId(2)).hp, 690.);

    s.allies[0].actions = vec![action(
        "clear",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 1,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(800., Target::ContextTarget)],
        }],
    )];
    let r = simulate(&s, 7).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(3)).hp, 700.);
    s.mechanics.queue_capacity = Some(1);
    let r = simulate(&s, 7).unwrap();
    assert_eq!(r.units.len(), 2);
}

fn call() -> Effect {
    Effect::SummonEnemy {
        nearest_end: false,
        inherit_hp: false,
        delay_ratio: 0.25,
    }
}
fn reserve_scene() -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action(
        "clear",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 1,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(1200., Target::ContextTarget)],
        }],
    )];
    let mut wolf = unit(UnitId(1), 120.);
    wolf.actions = vec![action("call", vec![call()])];
    let mut child = unit(UnitId(2), 100.);
    child.actions = vec![action("first", vec![damage(10., Target::AllEnemies)])];
    let mut s = scenario(vec![hero], vec![vec![wolf, child]]);
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.mechanics.queue_capacity = Some(2);
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            clear_modifiers: false,
            actions: Some(vec![action(
                "second",
                vec![damage(100., Target::AllEnemies)],
            )]),
        }],
    );
    s.max_av = 290.;
    s
}
#[test]
fn pending_phase_keeps_reserve_slot() {
    let mut s = reserve_scene();
    s.max_actions = 2;
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(UnitId(1), BattleEvent::AfterAttack, vec![call()])
    });
    let r = simulate(&s, 7).unwrap();
    assert_eq!(state(&r, UnitId(2)).phase, 2);
    assert_eq!(r.units.len(), 3);
}
#[test]
fn resummon_starts_with_first_phase_actions() {
    let r = simulate(&reserve_scene(), 7).unwrap();
    assert_eq!(state(&r, UnitId(3)).phase, 1);
    close(state(&r, UnitId(0)).hp, 890.);
}
#[test]
fn repeated_reserve_defeat_counts_once_for_challenge() {
    let mut s = reserve_scene();
    s.mechanics.enemy_phases.clear();
    s.max_av = 205.;
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [("reduction".into(), 30.)].into());
    s.mechanics.challenge_reduction = Some((UnitId(0), "reduction".into()));
    s.mechanics.challenge_weights = [(UnitId(1), 60), (UnitId(2), 40)].into();
    let r = simulate(&s, 7).unwrap();
    assert!(!state(&r, UnitId(3)).alive);
    assert_eq!(r.termination, Termination::AvBudgetExhausted);
}

#[test]
fn death_listener_can_reuse_only_a_finally_defeated_reserve() {
    for charges in [0, 1] {
        let mut s = reserve_scene();
        s.max_actions = 2;
        s.mechanics.enemy_phases.clear();
        s.waves[0][1].revival = (charges > 0).then_some(Revival {
            charges,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.triggers.push(Trigger {
            subject: Some(UnitId(2).into()),
            ..Trigger::new(UnitId(1), BattleEvent::Death, vec![call()])
        });
        let r = simulate(&s, 7).unwrap();
        assert_eq!(state(&r, UnitId(2)).alive, charges > 0);
        assert_eq!(r.units.len(), if charges > 0 { 3 } else { 4 });
        assert_eq!(r.units.iter().filter(|u| u.alive).count(), 3);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn interval_reports_each_enemy_life_once() {
    use battle_core::engine::{BattleSession, BattleStep};
    let s = reserve_scene();
    let mut session = BattleSession::new_player(&s, 7).unwrap();
    let mut entries = Vec::new();
    loop {
        let op = match session.advance().unwrap() {
            BattleStep::Decision(d) => Some((d.id, d.legal.first().cloned())),
            BattleStep::Finished(_) => None,
        };
        for event in session
            .interval_events()
            .unwrap()
            .iter()
            .filter(|e| e.kind == "enemy_enter")
        {
            assert_eq!(event.source_ally, Some(false));
            let id = event.source_unit.unwrap();
            assert_eq!(event.actor, EventId::Unit(id));
            entries.push(id);
        }
        let Some((id, choice)) = op else { break };
        session.submit(id, choice).unwrap();
    }
    assert_eq!(entries, [UnitId(1), UnitId(2), UnitId(3)]);
}

#[test]
fn resummoned_queue_slot_uses_public_id_after_opening_event() {
    let mut s = reserve_scene();
    let mut strike = action("opening", vec![damage(1., Target::AllEnemies)]);
    strike.kind = ActionKind::FollowUp;
    s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "opening".into(),
        stats: s.allies[0].stats.clone(),
        action: strike,
    });
    let r = simulate(&s, 7).unwrap();
    assert!(state(&r, UnitId(3)).alive);
    assert_eq!(
        r.queue.unwrap().active_slots,
        [Some(UnitId(1)), Some(UnitId(3))]
    );
}

fn deploy(reserve: usize, position: EnemyPlacement) -> Effect {
    Effect::SummonEnemyAt {
        reserve,
        position,
        inherit_hp: false,
        delay_ratio: 0.4,
    }
}
fn mixed_reserves(effects: Vec<Effect>) -> Scenario {
    let mut owner = unit(UnitId(1), 180.);
    owner.actions = vec![action("deploy", effects)];
    let mut wave = vec![owner];
    wave.extend((2..=6).map(|i| unit(UnitId(i), 40.)));
    let mut s = scenario(vec![unit(UnitId(0), 90.)], vec![wave]);
    s.mechanics.enemy_reserves.extend([
        (UnitId(3), UnitId(2)),
        (UnitId(4), UnitId(1)),
        (UnitId(5), UnitId(1)),
        (UnitId(6), UnitId(1)),
    ]);
    s.mechanics.queue_capacity = Some(5);
    s.max_actions = 1;
    s
}

#[test]
fn explicit_reserve_distance_requires_finite_wait_before_entry() {
    for summon in [
        Effect::SummonEnemy {
            nearest_end: false,
            inherit_hp: false,
            delay_ratio: 2.,
        },
        Effect::SummonEnemyAt {
            reserve: 0,
            position: EnemyPlacement::Last,
            inherit_hp: false,
            delay_ratio: 2.,
        },
    ] {
        let mut s = mixed_reserves(vec![summon]);
        // 标准距离除以此速度仍为有限值，换成两倍距离才溢出。
        s.waves[0][3].stats.speed = 1e-304;
        let err = simulate(&s, 42).unwrap_err();
        assert!(err.contains("finite waiting AV"), "{err}");

        s.waves[0][3].stats.speed = 2e-304;
        simulate(&s, 42).unwrap();
        s.waves[0][3].stats.speed = 0.;
        s.mechanics.inactive_turns.insert(UnitId(4));
        simulate(&s, 42).unwrap();
    }
}

fn summon_at_edge(delay_ratio: f64) -> Effect {
    Effect::SummonFirstAvailableEnemy {
        position: EnemyPlacement::KeepOnEdge,
        inherit_hp: false,
        delay_ratio,
    }
}

#[test]
fn repeated_edge_calls_fill_both_ends_in_order_until_full() {
    let mut owner = unit(UnitId(1), 180.);
    owner.actions = vec![action(
        "deploy",
        [0.25, 0.75, 0.25, 0.75].map(summon_at_edge).into(),
    )];
    let mut wave = vec![owner];
    wave.extend((2..=5).map(|i| unit(UnitId(i), 40.)));
    let mut s = scenario(vec![unit(UnitId(0), 90.)], vec![wave]);
    s.mechanics
        .enemy_reserves
        .extend((2..=5).map(|i| (UnitId(i), UnitId(1))));
    s.max_actions = 1;

    for expected in [&[1][..], &[2, 1, 3], &[4, 2, 1, 3], &[4, 2, 1, 3, 5]] {
        s.mechanics.queue_capacity = Some(expected.len());
        let r = simulate(&s, 7).unwrap();
        assert_eq!(r.units.len(), expected.len() + 1);
        for &id in expected.iter().filter(|&&id| id != 1) {
            let distance = if id == 2 || id == 4 { 2500. } else { 7500. };
            close(state(&r, UnitId(id)).remaining_distance, distance);
        }
        assert_eq!(
            r.queue.unwrap().active_slots,
            expected
                .iter()
                .map(|&i| Some(UnitId(i)))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn edge_calls_see_the_live_lineup_and_respect_reserved_slots() {
    use EnemyPlacement::*;
    // [1, 2] 先排成 [5, 1, 2]。居中时 4 到队首，下一只应补队尾。
    let s = mixed_reserves(vec![
        deploy(1, First),
        deploy(0, KeepOnEdge),
        deploy(0, KeepOnEdge),
        summon_at_edge(0.75),
    ]);
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(6)).remaining_distance, 7500.);
    assert_eq!(
        r.queue.unwrap().active_slots,
        [4, 5, 1, 2, 6].map(|i| Some(UnitId(i)))
    );

    // 同样的居中阵位，既有的 NearestEnd 仍先到队尾。
    let s = mixed_reserves(vec![deploy(1, First), deploy(0, NearestEnd)]);
    assert_eq!(
        simulate(&s, 7).unwrap().queue.unwrap().active_slots,
        [
            Some(UnitId(5)),
            Some(UnitId(1)),
            Some(UnitId(2)),
            Some(UnitId(4)),
            None
        ]
    );
}

#[test]
fn edge_summon_counts_both_sides_of_a_vacant_caster_slot() {
    let s = mixed_reserves(vec![
        deploy(0, EnemyPlacement::First),
        Effect::SetEnemyFormation { present: false },
        deploy(1, EnemyPlacement::KeepOnEdge),
    ]);
    let r = simulate(&s, 7).unwrap();
    // 1 暂离，返回位置两侧是 4 和 2。新单位 5 补到队首。
    assert_eq!(
        r.queue.unwrap().active_slots,
        [
            Some(UnitId(5)),
            Some(UnitId(4)),
            Some(UnitId(2)),
            None,
            None
        ]
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn edge_placement_round_trips_in_both_summon_effects() {
    for summon in [summon_at_edge(0.5), deploy(0, EnemyPlacement::KeepOnEdge)] {
        let value = serde_json::to_value(summon).unwrap();
        assert_eq!(value["position"], "keep_on_edge");
        let decoded: Effect = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), value);
    }
}

#[test]
fn adjacent_summons_fill_the_shorter_side_beside_their_owner() {
    use EnemyPlacement::*;
    // 起始站位 [1, 2]，补到队首后两边各一人。接下来两次依次插在 1 后和 1 前。
    let s = mixed_reserves(vec![
        deploy(0, First),
        deploy(1, NearestAdjacent),
        deploy(2, NearestAdjacent),
    ]);
    let r = simulate(&s, 7).unwrap();
    assert_eq!(
        r.queue.unwrap().active_slots,
        [4, 6, 1, 5, 2].map(|n| Some(UnitId(n)))
    );
}

#[test]
fn requested_enemy_reserves_do_not_substitute_each_other() {
    // 连续指定同一召唤者的第二项，第一次入场后其余声明仍要保留。
    let summon = deploy(1, EnemyPlacement::BeforeCaster);
    let s = mixed_reserves(vec![summon.clone(), summon]);
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(5)).remaining_distance, 4000.);
    assert_eq!(
        r.queue.unwrap().active_slots,
        [
            Some(UnitId(5)),
            Some(UnitId(1)),
            Some(UnitId(2)),
            None,
            None
        ]
    );
}

#[test]
fn reserve_order_is_local_to_the_owner_and_slots_follow_the_live_lineup() {
    use EnemyPlacement::*;
    let mut s = mixed_reserves(vec![
        deploy(2, BeforeCaster),
        deploy(1, AfterCaster),
        Effect::Conditional {
            condition: Condition::CanSummonEnemyAt {
                reserve: 2,
                capacity: 5,
            },
            then_effects: vec![deploy(0, Last)],
            else_effects: vec![deploy(0, First)],
        },
    ]);
    let r = simulate(&s, 7).unwrap();
    assert_eq!(
        r.queue.unwrap().active_slots,
        [4, 6, 1, 5, 2].map(|n| Some(UnitId(n)))
    );
    s.mechanics.queue_capacity = Some(3);
    let r = simulate(&s, 7).unwrap();
    assert_eq!(
        r.queue.unwrap().active_slots,
        [6, 1, 2].map(|n| Some(UnitId(n)))
    );
    let s = mixed_reserves(vec![deploy(3, Last)]);
    assert!(simulate(&s, 7)
        .unwrap_err()
        .contains("unknown enemy reserve"));
}

#[test]
fn explicitly_selected_reserve_returns_with_a_new_instance() {
    let mut s = reserve_scene();
    s.waves[0][0].actions[0].effects = vec![Effect::Conditional {
        condition: Condition::CanSummonEnemyAt {
            reserve: 0,
            capacity: 2,
        },
        then_effects: vec![deploy(0, EnemyPlacement::Last)],
        else_effects: vec![],
    }];
    let r = simulate(&s, 7).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    assert!(state(&r, UnitId(3)).alive);
}

#[test]
fn replacement_uses_the_vacated_slot_and_each_defeat_gets_a_new_identity() {
    use EnemyPlacement::*;
    let mut s = mixed_reserves(vec![
        deploy(0, First),
        deploy(1, AfterCaster),
        deploy(2, Last),
    ]);
    s.allies[0].actions = vec![action(
        "middle",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 2,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(5000., Target::ContextTarget)],
        }],
    )];
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(5).into()),
        ..Trigger::new(
            UnitId(1),
            BattleEvent::EnemyDefeated,
            vec![deploy(1, Vacated)],
        )
    });
    s.max_actions = 12;
    s.max_av = 224.;
    let r = simulate(&s, 7).unwrap();
    assert!(!state(&r, UnitId(5)).alive);
    assert!(!state(&r, UnitId(7)).alive);
    assert!(state(&r, UnitId(8)).alive);
    assert_eq!(
        r.queue.unwrap().active_slots,
        [4, 1, 8, 2, 6].map(|i| Some(UnitId(i)))
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn vacated_replacements_leave_only_the_current_life_in_formation() {
    use battle_core::engine::{BattleSession, BattleStep};

    for capacity in [Some(2), None] {
        let mut s = reserve_scene();
        s.mechanics.queue_capacity = capacity;
        s.mechanics.enemy_phases.clear();
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(2).into()),
            ..Trigger::new(
                UnitId(1),
                BattleEvent::EnemyDefeated,
                vec![deploy(0, EnemyPlacement::Vacated)],
            )
        });
        s.max_av = 310.;
        let mut session = BattleSession::new_player(&s, 7).unwrap();
        for current in 2..=4 {
            let BattleStep::Decision(d) = session.advance().unwrap() else {
                panic!("expected a decision after enemy {current} entered");
            };
            let units = &d.observation.units;
            assert_eq!(units.len(), current + 1);
            for (id, unit) in units.iter().enumerate().skip(2) {
                assert_eq!(unit.id, UnitId(id));
                let slot = (id == current).then_some(BattlePosition::Line {
                    row: BattleRow::Front,
                    slot: 1,
                });
                assert_eq!(unit.alive, id == current);
                assert_eq!(
                    d.observation.unit_details[id].position, slot,
                    "capacity {capacity:?}, enemy {id}"
                );
            }
            let (id, choice) = (d.id, d.legal.first().cloned());
            session.submit(id, choice).unwrap();
        }
    }
}

#[test]
fn vacated_position_is_checked_only_for_available_reserves() {
    let mut s = mixed_reserves(vec![deploy(0, EnemyPlacement::Vacated)]);
    assert!(simulate(&s, 7)
        .unwrap_err()
        .contains("vacated enemy position"));

    s.mechanics.queue_capacity = Some(2);
    assert_eq!(simulate(&s, 7).unwrap().units.len(), 3);
    s.waves[0][0].actions[0].effects = vec![deploy(3, EnemyPlacement::Vacated)];
    assert!(simulate(&s, 7)
        .unwrap_err()
        .contains("unknown enemy reserve"));
}

#[test]
fn created_enemy_inherits_natural_weaknesses_and_restores_the_outer_target() {
    use battle_core::{elements::Element, expression::Expression};
    let mut s = mixed_reserves(vec![]);
    let implant = war_buff(&mut s, "temporary", &[]);
    s.mechanics
        .modifier_weaknesses
        .insert("temporary".into(), vec![Element::Fire]);
    s.mechanics.natural_weaknesses.extend([
        (UnitId(1), vec![Element::Ice]),
        (UnitId(4), vec![Element::Fire]),
    ]);
    war_buff(&mut s, "mark", &[]);
    let create = Effect::SummonEnemyWith {
        reserve: Some(0),
        position: EnemyPlacement::First,
        inherit: EnemyInheritance {
            hp: true,
            natural_weaknesses: true,
        },
        delay_ratio: 0.5,
        on_created: vec![
            Effect::AddModifier {
                id: "mark".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::ContextTarget,
            },
            Effect::Conditional {
                condition: Condition::All {
                    conditions: vec![
                        Condition::ContextTargetHasWeakness {
                            element: Element::Ice,
                        },
                        Condition::HasModifier {
                            id: "mark".into(),
                            target: Target::ContextTarget,
                        },
                    ],
                },
                then_effects: vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 9.,
                }],
                else_effects: vec![],
            },
            Effect::Energy {
                target: Target::ContextTarget,
                amount: 13.,
            },
        ],
    };
    let owner = &mut s.waves[0][0];
    owner.initial_hp = 700.;
    owner.stats.max_hp = 1250.;
    owner.actions[0].effects = vec![
        implant,
        Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            effects: vec![
                create.clone(),
                create,
                Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 7.,
                },
            ],
        },
    ];
    let result = simulate(&s, 7).unwrap();
    let child = state(&result, UnitId(4));
    close(child.hp, 700.);
    close(child.max_hp, 1250.);
    close(child.energy, 13.);
    close(state(&result, UnitId(0)).energy, 7.);
    let owner = state(&result, UnitId(1));
    close(owner.energy, 9.);
    assert!(owner
        .weaknesses
        .as_ref()
        .unwrap()
        .attached
        .contains(&Element::Fire));
    let weaknesses = child.weaknesses.as_ref().unwrap();
    assert_eq!(weaknesses.natural, [Element::Ice].into());
    assert!(weaknesses.attached.is_empty());
}

#[test]
fn weakness_inheritance_requires_a_known_table_only_for_an_available_reserve() {
    let mut s = mixed_reserves(vec![Effect::SummonEnemyWith {
        reserve: None,
        position: EnemyPlacement::Last,
        inherit: EnemyInheritance {
            natural_weaknesses: true,
            ..Default::default()
        },
        delay_ratio: 1.,
        on_created: vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 5.,
        }],
    }]);
    s.mechanics.queue_capacity = Some(2);
    let full = simulate(&s, 7).unwrap();
    close(state(&full, UnitId(1)).energy, 0.);
    s.mechanics.queue_capacity = Some(3);
    assert!(simulate(&s, 7)
        .unwrap_err()
        .contains("missing natural weaknesses for summoner"));
    s.mechanics.natural_weaknesses.insert(UnitId(1), vec![]);
    let result = simulate(&s, 7).unwrap();
    assert!(state(&result, UnitId(4))
        .weaknesses
        .as_ref()
        .unwrap()
        .natural
        .is_empty());
    close(state(&result, UnitId(1)).energy, 5.);
}

#[test]
fn enemy_summon_relation_filters_out_the_other_owners_reserve() {
    let mut s = mixed_reserves(vec![
        deploy(0, EnemyPlacement::First),
        Effect::WithFilteredTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            condition: Condition::EnemySummonedBy {
                summoner: Target::SelfUnit,
                summon: Target::ContextTarget,
            },
            effects: vec![Effect::Energy {
                target: Target::ContextTarget,
                amount: 17.,
            }],
            empty_effects: vec![],
        },
    ]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![call()],
    ));
    let result = simulate(&s, 7).unwrap();
    close(state(&result, UnitId(4)).energy, 17.);
    for id in [1, 2, 3] {
        close(state(&result, UnitId(id)).energy, 0.);
    }
}

#[test]
fn creation_callback_resolves_the_new_life_of_a_reused_reserve() {
    let mut s = reserve_scene();
    s.waves[0][0].actions[0].effects = vec![Effect::SummonEnemyWith {
        reserve: Some(0),
        position: EnemyPlacement::Last,
        inherit: EnemyInheritance::default(),
        delay_ratio: 0.4,
        on_created: vec![Effect::Conditional {
            condition: Condition::EnemySummonedBy {
                summoner: Target::SelfUnit,
                summon: Target::ContextTarget,
            },
            then_effects: vec![Effect::Energy {
                target: Target::ContextTarget,
                amount: 23.,
            }],
            else_effects: vec![],
        }],
    }];
    let result = simulate(&s, 7).unwrap();
    assert!(!state(&result, UnitId(2)).alive);
    close(state(&result, UnitId(3)).energy, 23.);
}

#[test]
fn team_position_checks_the_new_instance_in_a_vacated_slot() {
    let mut s = reserve_scene();
    s.mechanics.enemy_phases.clear();
    s.max_actions = 2;
    let slot = |target| Condition::AtTeamPosition {
        target,
        ally: false,
        row: BattleRow::Front,
        position: TeamPosition::Slot(1),
    };
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(1),
            BattleEvent::EnemyDefeated,
            vec![Effect::SummonEnemyWith {
                reserve: Some(0),
                position: EnemyPlacement::Vacated,
                inherit: EnemyInheritance::default(),
                delay_ratio: 1.,
                on_created: vec![Effect::Conditional {
                    condition: Condition::All {
                        conditions: vec![
                            Condition::OnBattleSide {
                                target: Target::EventTarget,
                                ally: false,
                            },
                            Condition::Not {
                                condition: Box::new(slot(Target::EventTarget)),
                            },
                            slot(Target::ContextTarget),
                        ],
                    },
                    then_effects: vec![Effect::Energy {
                        target: Target::ContextTarget,
                        amount: 23.,
                    }],
                    else_effects: vec![],
                }],
            }],
        )
    });
    let result = simulate(&s, 7).unwrap();
    assert!(!state(&result, UnitId(2)).alive);
    close(state(&result, UnitId(3)).energy, 23.);
}
