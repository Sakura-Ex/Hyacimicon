//! 按实例、来源和互斥组验证状态移除事件。
use super::*;
use battle_core::{
    expression::Expression,
    mechanics::attributes::{Attribute, Read},
    modifiers::TickUnit,
};

fn grouped(s: &mut Scenario, id: &str, target: Target) -> Effect {
    let effect = timed_status(s, id, StatusKind::Control, 1, &[], None, target).unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut(&format!("cw/status/{id}"))
        .unwrap()
        .stack_mode = StackMode::ReplaceGroup(7);
    effect
}

fn front_count(side: TargetSide) -> Expression {
    Expression::ModifierGroupCount {
        group: 7,
        side,
        row: BattleRow::Front,
    }
}

fn read_attack() -> Effect {
    Effect::DynamicEnergy {
        amount: Expression::Attribute {
            stat: Attribute::Attack,
            read: Read::Total,
        },
        target: Target::SelfUnit,
    }
}

#[test]
fn front_group_updates_an_enemy_attack_snapshot_within_the_action() {
    let mut s = scenario(
        (0..3).map(|n| unit(UnitId(n), 10.)).collect(),
        vec![vec![unit(UnitId(3), 100.)]],
    );
    s.max_actions = 1;
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
    ];
    let apply = grouped(&mut s, "dream", Target::EnemyAuraRecipients);
    let buff = timed_status(
        &mut s,
        "attack",
        StatusKind::Buff,
        2,
        &[Property::AttackAddedRatio],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/attack")
        .unwrap()
        .properties[0]
        .value = Expression::Multiply {
        left: Box::new(Expression::Constant { value: 0.15 }),
        right: Box::new(Expression::Minimum {
            left: Box::new(front_count(TargetSide::Opposing)),
            right: Box::new(Expression::Constant { value: 4. }),
        }),
    };
    for (event, condition) in [
        (
            BattleEvent::DebuffApplied,
            Condition::AppliedModifierGroup { group: 7 },
        ),
        (
            BattleEvent::ModifierRemoved,
            Condition::RemovedModifierGroup { group: 7 },
        ),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(3),
            event,
            vec![Effect::Conditional {
                condition,
                then_effects: vec![buff.clone()],
                else_effects: vec![],
            }],
        ));
    }
    s.waves[0][0].actions = vec![action(
        "strike",
        vec![
            apply,
            read_attack(),
            Effect::Dispel {
                kind: StatusKind::Debuff,
                count: None,
                target: Target::EnemyLowestHp,
            },
            read_attack(),
            Effect::RemoveModifier {
                id: "cw/status/dream".into(),
                from_any_source: true,
                target: Target::EnemyAuraRecipients,
            },
            read_attack(),
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).energy, 13. + 11.5 + 10.);
    assert!(r
        .units
        .iter()
        .all(|u| u.modifiers.iter().all(|m| m.id != "cw/status/dream")));
}

#[test]
fn replacing_group_observes_the_successor_and_refresh_skips_removal() {
    let mut s = scene();
    s.max_actions = 2;
    s.max_av = 150.;
    s.mechanics.ally_positions = vec![BattlePosition::Line {
        row: BattleRow::Front,
        slot: 0,
    }];
    let first = grouped(&mut s, "first", Target::SelfUnit);
    let second = grouped(&mut s, "second", Target::SelfUnit);
    s.allies[0].actions = vec![action("switch", vec![first.clone(), first, second])];
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::ModifierRemoved,
        vec![
            Effect::Conditional {
                condition: Condition::RemovedModifier {
                    id: "cw/status/first".into(),
                },
                then_effects: vec![Effect::DynamicEnergy {
                    amount: front_count(TargetSide::Friendly),
                    target: Target::SelfUnit,
                }],
                else_effects: vec![count(10.)],
            },
            count(2.),
        ],
    ));
    // 替换时读取新成员，第二个状态在本人回合末自然消失。
    close(
        state(&simulate(&s, 1).unwrap(), UnitId(0)).energy,
        1. + 2. + 10. + 2.,
    );
}

#[test]
fn replacing_global_source_reports_the_old_caster_once_and_exposes_the_new_status() {
    let (hero, enemy) = (UnitId(0), UnitId(1));
    for (mode, removals) in [
        (StackMode::ReplaceGlobal, 1.),
        (StackMode::ReplaceGroup(7), 1.),
        (StackMode::AddGlobal, 0.),
    ] {
        let mut s = scene();
        let first = timed_status(
            &mut s,
            "global",
            StatusKind::Debuff,
            2,
            &[],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let id = "cw/status/global";
        s.mechanics
            .modifier_definitions
            .get_mut(id)
            .unwrap()
            .stack_mode = mode;
        s.mechanics.register_trigger(Trigger::new(
            enemy,
            BattleEvent::BattleStart,
            vec![first.clone(), first],
        ));
        let change = Effect::AddModifier {
            id: id.into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllEnemies,
        };
        s.allies[0].actions = vec![action("switch", vec![change.clone(), change])];
        s.mechanics.register_trigger(Trigger {
            subject: Some(enemy.into()),
            ..Trigger::new(
                hero,
                BattleEvent::ModifierRemoved,
                vec![
                    count(1.),
                    Effect::Conditional {
                        condition: Condition::HasModifier {
                            id: id.into(),
                            target: Target::EventTarget,
                        },
                        then_effects: vec![Effect::Energy {
                            amount: 2.,
                            target: Target::EventSource,
                        }],
                        else_effects: vec![],
                    },
                ],
            )
        });
        let r = simulate(&s, 1).unwrap();
        close(state(&r, hero).energy, removals);
        let target = state(&r, enemy);
        close(target.energy, 2. * removals);
        assert_eq!(target.modifiers.len(), 1);
        assert_eq!(target.modifiers[0].source, hero.into());
    }
}

#[test]
fn replacing_global_healing_refunds_each_displaced_source_and_keeps_reapplication() {
    let (hero, enemy) = (UnitId(0), UnitId(1));
    let mut s = scene();
    s.waves[0][0].stats.speed = 200.;
    let first = timed_status(
        &mut s,
        "regen",
        StatusKind::Buff,
        2,
        &[Property::LimitedHealingOnHit {
            hits: 1,
            full_hp_energy: 5,
        }],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let id = "cw/status/regen";
    s.mechanics
        .modifier_definitions
        .get_mut(id)
        .unwrap()
        .stack_mode = StackMode::ReplaceGlobal;
    s.mechanics.register_trigger(Trigger::new(
        hero,
        BattleEvent::BattleStart,
        vec![first.clone()],
    ));
    s.waves[0][0].actions = vec![action(
        "switch",
        vec![Effect::AddModifier {
            id: id.into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllEnemies,
        }],
    )];
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(hero, BattleEvent::ModifierRemoved, vec![first])
    });
    s.mechanics.register_trigger(Trigger::new(
        hero,
        BattleEvent::ModifierRemoved,
        vec![Effect::Energy {
            amount: 1.,
            target: Target::EventSource,
        }],
    ));
    let r = simulate(&s, 1).unwrap();
    let holder = state(&r, hero);
    // 两次替换各给满血持有者 5 点，原施加者各收到一次移除通知。
    close(holder.energy, 11.);
    close(state(&r, enemy).energy, 1.);
    assert_eq!(holder.modifiers.len(), 1);
    assert_eq!(holder.modifiers[0].source, hero.into());
}

fn refund_on_delay(s: &mut Scenario, name: &str) -> Effect {
    timed_status(
        s,
        name,
        StatusKind::Buff,
        3,
        &[
            Property::RemoveOnDelay,
            Property::LimitedHealingOnHit {
                hits: 1,
                full_hp_energy: 5,
            },
        ],
        None,
        Target::SelfUnit,
    )
    .unwrap()
}

#[test]
fn delay_on_application_reads_the_new_hp_cap_with_or_without_replacement() {
    let hero = UnitId(0);
    for replace in [false, true] {
        let mut s = scene();
        let mut effects = vec![refund_on_delay(&mut s, "regen")];
        if replace {
            effects.push(grouped(&mut s, "prior", Target::SelfUnit));
        }
        effects.push(
            timed_status(
                &mut s,
                "slow",
                StatusKind::Debuff,
                3,
                &[Property::MaxHpFlat, Property::DelayOnApplication],
                None,
                Target::SelfUnit,
            )
            .unwrap(),
        );
        s.mechanics
            .modifier_definitions
            .get_mut("cw/status/slow")
            .unwrap()
            .stack_mode = StackMode::ReplaceGroup(7);
        s.mechanics
            .register_trigger(Trigger::new(hero, BattleEvent::BattleStart, effects));

        let result = simulate(&s, 1).unwrap();
        let holder = state(&result, hero);
        assert_eq!(holder.modifiers.len(), 1);
        close(holder.hp, 1000.);
        close(holder.max_hp, 1001.);
        close(holder.energy, 0.);
    }
}

#[test]
fn replacement_freezes_the_old_refund_before_delay_callbacks() {
    let hero = UnitId(0);
    for (initial, fraction, refund) in [(1000., 0.5, 5.), (500., 1., 0.)] {
        let mut s = scene();
        s.allies[0].initial_hp = initial;
        let old = timed_status(
            &mut s,
            "old",
            StatusKind::Buff,
            3,
            &[Property::LimitedHealingOnHit {
                hits: 1,
                full_hp_energy: 5,
            }],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let mark = timed_status(
            &mut s,
            "mark",
            StatusKind::Buff,
            3,
            &[Property::RemoveOnDelay],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let new = timed_status(
            &mut s,
            "new",
            StatusKind::Debuff,
            3,
            &[Property::DelayOnApplication],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        for id in ["cw/status/old", "cw/status/new"] {
            s.mechanics
                .modifier_definitions
                .get_mut(id)
                .unwrap()
                .stack_mode = StackMode::ReplaceGroup(7);
        }
        s.mechanics.register_trigger(Trigger::new(
            hero,
            BattleEvent::BattleStart,
            vec![old, mark, new],
        ));
        let control = simulate(&s, 1).unwrap();
        close(state(&control, hero).energy, refund);
        // 延后撤销另一项标记时，新件已经生效。此时的扣血或补血只影响以后的移除。
        s.mechanics.register_trigger(Trigger::new(
            hero,
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::RemovedModifier {
                    id: "cw/status/mark".into(),
                },
                then_effects: vec![Effect::Conditional {
                    condition: Condition::HasModifier {
                        id: "cw/status/new".into(),
                        target: Target::SelfUnit,
                    },
                    then_effects: vec![Effect::SetHpFraction {
                        fraction,
                        target: Target::SelfUnit,
                    }],
                    else_effects: vec![],
                }],
                else_effects: vec![],
            }],
        ));
        let r = simulate(&s, 1).unwrap();
        let holder = state(&r, hero);
        assert_eq!(holder.modifiers.len(), 1);
        assert_eq!(holder.modifiers[0].id, "cw/status/new");
        close(holder.hp, 1000. * fraction);
        close(holder.energy, refund);
    }
}

#[test]
fn one_delay_freezes_refunds_across_different_marks_before_callbacks() {
    let hero = UnitId(0);
    let mut s = scene();
    let first = refund_on_delay(&mut s, "first");
    let second = refund_on_delay(&mut s, "second");
    s.mechanics.register_trigger(Trigger::new(
        hero,
        BattleEvent::BattleStart,
        vec![
            first,
            second,
            Effect::Advance {
                target: Target::SelfUnit,
                fraction: -0.25,
            },
        ],
    ));
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            hero,
            BattleEvent::EnergyGained,
            vec![Effect::SetHpFraction {
                fraction: 0.5,
                target: Target::SelfUnit,
            }],
        )
    });
    let result = simulate(&s, 1).unwrap();
    let holder = state(&result, hero);
    assert!(holder.modifiers.is_empty());
    close(holder.hp, 500.);
    close(holder.energy, 10.);
}

#[test]
fn filling_a_fractional_hp_gap_qualifies_for_the_removal_refund() {
    let mut s = scene();
    let target = Target::SelfUnit;
    let regen = timed_status(
        &mut s,
        "regen",
        StatusKind::Buff,
        1,
        &[Property::LimitedHealingOnHit {
            hits: 1,
            full_hp_energy: 5,
        }],
        None,
        target,
    )
    .unwrap();
    let hero = &mut s.allies[0];
    hero.stats.max_hp = 100.8;
    hero.initial_hp = 16.1;
    hero.actions = vec![action(
        "restore",
        vec![
            regen,
            Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 100.,
                target,
            },
            Effect::RemoveModifier {
                id: "cw/status/regen".into(),
                from_any_source: false,
                target,
            },
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, UnitId(0));
    assert!(hero.modifiers.is_empty());
    assert_eq!((hero.hp, hero.energy), (100.8, 5.));
}

#[test]
fn simultaneous_removals_use_the_same_hp_for_each_refund() {
    let hero = UnitId(0);
    let refunds = [false, true].map(|expire| {
        let mut s = scene();
        // 跨过首个回合结束，等待一回合的状态到期。
        s.max_actions = 2;
        s.max_av = 150.;
        let buff = timed_status(
            &mut s,
            "regen",
            StatusKind::Buff,
            1,
            &[Property::LimitedHealingOnHit {
                hits: 1,
                full_hp_energy: 5,
            }],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let id = "cw/status/regen";
        s.mechanics
            .modifier_definitions
            .get_mut(id)
            .unwrap()
            .stack_mode = StackMode::Independent;
        let mut effects = vec![buff.clone(), buff];
        if !expire {
            effects.push(Effect::RemoveModifier {
                id: id.into(),
                from_any_source: false,
                target: Target::SelfUnit,
            });
        }
        s.allies[0].actions = vec![action("apply", effects)];
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(
                hero,
                BattleEvent::EnergyGained,
                vec![Effect::SetHpFraction {
                    fraction: 0.5,
                    target: Target::SelfUnit,
                }],
            )
        });
        let r = simulate(&s, 1).unwrap();
        let holder = state(&r, hero);
        assert!(holder.modifiers.is_empty());
        close(holder.hp, 500.);
        holder.energy
    });
    assert_eq!(refunds, [10., 10.]);
}

#[test]
fn expiry_and_delay_keep_both_amounts_when_the_first_refund_reapplies_a_mark() {
    let hero = UnitId(0);
    for expires in [false, true] {
        let mut s = scene();
        let mut apply = Vec::new();
        for (name, full_hp_energy) in [("first", 3), ("second", 7)] {
            let mark = timed_status(
                &mut s,
                name,
                StatusKind::Buff,
                if expires { 1 } else { 3 },
                &[
                    Property::RemoveOnDelay,
                    Property::LimitedHealingOnHit {
                        hits: 1,
                        full_hp_energy,
                    },
                ],
                None,
                Target::SelfUnit,
            )
            .unwrap();
            let id = format!("cw/status/{name}");
            let rule = s.mechanics.modifier_definitions.get_mut(&id).unwrap();
            if expires {
                rule.lifetime.as_mut().unwrap().event = BattleEvent::WaveStart;
            }
            apply.push(mark);
        }
        let reapply = apply[0].clone();
        if !expires {
            // 当前回调中重施的标记需要留到下一次延后。
            apply.push(Effect::Advance {
                target: Target::SelfUnit,
                fraction: -0.25,
            });
        }
        s.mechanics
            .register_trigger(Trigger::new(hero, BattleEvent::BattleStart, apply));
        let read = |key: &str| Effect::SetDynamicValue {
            key: key.into(),
            target: Target::SelfUnit,
            value: Expression::TargetEnergy {
                target: Target::SelfUnit,
            },
        };
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(
                hero,
                BattleEvent::EnergyGained,
                vec![
                    read("first_gain"),
                    Effect::SetHpFraction {
                        fraction: 0.5,
                        target: Target::SelfUnit,
                    },
                    reapply,
                ],
            )
        });
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(
                hero,
                BattleEvent::ModifierRemoved,
                vec![read("before_notice")],
            )
        });
        let result = simulate(&s, 1).unwrap();
        let u = state(&result, hero);
        assert_eq!(u.dynamic_values[&"first_gain".into()], 3.);
        assert_eq!(u.dynamic_values[&"before_notice".into()], 10.);
        assert_eq!((u.hp, u.energy), (500., 10.));
        assert_eq!(u.modifiers.len(), 1);
        assert_eq!(u.modifiers[0].id, "cw/status/first");
    }
}

#[test]
fn source_expiration_removes_the_entire_batch_before_reactions() {
    let mut s = scenario(
        vec![unit(UnitId(0), 1.), unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 100.)]],
    );
    s.max_actions = 2;
    s.max_av = 150.;
    s.mechanics.ally_positions = (0..2)
        .map(|slot| BattlePosition::Line {
            row: BattleRow::Front,
            slot,
        })
        .collect();
    s.mechanics.register_trigger(Trigger {
        expires_on: Some(BattleEvent::TurnEnd),
        duration: 1,
        ..Trigger::new(UnitId(2), BattleEvent::ModifierRemoved, vec![count(20.)])
    });
    let apply = grouped(&mut s, "sleep", Target::AllEnemies);
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/sleep")
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .unit = TickUnit::Source;
    s.waves[0][0].actions = vec![action("sleep", vec![apply])];
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::ModifierRemoved,
        vec![
            Effect::DynamicEnergy {
                amount: front_count(TargetSide::Friendly),
                target: Target::SelfUnit,
            },
            Effect::Energy {
                amount: 2.,
                target: Target::EventSource,
            },
            Effect::Energy {
                amount: 5.,
                target: Target::EventTarget,
            },
        ],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 5.);
    close(state(&r, UnitId(1)).energy, 5.);
    close(state(&r, UnitId(2)).energy, 4.);
}

#[test]
fn removing_multiple_sources_notifies_once_per_instance_and_keeps_reapplications() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 10.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    let apply = timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    for owner in [0, 1] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(owner),
            BattleEvent::BattleStart,
            vec![apply.clone()],
        ));
    }
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(1),
            BattleEvent::ModifierRemoved,
            vec![
                Effect::Energy {
                    amount: 2.,
                    target: Target::EventSource,
                },
                Effect::Energy {
                    amount: 5.,
                    target: Target::EventTarget,
                },
                apply,
            ],
        )
    });
    s.allies[0].actions = vec![action(
        "clean",
        vec![
            Effect::RemoveModifier {
                id: "cw/status/mark".into(),
                from_any_source: true,
                target: Target::AllEnemies,
            },
            Effect::RemoveModifier {
                id: "cw/status/mark".into(),
                from_any_source: false,
                target: Target::AllEnemies,
            },
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 2.);
    close(state(&r, UnitId(1)).energy, 2.);
    let target = state(&r, UnitId(2));
    close(target.energy, 10.);
    assert_eq!(target.modifiers.len(), 1);
    assert_eq!(target.modifiers[0].source, EventId::Unit(UnitId(1)));
}

#[test]
fn transfer_commits_the_destination_before_notifying_the_original_holder() {
    let mut s = scene();
    let apply = timed_status(
        &mut s,
        "token",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.allies[0].actions = vec![action("place", vec![apply])];
    let id = String::from("cw/status/token");
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::DebuffApplied,
        vec![Effect::TransferModifier {
            id: id.clone(),
            target: Target::SelfUnit,
        }],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id,
                    target: Target::SelfUnit,
                },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::EventTarget,
                }],
                else_effects: vec![],
            }],
        )
    });
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).energy, 1.);
}

#[test]
fn phase_change_reports_only_states_cleared_by_the_new_phase() {
    for clear_modifiers in [true, false] {
        let mut s = scene();
        s.max_actions = 2;
        s.max_av = 150.;
        let apply = timed_status(
            &mut s,
            "token",
            StatusKind::Debuff,
            2,
            &[],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.allies[0].actions = vec![action(
            "strike",
            vec![apply, damage(1500., Target::AllEnemies)],
        )];
        s.mechanics.enemy_phases.insert(
            UnitId(1),
            vec![EnemyPhase {
                max_hp: 700.,
                toughness: None,
                actions: None,
                clear_modifiers,
            }],
        );
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::ModifierRemoved,
            vec![Effect::Energy {
                amount: 1.,
                target: Target::EventTarget,
            }],
        ));
        let r = simulate(&s, 1).unwrap();
        let enemy = state(&r, UnitId(1));
        close(enemy.hp, 700.);
        close(enemy.energy, if clear_modifiers { 1. } else { 0. });
    }
}

#[test]
fn expiry_closes_listener_clocks_before_refunds_reenter_dispatch() {
    let hero = UnitId(0);
    for event in [BattleEvent::TurnEnd, BattleEvent::WaveStart] {
        let results = [1, 2].map(|duration| {
            let mut s = scene();
            s.max_actions = 2;
            s.max_av = 150.;
            let buff = timed_status(
                &mut s,
                "refund",
                StatusKind::Buff,
                1,
                &[Property::LimitedHealingOnHit {
                    hits: 1,
                    full_hp_energy: 5,
                }],
                None,
                Target::SelfUnit,
            )
            .unwrap();
            let id = "cw/status/refund";
            let rule = s.mechanics.modifier_definitions.get_mut(id).unwrap();
            rule.lifetime.as_mut().unwrap().event = event;
            s.mechanics
                .register_trigger(Trigger::new(hero, BattleEvent::BattleStart, vec![buff]));
            s.mechanics.register_trigger(Trigger {
                expires_on: Some(event),
                duration,
                action: Some(id.into()),
                uses: 1,
                ..Trigger::new(hero, BattleEvent::EnergyGained, vec![count(20.)])
            });
            let result = simulate(&s, 1).unwrap();
            let unit = state(&result, hero);
            assert!(unit.modifiers.is_empty());
            unit.energy
        });
        // 一次寿命在本次回能前耗尽，两次寿命仍能响应这笔回能。
        assert_eq!(results, [5., 25.], "{event:?}");
    }
}
