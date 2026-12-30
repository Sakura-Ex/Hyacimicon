//! 免控保护的移除回调可再次施加控制、改写原件或收回忆灵。
mod delivery;
mod linked_panels;

use super::*;
use battle_core::expression::Expression;

const OWNER: UnitId = UnitId(0);
const ENEMY: UnitId = UnitId(1);
const SPRITE: UnitId = UnitId(2);
const CONTROL: &str = "cw/status/control";
const GUARD: &str = "cw/status/guard";

fn share(s: &mut Scenario, id: &str) {
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: SPRITE,
            modifier: id.into(),
            direction: StatusLinkDirection::OwnerToSprite,
            mode: StatusLinkMode::Shared,
        });
}

fn own_control(stacks: f64) -> Effect {
    Effect::AddModifier {
        id: CONTROL.into(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: stacks },
    }
}

fn control_and_guard(s: &mut Scenario) -> (Effect, Effect) {
    let control = timed_status(
        s,
        "control",
        StatusKind::Control,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .max_stacks = 2;
    let guard = timed_status(s, "guard", StatusKind::Buff, 2, &[], None, Target::SelfUnit).unwrap();
    s.mechanics.control_resists.insert(GUARD.into());
    (control, guard)
}

fn recast_guard_scene(recast: BattleEvent) -> Scenario {
    let mut s = scenario(
        vec![unit(OWNER, 10.), unit(UnitId(1), 10.)],
        vec![vec![unit(UnitId(2), 200.)]],
    );
    s.max_actions = 1;
    let team = Target::AllAllies;
    let properties: &[Property] = if recast == BattleEvent::EnergyGained {
        &[Property::LimitedHealingOnHit {
            hits: 1,
            full_hp_energy: 5,
        }]
    } else {
        &[]
    };
    let guard = timed_status(&mut s, "guard", StatusKind::Buff, 3, properties, None, team).unwrap();
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![guard.clone()],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        uses: 1,
        ..Trigger::new(OWNER, recast, vec![guard])
    });
    s
}

#[test]
fn group_guard_recast_survives_the_old_removals() {
    let ally = UnitId(1);
    for (mode, event, energy) in [
        (StackMode::Independent, BattleEvent::ModifierRemoved, 1.),
        (StackMode::AddBySource, BattleEvent::EnergyGained, 6.),
    ] {
        let mut s = recast_guard_scene(event);
        s.mechanics.control_resists.insert(GUARD.into());
        let control = timed_status(
            &mut s,
            "control",
            StatusKind::Control,
            2,
            &[],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.mechanics.register_trigger(Trigger::new(
            OWNER,
            BattleEvent::ModifierRemoved,
            vec![Effect::Energy {
                amount: 1.,
                target: Target::EventTarget,
            }],
        ));
        s.waves[0][0].actions = vec![action("control", vec![control])];
        s.mechanics
            .modifier_definitions
            .get_mut(GUARD)
            .unwrap()
            .stack_mode = mode;
        let r = simulate(&s, 1).unwrap();
        for id in [OWNER, ally] {
            let holder = state(&r, id);
            assert_eq!(holder.modifiers.len(), 1);
            assert_eq!(holder.modifiers[0].id, GUARD);
            assert_eq!(holder.modifiers[0].source, EventId::Unit(OWNER));
            close(holder.energy, energy);
        }
        // 第二人的旧通知仍可撤销首个回调重施的两份保护。
        s.mechanics.register_trigger(Trigger {
            subject: Some(ally.into()),
            uses: 1,
            ..Trigger::new(
                OWNER,
                BattleEvent::ModifierRemoved,
                vec![Effect::RevokeModifier { id: GUARD.into() }],
            )
        });
        let r = simulate(&s, 1).unwrap();
        for id in [OWNER, ally] {
            assert!(state(&r, id).modifiers.is_empty());
            close(state(&r, id).energy, 2. * energy);
        }
    }
}

#[test]
fn death_guard_covers_nested_damage_and_rejects_recast_from_spent_source() {
    let mut s = recast_guard_scene(BattleEvent::ModifierRemoved);
    s.mechanics.death_guards.insert(GUARD.into(), 0.1);
    s.allies[1].initial_hp = 10.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(40., Target::EnemyLowestHp)])];
    // 队友濒死触发整组免死。首人的移除回调尝试重施后，敌人立即对施加者造成致命伤害。
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        uses: 1,
        ..Trigger::new(
            UnitId(2),
            BattleEvent::ModifierRemoved,
            vec![damage(1100., Target::AllEnemies)],
        )
    });
    let r = simulate(&s, 1).unwrap();
    for id in [OWNER, UnitId(1)] {
        let holder = state(&r, id);
        assert!(holder.modifiers.is_empty());
        close(holder.hp, 100.);
    }
}

#[test]
fn opening_guard_survives_a_separate_damage_segment_in_the_callback() {
    let mut s = recast_guard_scene(BattleEvent::ModifierRemoved);
    s.mechanics.death_guards.insert(GUARD.into(), 0.1);
    s.allies[1].initial_hp = 10.;
    s.max_av = 1.;
    // 敌人在移除回调里自伤致死，结清内层伤害时仍须保留队友在外层的免死。
    s.waves[0].push(unit(UnitId(3), 10.));
    let enemy = UnitId(2);
    s.mechanics.register_trigger(Trigger::new(
        enemy,
        BattleEvent::BattleStart,
        vec![damage(40., Target::EnemyLowestHp)],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        uses: 1,
        ..Trigger::new(
            enemy,
            BattleEvent::ModifierRemoved,
            vec![damage(1100., Target::SelfUnit)],
        )
    });
    let r = simulate(&s, 1).unwrap();
    assert!(!state(&r, enemy).alive);
    close(state(&r, UnitId(1)).hp, 100.);
}

#[test]
fn guard_resists_nested_control_until_the_action_ends() {
    let mut s = scenario(vec![unit(OWNER, 10.)], vec![vec![unit(ENEMY, 200.)]]);
    let (control, guard) = control_and_guard(&mut s);
    s.mechanics
        .register_trigger(Trigger::new(OWNER, BattleEvent::BattleStart, vec![guard]));
    s.mechanics.register_trigger(Trigger::new(
        ENEMY,
        BattleEvent::ModifierRemoved,
        vec![Effect::Conditional {
            condition: Condition::RemovedModifier { id: GUARD.into() },
            then_effects: vec![count(1.), control.clone()],
            else_effects: vec![],
        }],
    ));
    s.waves[0][0].actions = vec![action("control", vec![control.clone(), control])];
    s.max_actions = 1;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, ENEMY).energy, 1.);
    assert!(state(&r, OWNER).modifiers.is_empty());

    s.max_actions = 2;
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, OWNER).modifiers[0].id, CONTROL);
}

fn global_control_scene(first_source: UnitId) -> Scenario {
    // 两只忆灵先接收一层控制，只有第一只在敌人叠层时有免控保护。
    let mut s = shared_control_scene();
    let control = s.mechanics.modifier_definitions.get_mut(CONTROL).unwrap();
    control.stack_mode = StackMode::AddGlobal;
    control.max_stacks = 2;
    control
        .properties
        .push(battle_core::modifiers::PropertyChange {
            property: Property::MaxHpFlat,
            value: Expression::Constant { value: 1. },
        });
    let opening = if first_source == OWNER {
        vec![own_control(1.)]
    } else {
        s.waves[0][0].actions[0].effects.clone()
    };
    s.mechanics.register_trigger_at(
        -1,
        Trigger::new(first_source, BattleEvent::BattleStart, opening),
    );
    s
}

#[test]
fn replacing_global_control_notifies_only_for_the_original_even_when_a_mirror_resists() {
    for (mode, expected) in [(StackMode::ReplaceGlobal, 1.), (StackMode::AddGlobal, 0.)] {
        let mut s = global_control_scene(OWNER);
        s.mechanics
            .modifier_definitions
            .get_mut(CONTROL)
            .unwrap()
            .stack_mode = mode;
        s.mechanics.register_trigger(Trigger::new(
            OWNER,
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::RemovedModifier { id: CONTROL.into() },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::EventSource,
                }],
                else_effects: vec![],
            }],
        ));
        let result = simulate(&s, 1).unwrap();
        close(state(&result, OWNER).energy, expected);
        assert!(state(&result, SPRITE).modifiers.is_empty());
        for id in [OWNER, UnitId(3)] {
            let holder = state(&result, id);
            assert_eq!(holder.modifiers.len(), 1);
            assert_eq!(holder.modifiers[0].source, ENEMY.into());
        }
    }
}

fn grouped_control_scene() -> Scenario {
    let mut s = global_control_scene(OWNER);
    let control = s.mechanics.modifier_definitions.get_mut(CONTROL).unwrap();
    control.stack_mode = StackMode::ReplaceGroup(7);
    let guard = s.mechanics.modifier_definitions.get_mut(GUARD).unwrap();
    guard
        .properties
        .push(battle_core::modifiers::PropertyChange {
            property: Property::LimitedHealingOnHit {
                hits: 1,
                full_hp_energy: 7,
            },
            value: Expression::Constant { value: 1. },
        });
    s
}

fn protected_pair(first: UnitId, next: UnitId) -> Scenario {
    let mut s = grouped_control_scene();
    // 两只忆灵持有同一来源的保护，主人允许敌人换掉自己的原件。
    s.mechanics.triggers[0].effects = vec![
        Effect::SummonMemosprite { id: first },
        Effect::SummonMemosprite { id: next },
        Effect::AddModifier {
            id: GUARD.into(),
            target: Target::AllAllies,
            stacks: Expression::Constant { value: 1. },
        },
        Effect::RemoveModifier {
            id: GUARD.into(),
            target: Target::SelfUnit,
            from_any_source: false,
        },
    ];
    s
}

#[test]
fn group_guard_refunds_both_rejected_mirrors_in_either_entry_order() {
    let second = UnitId(3);
    let refunds = [[SPRITE, second], [second, SPRITE]].map(|[first, next]| {
        let s = protected_pair(first, next);
        let r = simulate(&s, 1).unwrap();
        assert_eq!(state(&r, OWNER).modifiers[0].source, ENEMY.into());
        [SPRITE, second].map(|id| {
            let sprite = state(&r, id);
            assert!(sprite.modifiers.is_empty());
            assert_eq!((sprite.hp, sprite.max_hp), (1000., 1000.));
            sprite.energy
        })
    });
    assert_eq!(refunds, [[7., 7.]; 2]);
}

#[test]
fn group_guard_refunds_use_hp_before_the_first_holders_callbacks() {
    let second = UnitId(3);
    let results = [
        (BattleEvent::EnergyGained, 1000., own_control(1.)),
        (
            BattleEvent::ModifierRemoved,
            800.,
            Effect::SetHpFraction {
                fraction: 1.,
                target: Target::AllAllies,
            },
        ),
    ]
    .map(|(event, hp, reaction)| {
        let mut s = protected_pair(SPRITE, second);
        s.mechanics.memosprites[1].unit.initial_hp = hp;
        s.mechanics.register_trigger(Trigger {
            subject: Some(SPRITE.into()),
            uses: 1,
            ..Trigger::new(OWNER, event, vec![reaction])
        });
        let r = simulate(&s, 1).unwrap();
        close(state(&r, SPRITE).energy, 7.);
        let next = state(&r, second);
        (next.hp, next.max_hp, next.energy)
    });
    // 撤镜时分别为 1000/1000 和 800/1000。重施上限或补满生命都发生在撤镜后。
    assert_eq!(results, [(1000., 1001., 7.), (1000., 1000., 0.)]);
}

#[test]
fn group_guard_refund_sees_the_new_owner_cap_and_preserves_the_next_mirror() {
    let mut s = grouped_control_scene();
    let second = UnitId(3);
    let new = timed_status(
        &mut s,
        "new",
        StatusKind::Control,
        2,
        &[Property::MaxHpFlat],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.waves[0][0].actions = vec![action("switch", vec![new])];
    for (id, value) in [(CONTROL, 100.), ("cw/status/new", 200.)] {
        let mark = s.mechanics.modifier_definitions.get_mut(id).unwrap();
        mark.stack_mode = StackMode::ReplaceGroup(7);
        mark.properties[0].value = Expression::Constant { value };
    }
    for mut link in s.mechanics.memosprite_status_links.clone() {
        link.modifier = "cw/status/new".into();
        s.mechanics.memosprite_status_links.push(link);
    }
    s.mechanics.memosprite_inheritance.insert(
        second,
        vec![MemospriteInheritance {
            stat: InheritedStat::MaxHp,
            mode: InheritanceMode::Dynamic,
            ratio: 0.5,
        }],
    );
    // 回能时主人临时改变上限，触发一次嵌套的生命继承刷新。
    let pulse = timed_status(
        &mut s,
        "pulse",
        StatusKind::Buff,
        2,
        &[Property::MaxHpFlat],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.triggers[0].effects.extend([
        Effect::SetHpFraction {
            fraction: 1.,
            target: Target::AllAllies,
        },
        Effect::SetHpFraction {
            fraction: 0.5,
            target: Target::SelfUnit,
        },
    ]);
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::EnergyGained,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: "cw/status/new".into(),
                    target: Target::SelfUnit,
                },
                then_effects: vec![
                    Effect::SetHpFraction {
                        fraction: 1.,
                        target: Target::SelfUnit,
                    },
                    pulse,
                    Effect::RevokeModifier {
                        id: "cw/status/pulse".into(),
                    },
                ],
                else_effects: vec![],
            }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    let owner = state(&r, OWNER);
    let accepted = state(&r, second);
    close(state(&r, SPRITE).energy, 7.);
    assert_eq!((owner.hp, owner.max_hp), (1200., 1200.));
    // 第二只从 1000 + 550 + 100 换到 1000 + 600 + 200，保留原生命。
    assert_eq!((accepted.hp, accepted.max_hp), (1650., 1800.));
    assert_eq!(accepted.modifiers[0].source, ENEMY.into());
}

#[test]
fn guard_and_rejected_mirror_lose_offsetting_limits_together() {
    for (before, after, refund) in [(1., 0.5, 5.), (0.5, 1., 0.)] {
        let mut s = grouped_control_scene();
        // 忆灵的共享控制加一，保护减一。拒收时两者同时撤下，仍为满血。
        s.mechanics
            .modifier_definitions
            .get_mut(GUARD)
            .unwrap()
            .properties
            .push(battle_core::modifiers::PropertyChange {
                property: Property::MaxHpFlat,
                value: Expression::Constant { value: -1. },
            });
        s.mechanics
            .modifier_definitions
            .get_mut(CONTROL)
            .unwrap()
            .properties
            .push(battle_core::modifiers::PropertyChange {
                property: Property::LimitedHealingOnHit {
                    hits: 1,
                    full_hp_energy: 5,
                },
                value: Expression::Constant { value: 1. },
            });
        // 补满忆灵，最低生命比例平局时敌人选中主人。保护回能的回调再改变主人生命。
        s.mechanics.triggers[0].effects.push(Effect::SetHpFraction {
            fraction: 1.,
            target: Target::AllAllies,
        });
        s.mechanics.triggers[0].effects.push(Effect::SetHpFraction {
            fraction: before,
            target: Target::SelfUnit,
        });
        s.mechanics.register_trigger(Trigger {
            subject: Some(SPRITE.into()),
            uses: 1,
            ..Trigger::new(
                OWNER,
                BattleEvent::EnergyGained,
                vec![Effect::SetHpFraction {
                    fraction: after,
                    target: Target::SelfUnit,
                }],
            )
        });
        let r = simulate(&s, 1).unwrap();
        let sprite = state(&r, SPRITE);
        assert_eq!(
            (sprite.hp, sprite.max_hp, sprite.energy),
            (1000., 1000., 7.)
        );
        let owner = state(&r, OWNER);
        assert_eq!(owner.modifiers[0].source, ENEMY.into());
        close(owner.hp, 1001. * after);
        close(owner.energy, refund);
    }
}

#[test]
fn rejected_group_mirror_updates_hp_before_the_guard_refund_and_recast() {
    let mut s = grouped_control_scene();
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        uses: 1,
        ..Trigger::new(OWNER, BattleEvent::EnergyGained, vec![own_control(1.)])
    });
    let r = simulate(&s, 1).unwrap();
    // 拒收时从 1000/1001 回到满血，回能引发重施。外层传递应保留重施的来源。
    close(state(&r, SPRITE).energy, 7.);
    for id in [OWNER, SPRITE, UnitId(3)] {
        let unit = state(&r, id);
        close(unit.max_hp, 1001.);
        assert_eq!(unit.modifiers.len(), 1);
        assert_eq!(unit.modifiers[0].source, OWNER.into());
    }
}

#[test]
fn resisted_source_change_withdraws_the_shared_control_but_keeps_the_copy() {
    for mode in [StatusLinkMode::Shared, StatusLinkMode::Copy] {
        let mut s = global_control_scene(OWNER);
        s.mechanics.memosprite_status_links[0].mode = mode;
        let r = simulate(&s, 1).unwrap();
        for id in [OWNER, UnitId(3)] {
            let marks = &state(&r, id).modifiers;
            assert_eq!(marks.len(), 1);
            assert_eq!(marks[0].source, EventId::Unit(ENEMY));
            assert_eq!(marks[0].stacks, 2);
        }
        let sprite = state(&r, SPRITE);
        if mode == StatusLinkMode::Shared {
            assert!(sprite.modifiers.is_empty(), "{:?}", sprite.modifiers);
            close(sprite.max_hp, 1000.);
        } else {
            assert_eq!(sprite.modifiers.len(), 1);
            assert_eq!(sprite.modifiers[0].source, EventId::Unit(OWNER));
            assert_eq!(sprite.modifiers[0].stacks, 1);
            close(sprite.max_hp, 1001.);
        }
    }
}

#[test]
fn resisted_refresh_keeps_the_previously_received_stack() {
    let r = simulate(&global_control_scene(ENEMY), 1).unwrap();
    let protected = &state(&r, SPRITE).modifiers;
    assert_eq!(protected.len(), 1);
    assert_eq!(protected[0].source, EventId::Unit(ENEMY));
    assert_eq!(protected[0].stacks, 1);
    assert_eq!(state(&r, OWNER).modifiers[0].stacks, 2);
}

#[test]
fn resisted_refresh_keeps_accepted_stacks_when_clocks_sync() {
    let mut s = global_control_scene(ENEMY);
    s.max_av = 150.;
    s.max_actions = 3;
    // 敌人回合结束时只同步。主人也完成回合时，所有共享实例的寿命扣一次。
    for (speed, remaining) in [(10., 2), (80., 1)] {
        s.allies[0].stats.speed = speed;
        let r = simulate(&s, 1).unwrap();
        for (id, stacks) in [(OWNER, 2), (SPRITE, 1), (UnitId(3), 2)] {
            let holder = state(&r, id);
            assert_eq!(holder.modifiers.len(), 1);
            assert_eq!(holder.modifiers[0].stacks, stacks);
            assert_eq!(holder.modifiers[0].remaining_ticks, Some(remaining));
            close(holder.max_hp, 1000. + f64::from(stacks));
        }
    }

    // 下一次成功传递时重新接收原件的层数和完整寿命。
    s.allies[0].stats.speed = 80.;
    s.max_av = 225.;
    let r = simulate(&s, 1).unwrap();
    let sprite = state(&r, SPRITE);
    assert_eq!(sprite.modifiers[0].stacks, 2);
    assert_eq!(sprite.modifiers[0].remaining_ticks, Some(2));
    close(sprite.max_hp, 1002.);

    s.max_av = 150.;
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .ticks = 1;
    let r = simulate(&s, 1).unwrap();
    for id in [OWNER, SPRITE, UnitId(3)] {
        assert!(state(&r, id).modifiers.is_empty());
        close(state(&r, id).max_hp, 1000.);
    }
}

fn by_source_control_scene() -> Scenario {
    let mut s = global_control_scene(ENEMY);
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .stack_mode = StackMode::AddBySource;
    s.mechanics.register_trigger_at(
        -1,
        Trigger::new(OWNER, BattleEvent::BattleStart, vec![own_control(1.)]),
    );
    s
}

fn gain_control_stacks(from_any_source: bool, amount: u32) -> Effect {
    Effect::AddModifierStacks {
        id: CONTROL.into(),
        amount,
        target: Target::SelfUnit,
        from_any_source,
    }
}

fn after_enemy_control(s: &mut Scenario, effects: Vec<Effect>) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        action: Some("control".into()),
        ..Trigger::new(OWNER, BattleEvent::DebuffApplied, effects)
    });
}

fn check_control_stacks(result: &BattleResult, id: UnitId, owner: &[u32], enemy: &[u32]) {
    let holder = state(result, id);
    for (source, expected) in [(OWNER, owner), (ENEMY, enemy)] {
        let stacks: Vec<_> = holder
            .modifiers
            .iter()
            .filter(|m| m.id == CONTROL && m.source == EventId::Unit(source))
            .map(|m| m.stacks)
            .collect();
        assert_eq!(stacks, expected, "holder {id:?}, source {source:?}");
    }
    let total: u32 = owner.iter().chain(enemy).sum();
    close(holder.max_hp, 1000. + f64::from(total));
}

#[test]
fn adding_own_stacks_preserves_resistance_to_another_source() {
    for gain in [false, true] {
        let mut s = by_source_control_scene();
        if gain {
            after_enemy_control(&mut s, vec![gain_control_stacks(false, 1)]);
        }
        let result = simulate(&s, 1).unwrap();
        let own = if gain { 2 } else { 1 };
        check_control_stacks(&result, OWNER, &[own], &[2]);
        check_control_stacks(&result, SPRITE, &[own], &[1]);
        check_control_stacks(&result, UnitId(3), &[own], &[2]);
    }
}

#[test]
fn adding_all_sources_shares_only_the_gain_below_each_cap() {
    for cap in [2, 3] {
        let mut s = by_source_control_scene();
        s.mechanics
            .modifier_definitions
            .get_mut(CONTROL)
            .unwrap()
            .max_stacks = cap;
        after_enemy_control(&mut s, vec![gain_control_stacks(true, u32::MAX)]);
        let result = simulate(&s, 1).unwrap();
        check_control_stacks(&result, OWNER, &[cap], &[cap]);
        check_control_stacks(&result, SPRITE, &[cap], &[cap - 1]);
        check_control_stacks(&result, UnitId(3), &[cap], &[cap]);
    }
}

#[test]
fn removing_own_stacks_keeps_the_resisted_gap_until_the_next_accepted_refresh() {
    let mut s = by_source_control_scene();
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .max_stacks = 3;
    after_enemy_control(
        &mut s,
        vec![
            gain_control_stacks(true, 1),
            Effect::RemoveModifier {
                id: CONTROL.into(),
                target: Target::SelfUnit,
                from_any_source: false,
            },
        ],
    );
    s.allies[0].stats.speed = 80.;
    s.max_actions = 3;
    // 主人回合结束时同步寿命。敌人下一次成功刷新时，第一只忆灵才接收完整层数。
    for (limit, protected, ticks) in [(150., 2, 1), (225., 3, 2)] {
        s.max_av = limit;
        let result = simulate(&s, 1).unwrap();
        for (id, stacks) in [(OWNER, 3), (SPRITE, protected), (UnitId(3), 3)] {
            check_control_stacks(&result, id, &[], &[stacks]);
            assert_eq!(state(&result, id).modifiers[0].remaining_ticks, Some(ticks));
        }
    }
}

#[test]
fn direct_gain_skips_a_resisted_replacement_from_the_same_source() {
    let mut s = global_control_scene(ENEMY);
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .stack_mode = StackMode::ReplaceBySource;
    after_enemy_control(&mut s, vec![gain_control_stacks(true, 1)]);
    let result = simulate(&s, 1).unwrap();
    check_control_stacks(&result, OWNER, &[], &[2]);
    check_control_stacks(&result, SPRITE, &[], &[1]);
    check_control_stacks(&result, UnitId(3), &[], &[2]);
}

#[test]
fn independent_stacks_follow_each_accepted_original() {
    let mut s = global_control_scene(ENEMY);
    let control = s.mechanics.modifier_definitions.get_mut(CONTROL).unwrap();
    control.stack_mode = StackMode::Independent;
    control.max_stacks = 3;
    // 先接收同源的两个实例，第二个已满层。第一只忆灵抵抗行动中新施加的第三个实例。
    let full = Effect::AddModifier {
        id: CONTROL.into(),
        stacks: Expression::Constant { value: 3. },
        target: Target::EnemyLowestHp,
    };
    s.mechanics.register_trigger_at(
        -1,
        Trigger::new(ENEMY, BattleEvent::BattleStart, vec![full]),
    );
    after_enemy_control(&mut s, vec![gain_control_stacks(true, 1)]);
    let result = simulate(&s, 1).unwrap();
    check_control_stacks(&result, OWNER, &[], &[2, 3, 2]);
    check_control_stacks(&result, SPRITE, &[], &[2, 3]);
    check_control_stacks(&result, UnitId(3), &[], &[2, 3, 2]);
}

#[test]
fn sprite_gain_updates_its_own_link_without_relaying_the_owners_mirror() {
    let mut s = by_source_control_scene();
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: SPRITE,
            modifier: CONTROL.into(),
            direction: StatusLinkDirection::SpriteToOwner,
            mode: StatusLinkMode::Shared,
        });
    // 忆灵本地和主人共享给它的状态同名同源。只有本地实例能加层并反向共享。
    let target = Target::OwnedMemosprite;
    after_enemy_control(
        &mut s,
        vec![
            Effect::AddModifier {
                id: CONTROL.into(),
                target,
                stacks: Expression::Constant { value: 1. },
            },
            Effect::AddModifierStacks {
                id: CONTROL.into(),
                amount: 1,
                target,
                from_any_source: false,
            },
        ],
    );
    let result = simulate(&s, 1).unwrap();
    check_control_stacks(&result, OWNER, &[1, 2], &[2]);
    check_control_stacks(&result, SPRITE, &[1, 2], &[1]);
    check_control_stacks(&result, UnitId(3), &[1], &[2]);
}

#[test]
fn revoking_another_source_during_resistance_keeps_the_accepted_stack() {
    let mut s = by_source_control_scene();
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::ModifierRemoved,
            vec![Effect::RevokeModifier { id: CONTROL.into() }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    let sprite = state(&r, SPRITE);
    assert_eq!(sprite.modifiers.len(), 1);
    assert_eq!(sprite.modifiers[0].source, EventId::Unit(ENEMY));
    assert_eq!(sprite.modifiers[0].stacks, 1);
    close(sprite.max_hp, 1001.);
}

#[test]
fn source_change_keeps_the_control_reapplied_during_guard_removal() {
    let mut s = global_control_scene(OWNER);
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        ..Trigger::new(OWNER, BattleEvent::ModifierRemoved, vec![own_control(1.)])
    });
    let r = simulate(&s, 1).unwrap();
    for id in [OWNER, SPRITE, UnitId(3)] {
        let marks = &state(&r, id).modifiers;
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].source, EventId::Unit(OWNER));
        assert_eq!(marks[0].stacks, 2);
    }
}

#[test]
fn resistance_stays_with_the_recalled_sprite_during_source_change() {
    let mut s = global_control_scene(OWNER);
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::ModifierRemoved,
            vec![
                Effect::DismissMemosprite { id: SPRITE },
                Effect::SummonMemosprite { id: SPRITE },
            ],
        )
    });
    let r = simulate(&s, 1).unwrap();
    assert!(!state(&r, SPRITE).alive);
    assert!(state(&r, SPRITE).modifiers.is_empty());
    let fresh = state(&r, UnitId(4));
    assert_eq!(fresh.modifiers.len(), 1);
    assert_eq!(fresh.modifiers[0].source, EventId::Unit(ENEMY));
    assert_eq!(fresh.modifiers[0].stacks, 2);
    close(fresh.max_hp, 1002.);
}

fn on_guard_removed(effects: Vec<Effect>) -> Scenario {
    let mut s = scene();
    s.max_av = 1.;
    s.mechanics.memosprites.push(Memosprite {
        owner: OWNER,
        unit: unit(SPRITE, 10.),
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    let (control, guard) = control_and_guard(&mut s);
    share(&mut s, GUARD);
    share(&mut s, CONTROL);
    // 主人先后持有敌方和自己的控制。忆灵先接收保护，再抵抗敌方的那一份。
    s.mechanics
        .register_trigger(Trigger::new(ENEMY, BattleEvent::BattleStart, vec![control]));
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![
            own_control(1.),
            guard,
            Effect::SummonMemosprite { id: SPRITE },
        ],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::RemovedModifier { id: GUARD.into() },
                then_effects: effects,
                else_effects: vec![],
            }],
        )
    });
    s
}

#[test]
fn entry_skips_removed_original_and_keeps_its_replacement() {
    for reapply in [true, false] {
        let mut effects = vec![Effect::RemoveModifier {
            id: CONTROL.into(),
            target: Target::SelfUnit,
            from_any_source: false,
        }];
        if reapply {
            effects.push(own_control(2.));
        }
        let s = on_guard_removed(effects);
        let r = simulate(&s, 1).unwrap();
        let received = &state(&r, SPRITE).modifiers;
        assert_eq!(received.len(), usize::from(reapply));
        if reapply {
            assert_eq!(received[0].id, CONTROL);
            assert_eq!(received[0].source, EventId::Unit(OWNER));
            assert_eq!(received[0].stacks, 2);
        }
    }
}

#[test]
fn entry_reads_stack_changes_on_a_surviving_original() {
    let s = on_guard_removed(vec![gain_control_stacks(false, 1)]);
    let r = simulate(&s, 1).unwrap();
    let received = &state(&r, SPRITE).modifiers;
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].source, EventId::Unit(OWNER));
    assert_eq!(received[0].stacks, 2);
}

fn recall_during_entry(resummon: bool) -> Scenario {
    use battle_core::modifiers::CurrencyWarsProperty::FrontStrengthBonus;

    let mut s = on_guard_removed(vec![Effect::DismissMemosprite { id: SPRITE }]);
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.memosprites[0].currency_wars = Some(CurrencyWarsPanel {
        reductions: vec![0.25],
        ..Default::default()
    });
    // 这条链接排在控制之后，只有完成入场的实例才能获得它。
    let bonus = timed_status(
        &mut s,
        "bonus",
        StatusKind::Buff,
        2,
        &[Property::MaxHpFlat],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    share(&mut s, "cw/status/bonus");
    s.mechanics.register_trigger_at(
        -1,
        Trigger::new(OWNER, BattleEvent::BattleStart, vec![bonus]),
    );
    // 退场时主人才获得强度增幅，只有重召实例的入场快照包含它。
    s.mechanics.memosprite_inheritance.insert(
        SPRITE,
        vec![MemospriteInheritance {
            stat: InheritedStat::CurrencyWars(InheritedCurrencyWarsStat::FrontStrengthBonus),
            mode: InheritanceMode::Snapshot,
            ratio: 1.,
        }],
    );
    let gain = war_buff(&mut s, "gain", &[(FrontStrengthBonus, 0.5)]);
    let mut exit = vec![count(10.), gain];
    if resummon {
        exit.push(Effect::SummonMemosprite { id: SPRITE });
    }
    s.mechanics
        .register_trigger(Trigger::new(OWNER, BattleEvent::MemospriteExit, exit));
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::MemospriteEnter,
        vec![
            count(1.),
            Effect::Conditional {
                condition: Condition::HasModifier {
                    id: "cw/status/bonus".into(),
                    target: Target::EventTarget,
                },
                then_effects: vec![Effect::Energy {
                    amount: 2.,
                    target: Target::EventTarget,
                }],
                else_effects: vec![],
            },
        ],
    ));
    s
}

#[test]
fn recall_stops_binding_but_preserves_the_retired_panel() {
    for resummon in [false, true] {
        let r = simulate(&recall_during_entry(resummon), 1).unwrap();
        let old = state(&r, SPRITE);
        assert!(!old.alive);
        assert_eq!(old.unconverted_strength, Some(100.));
        assert!(old.modifiers.is_empty(), "{:?}", old.modifiers);
        close(old.max_hp, 1000.);
        close(old.damage_reduction, 0.25);
        close(old.energy, 0.);
        close(state(&r, OWNER).energy, if resummon { 11. } else { 10. });
        if resummon {
            let new = state(&r, UnitId(3));
            assert!(new.alive);
            assert_eq!(new.unconverted_strength, Some(150.));
            close(new.damage_reduction, 0.25);
            close(new.energy, 2.);
            close(new.max_hp, 1001.);
            assert_eq!(new.modifiers.len(), 3);
        }
    }
}

#[test]
fn recall_keeps_hp_from_a_copy_received_before_the_interruption() {
    let mut s = recall_during_entry(false);
    // 把生命增益作为第一条复制链接，退场时已接收的副本仍在。
    let links = &mut s.mechanics.memosprite_status_links;
    links.rotate_right(1);
    links[0].mode = StatusLinkMode::Copy;
    let r = simulate(&s, 1).unwrap();
    let old = state(&r, SPRITE);
    assert!(!old.alive);
    assert_eq!(old.modifiers.len(), 1);
    assert_eq!(old.modifiers[0].id, "cw/status/bonus");
    close(old.max_hp, 1001.);
    close(old.hp, 0.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn nested_resummon_reports_exit_then_only_the_new_entry() {
    let r = battle_core::diagnostics::simulate(&recall_during_entry(true), 1, true).unwrap();
    let boundaries: Vec<_> = r
        .events
        .iter()
        .filter(|e| matches!(e.kind.as_str(), "memosprite_enter" | "memosprite_exit"))
        .map(|e| (e.kind.as_str(), e.actor.clone()))
        .collect();
    assert_eq!(
        boundaries,
        [
            ("memosprite_exit", EventId::Unit(SPRITE)),
            ("memosprite_enter", EventId::Unit(UnitId(3))),
        ]
    );
}
