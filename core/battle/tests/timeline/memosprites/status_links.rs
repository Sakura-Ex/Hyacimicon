//! 合成状态用于核对传递时机、来源、层数和寿命。
use super::*;
use battle_core::modifiers::{Lifetime, TickUnit};
use StatusLinkDirection::{OwnerToSprite, SpriteToOwner};
use StatusLinkMode::{Copy, Shared};

fn link(direction: StatusLinkDirection, mode: StatusLinkMode) -> MemospriteStatusLink {
    MemospriteStatusLink {
        memosprite: UnitId(2),
        modifier: "power".into(),
        direction,
        mode,
    }
}

fn remove() -> Effect {
    Effect::RemoveModifier {
        id: "power".into(),
        target: Target::SelfUnit,
        from_any_source: true,
    }
}

fn linked(mode: StatusLinkMode) -> (Scenario, Effect) {
    let mut s = scene();
    let power = stat_bonus(&mut s, "power", Property::Bonus(Attribute::Attack), 5.);
    s.mechanics
        .memosprite_status_links
        .push(link(OwnerToSprite, mode));
    s.mechanics.memosprites[0].unit.actions[0].effects = vec![strike(Scale::Attack)];
    (s, power)
}

#[test]
fn existing_and_refreshed_stacks_keep_one_original_clock() {
    for mode in [Shared, Copy] {
        let (mut s, power) = linked(mode);
        s.mechanics
            .modifier_definitions
            .get_mut("power")
            .unwrap()
            .lifetime = Some(Lifetime {
            event: BattleEvent::ActionEnd,
            unit: TickUnit::Owner,
            ticks: 2,
        });
        s.allies[0].actions[0].effects = vec![power.clone(), summon(), power, summon()];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 980.);
        let original = &state(&r, UnitId(0)).modifiers[0];
        let received = &state(&r, UnitId(2)).modifiers;
        assert_eq!(original.remaining_ticks, Some(1));
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].source, EventId::Unit(UnitId(0)));
        assert_eq!(received[0].stacks, 2);
        assert_eq!(received[0].remaining_ticks, Some(1));

        // 主人第二次行动时到期，忆灵副本等自己的第二次行动才到期。
        s.max_av = 210.;
        s.allies[0].actions[0].kind = ActionKind::Skill;
        s.allies[0].actions[0].sp_cost = 1;
        s.ally_skill_points.initial = 1;
        s.allies[0].actions.push(idle());
        s.mechanics.memosprites[0].unit.stats.speed = 150.;
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, UnitId(0)).modifiers.is_empty());
        assert_eq!(state(&r, UnitId(2)).modifiers.is_empty(), mode == Shared);
    }
}

#[test]
fn original_removal_only_withdraws_shared_effect() {
    for (mode, hp) in [(Shared, 990.), (Copy, 985.)] {
        let (mut s, power) = linked(mode);
        s.allies[0].actions[0].effects = vec![summon(), power, remove()];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, hp);
    }
}

#[test]
fn copied_status_keeps_the_original_attack_panel_after_removal() {
    use battle_core::elements::{DamageElement, Element, ElementProfile};

    let fire = Element::Fire;
    for existing in [false, true] {
        let (mut s, power) = linked(Copy);
        let boost = stat_bonus(&mut s, "boost", Property::Bonus(Attribute::Attack), 30.);
        for id in [UnitId(0), UnitId(1)] {
            s.mechanics.element_profiles.insert(
                id,
                ElementProfile {
                    damage_bonus: [(fire, 0.)].into(),
                    resistance: [(fire, 0.)].into(),
                },
            );
        }
        s.mechanics
            .modifier_damage_snapshots
            .insert("power".into(), fire);
        let element = DamageElement::Fixed { element: fire };
        let ratio = Expression::Constant { value: 1. };
        let flat = Expression::Constant { value: 0. };
        s.mechanics.modifier_triggers.insert(
            "power".into(),
            vec![ModifierTrigger {
                event: BattleEvent::Hit,
                effects: vec![
                    Effect::AdditionalDamage {
                        from_context: false,
                        scale: Scale::Attack,
                        ratio: ratio.clone(),
                        flat: flat.clone(),
                        element,
                        attack_type: AttackType::Pursued,
                        can_crit: false,
                        counts_as_hit: false,
                        target: Target::EventTarget,
                    },
                    Effect::FormulaDamage {
                        scale: Scale::Attack,
                        ratio,
                        flat,
                        element,
                        attack_type: AttackType::Dot,
                        can_crit: false,
                        final_formula: FinalFormulaType::Default,
                        nonlethal: true,
                        target: Target::EventTarget,
                    },
                ],
            }],
        );
        s.allies[0].actions[0].effects = if existing {
            vec![power, boost, summon(), remove()]
        } else {
            vec![summon(), power, boost, remove()]
        };
        s.mechanics.memosprites[0].unit.actions[0].effects = vec![damage(1., Target::AllEnemies)];
        let r = simulate(&s, 42).unwrap();
        // 施加时攻击 10，移除原件后主人攻击 40。两种同属性回调各沿用施加时的 10 点。
        close(state(&r, UnitId(1)).hp, 1000. - 1. - 10. - 10.);
    }
}

const REGEN: &str = "cw/status/regen";

fn linked_regen(mode: StatusLinkMode, stack_mode: StackMode) -> (Scenario, Effect) {
    let mut s = scene();
    s.max_actions = 1;
    s.allies[0].initial_hp = 50.;
    s.waves[0][0].stats.speed = 300.;
    let first = timed_status(
        &mut s,
        "regen",
        StatusKind::Buff,
        3,
        &[Property::LimitedHealingOnHit {
            hits: 1,
            full_hp_energy: 7,
        }],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let mark = s.mechanics.modifier_definitions.get_mut(REGEN).unwrap();
    mark.stack_mode = stack_mode;
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            modifier: REGEN.into(),
            ..link(OwnerToSprite, mode)
        });
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![summon(), first.clone(), first.clone()],
    ));
    s.waves[0][0].actions = vec![action(
        "switch",
        vec![Effect::AddModifier {
            id: REGEN.into(),
            target: Target::EnemyLowestHp,
            stacks: Expression::Constant { value: 1. },
        }],
    )];
    // 只在忆灵已经收到新实例时奖励旧施加者。
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: REGEN.into(),
                    target: Target::EventTarget,
                },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::EventSource,
                }],
                else_effects: vec![],
            }],
        )
    });
    (s, first)
}

#[test]
fn replacing_a_copy_notifies_its_old_source_and_refunds_the_full_holder_once() {
    for (mode, stack_mode, expected) in [
        (Shared, StackMode::ReplaceGlobal, (0., 0.)),
        (Copy, StackMode::AddGlobal, (0., 0.)),
        (Copy, StackMode::ReplaceGlobal, (1., 7.)),
    ] {
        let (s, _) = linked_regen(mode, stack_mode);
        let r = simulate(&s, 42).unwrap();
        let sprite = state(&r, UnitId(2));
        assert_eq!(sprite.modifiers.len(), 1);
        assert_eq!(sprite.modifiers[0].source, UnitId(1).into());
        assert_eq!((state(&r, UnitId(0)).energy, sprite.energy), expected);
        close(state(&r, UnitId(1)).energy, 0.);
    }
}

#[test]
fn delay_withdraws_shared_limits_together_and_preserves_copies() {
    for mode in [Shared, Copy] {
        for reverse in [false, true] {
            let mut s = scene();
            let mut buffs = vec![];
            for (id, delta) in [("up", 50.), ("down", -50.)] {
                buffs.push(stat_bonus(&mut s, id, Property::MaxHpFlat, delta));
                s.mechanics
                    .modifier_definitions
                    .get_mut(id)
                    .unwrap()
                    .properties
                    .push(PropertyChange {
                        property: Property::RemoveOnDelay,
                        value: Expression::Constant { value: 1. },
                    });
                s.mechanics
                    .memosprite_status_links
                    .push(MemospriteStatusLink {
                        modifier: id.into(),
                        ..link(OwnerToSprite, mode)
                    });
            }
            if reverse {
                buffs.reverse();
            }
            let mut effects = vec![summon()];
            effects.extend(buffs);
            // 先补满，排除负上限先施加时已经发生的截断。
            effects.push(Effect::SetHpFraction {
                fraction: 1.,
                target: Target::AllAllies,
            });
            s.allies[0].actions[0].effects = effects;
            s.mechanics.memosprites[0].unit.actions[0].effects = vec![Effect::Advance {
                target: Target::MemospriteOwner,
                fraction: -0.1,
            }];
            let r = simulate(&s, 42).unwrap();
            let owner = state(&r, UnitId(0));
            let sprite = state(&r, UnitId(2));
            assert!(owner.modifiers.is_empty());
            assert_eq!(sprite.modifiers.len(), if mode == Shared { 0 } else { 2 });
            assert_eq!((owner.hp, owner.max_hp), (1000., 1000.));
            assert_eq!((sprite.hp, sprite.max_hp), (100., 100.));
        }
    }
}

#[test]
fn original_and_copy_fix_their_refunds_before_the_first_copy_callback() {
    let (owner, sprite) = (UnitId(0), UnitId(2));
    for (hp, fraction, refund) in [(1000., 0.5, 7.), (500., 1., 0.)] {
        let (mut s, _) = linked_regen(Copy, StackMode::ReplaceGlobal);
        s.allies[0].initial_hp = hp;
        // 最低生命比例平局时敌人选中主人，独立副本先通知换源。
        s.mechanics.register_trigger(Trigger {
            subject: Some(sprite.into()),
            ..Trigger::new(
                owner,
                BattleEvent::ModifierRemoved,
                vec![Effect::SetHpFraction {
                    fraction,
                    target: Target::SelfUnit,
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, owner);
        assert_eq!(u.modifiers[0].source, UnitId(1).into());
        close(u.hp, 1000. * fraction);
        // 已有的副本移除监听另给旧来源一点能量。
        close(u.energy, refund + 1.);
        close(state(&r, sprite).energy, 7.);
    }
}

#[test]
fn group_replacement_limits_both_holders_and_refunds_at_the_final_hp_cap() {
    let (owner, enemy, sprite) = (UnitId(0), UnitId(1), UnitId(2));
    for (bonus, hp, max_hp, energy) in [
        (200., 1200., 1200., 8.),
        (100., 1100., 1100., 8.),
        (300., 1200., 1300., 1.),
    ] {
        let (mut s, _) = linked_regen(Shared, StackMode::ReplaceGroup(11));
        s.allies[0].stats.attack = 200.;
        s.waves[0][0].stats.attack = bonus;
        // 忆灵的生命高于主人，敌人始终选中主人换源。
        s.mechanics.memosprites[0].unit.stats.max_hp = 2000.;
        let mark = s.mechanics.modifier_definitions.get_mut(REGEN).unwrap();
        mark.properties.push(PropertyChange {
            property: Property::MaxHpFlat,
            value: Expression::Attribute {
                stat: Attribute::Attack,
                read: Read::Total,
            },
        });
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![Effect::SetHpFraction {
                fraction: 1.,
                target: Target::AllAllies,
            }],
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(owner.into()),
            ..Trigger::new(
                owner,
                BattleEvent::ModifierRemoved,
                vec![Effect::Energy {
                    amount: 1.,
                    target: Target::EventSource,
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        for (id, base, reward) in [(owner, 0., energy), (sprite, 1000., 0.)] {
            let unit = state(&r, id);
            assert_eq!(unit.modifiers.len(), 1);
            assert_eq!(unit.modifiers[0].source, enemy.into());
            close(unit.hp, hp + base);
            close(unit.max_hp, max_hp + base);
            close(unit.energy, reward);
        }
    }
}

#[test]
fn copy_replacement_preserves_a_recast_during_the_removal_callback() {
    let (mut s, first) = linked_regen(Copy, StackMode::ReplaceGlobal);
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        uses: 1,
        ..Trigger::new(UnitId(0), BattleEvent::ModifierRemoved, vec![first])
    });
    let r = simulate(&s, 42).unwrap();
    for id in [UnitId(0), UnitId(2)] {
        let marks = &state(&r, id).modifiers;
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].source, UnitId(0).into());
    }
    // 两次换源，旧施加者各得一次奖励，满血忆灵回能两次。
    close(state(&r, UnitId(0)).energy, 1.);
    close(state(&r, UnitId(1)).energy, 1.);
    close(state(&r, UnitId(2)).energy, 14.);
}

#[test]
fn removing_the_original_from_a_copy_callback_stops_the_pending_transfer() {
    let (mut s, _) = linked_regen(Copy, StackMode::ReplaceGlobal);
    let id = UnitId(3);
    s.mechanics.memosprites.push(Memosprite {
        owner: UnitId(0),
        unit: unit(id, 1.),
        position: BattlePosition::Beyond,
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: id,
            modifier: REGEN.into(),
            direction: OwnerToSprite,
            mode: Copy,
        });
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::SummonMemosprite { id }],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ModifierRemoved,
            vec![Effect::RemoveModifier {
                id: REGEN.into(),
                target: Target::SelfUnit,
                from_any_source: true,
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, UnitId(0)).modifiers.is_empty());
    assert_eq!(state(&r, UnitId(2)).modifiers[0].source, UnitId(1).into());
    // 第二只忆灵轮到时原件已失效，保留之前的独立副本。
    assert_eq!(state(&r, id).modifiers[0].source, UnitId(0).into());
    close(state(&r, id).energy, 0.);
}

#[test]
fn opposite_directions_keep_local_instances_and_do_not_relay() {
    let (mut s, power) = linked(Shared);
    s.mechanics
        .memosprite_status_links
        .push(link(SpriteToOwner, Shared));
    s.mechanics
        .modifier_definitions
        .get_mut("power")
        .unwrap()
        .stack_mode = StackMode::ReplaceGlobal;
    s.allies[0].actions[0].effects = vec![power.clone(), summon()];
    s.mechanics.memosprites[0].unit.actions[0].effects = vec![
        power,
        strike(Scale::Attack),
        remove(),
        strike(Scale::Attack),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 965.);
    for id in [UnitId(0), UnitId(2)] {
        let active = &state(&r, id).modifiers;
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].source, EventId::Unit(UnitId(0)));
    }
}

#[test]
fn recall_only_withdraws_shared_health_and_speed_from_the_retired_instance() {
    for (mode, speed, max_hp, marks) in [(Shared, 200., 100., 0), (Copy, 225., 300., 1)] {
        let (mut s, power) = linked(mode);
        let definition = s.mechanics.modifier_definitions.get_mut("power").unwrap();
        for (property, value) in [
            (Property::MaxHpFlat, 200.),
            (Property::Bonus(Attribute::Speed), 25.),
        ] {
            definition.properties.push(PropertyChange {
                property,
                value: Expression::Constant { value },
            });
        }
        s.allies[0].actions[0].effects = vec![
            power.clone(),
            summon(),
            Effect::DismissMemosprite { id: UnitId(2) },
            power,
            summon(),
        ];
        s.max_actions = 1;
        let r = simulate(&s, 42).unwrap();
        let old = &r.units[2];
        assert!(!old.alive);
        assert_eq!(old.modifiers.len(), marks);
        assert_eq!((old.speed, old.max_hp, old.hp), (speed, max_hp, 0.));
        let fresh = &r.units[3];
        close(fresh.speed, 250.);
        close(fresh.max_hp, 500.);
        close(fresh.hp, 100.);
        assert_eq!(fresh.modifiers.len(), 1);
        assert_eq!(fresh.modifiers[0].stacks, 2);
    }
}

#[test]
fn linked_speed_ratio_uses_each_holders_own_base() {
    let (mut s, power) = linked(Shared);
    s.mechanics.base_speed.insert(UnitId(0), 80.);
    s.mechanics.base_speed.insert(UnitId(2), 120.);
    s.mechanics
        .modifier_definitions
        .get_mut("power")
        .unwrap()
        .properties = vec![PropertyChange {
        property: Property::SpeedAddedRatio,
        value: Expression::Constant { value: 0.25 },
    }];
    s.max_actions = 1;
    s.allies[0].actions[0].effects = vec![power.clone(), summon(), power];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).speed, 140.);
    close(state(&r, UnitId(2)).speed, 260.);
}

#[test]
fn links_validate_references_and_reject_ambiguous_modes() {
    let (mut s, _) = linked(Shared);
    s.mechanics
        .memosprite_status_links
        .push(link(OwnerToSprite, Copy));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("duplicate memosprite status link"));
    s.mechanics.memosprite_status_links.pop();
    s.mechanics.modifier_definitions.clear();
    assert!(simulate(&s, 42).unwrap_err().contains("unknown modifier"));
    s.mechanics.memosprites.clear();
    assert!(simulate(&s, 42).unwrap_err().contains("unknown memosprite"));
}

#[test]
fn independent_links_forward_only_the_new_instance() {
    for mode in [Shared, Copy] {
        let (mut s, power) = linked(mode);
        s.mechanics
            .modifier_definitions
            .get_mut("power")
            .unwrap()
            .stack_mode = battle_core::modifiers::StackMode::Independent;
        s.allies[0].actions[0].effects = vec![summon(), power.clone(), power];
        let r = simulate(&s, 42).unwrap();
        for id in [UnitId(0), UnitId(2)] {
            assert_eq!(state(&r, id).modifiers.len(), 2);
        }
    }
}

#[test]
fn adding_stacks_updates_speed_and_only_shared_links() {
    for mode in [Shared, Copy] {
        let (mut s, power) = linked(mode);
        s.mechanics.base_speed.insert(UnitId(0), 80.);
        s.mechanics.base_speed.insert(UnitId(2), 120.);
        s.mechanics
            .modifier_definitions
            .get_mut("power")
            .unwrap()
            .properties = vec![PropertyChange {
            property: Property::SpeedAddedRatio,
            value: Expression::Constant { value: 0.25 },
        }];
        s.max_actions = 1;
        s.allies[0].actions[0].effects = vec![
            power,
            summon(),
            Effect::AddModifierStacks {
                id: "power".into(),
                amount: 1,
                from_any_source: false,
                target: Target::SelfUnit,
            },
        ];
        let r = simulate(&s, 42).unwrap();
        let owner = state(&r, UnitId(0));
        let sprite = state(&r, UnitId(2));
        assert_eq!(owner.modifiers[0].stacks, 2);
        close(owner.speed, 140.);
        assert_eq!(
            sprite.modifiers[0].stacks,
            if mode == Shared { 2 } else { 1 }
        );
        close(sprite.speed, if mode == Shared { 260. } else { 230. });
    }
}

#[test]
fn application_step_updates_the_shared_clock_and_preserves_an_independent_copy() {
    for mode in [Shared, Copy] {
        let (mut s, _) = linked(mode);
        s.max_actions = 1;
        let definition = s.mechanics.modifier_definitions.get_mut("power").unwrap();
        definition.stack_mode = StackMode::Independent;
        definition.lifetime = Some(Lifetime {
            event: BattleEvent::TurnStart,
            unit: TickUnit::Owner,
            ticks: 2,
        });
        let step = |value| Effect::ApplyModifier {
            id: "power".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::SelfUnit,
            options: Box::new(ModifierOptions {
                lifetime_step: Some(LifetimeStep::ClockOnly),
                duration_ticks: Some(Expression::Constant { value }),
                ..Default::default()
            }),
        };
        s.allies[0].actions[0].effects = vec![summon(), step(3.), step(1.)];
        let result = simulate(&s, 1).unwrap();
        let clocks = |id| {
            state(&result, id)
                .modifiers
                .iter()
                .map(|m| m.remaining_ticks)
                .collect::<Vec<_>>()
        };
        assert_eq!(clocks(UnitId(0)), [Some(2)]);
        if mode == Shared {
            assert_eq!(clocks(UnitId(2)), [Some(2)]);
        } else {
            assert_eq!(clocks(UnitId(2)), [Some(3), Some(1)]);
        }
    }
}
