//! 状态写入和回调内选人使用同一份行动轴，前一个目标的回调能改变后续接收者。
use super::*;
use BattleEvent::{BattleStart, BuffApplied, EnergyGained, ModifierRemoved};
use StatusKind::Buff;

const FIRST: UnitId = UnitId(1);
const SECOND: UnitId = UnitId(2);
const HASTE: &str = "cw/status/haste";

fn reward_first(order: TargetOrder, amount: f64) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            order,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![Effect::Energy {
            amount,
            target: Target::ContextTarget,
        }],
    }
}

fn speed_scene(rival_speed: f64, properties: &[Property]) -> (Scenario, Effect) {
    let mut s = scenario(
        vec![unit(UnitId(0), 300.)],
        vec![vec![unit(FIRST, 100.), unit(SECOND, rival_speed)]],
    );
    s.max_actions = 1;
    let haste = timed_status(&mut s, "haste", Buff, 2, properties, None, Target::SelfUnit).unwrap();
    (s, haste)
}

#[test]
fn buff_callback_and_next_effect_use_the_same_updated_speed() {
    for order in [TargetOrder::NextAction, TargetOrder::Fastest] {
        let (mut s, haste) = speed_scene(150., &[Property::SpeedAddedRatio]);
        let effects = vec![haste, reward_first(order, 10.)];
        s.mechanics
            .register_trigger(Trigger::new(FIRST, BattleStart, effects));
        s.mechanics.register_trigger(Trigger::new(
            FIRST,
            BuffApplied,
            vec![reward_first(order, 1.)],
        ));

        let result = simulate(&s, 0).unwrap();
        close(state(&result, FIRST).speed, 200.);
        close(state(&result, FIRST).energy, 11.);
        close(state(&result, SECOND).energy, 0.);
    }
}

#[test]
fn nested_stack_gain_updates_the_next_recipient() {
    let (mut s, haste) = speed_scene(250., &[Property::SpeedAddedRatio]);
    s.mechanics
        .modifier_definitions
        .get_mut(HASTE)
        .unwrap()
        .max_stacks = 2;
    let gain = Effect::AddModifierStacks {
        id: HASTE.into(),
        amount: 1,
        target: Target::SelfUnit,
        from_any_source: false,
    };
    s.mechanics
        .register_trigger(Trigger::new(FIRST, BattleStart, vec![haste]));
    let effects = vec![reward_first(TargetOrder::NextAction, 1.), gain];
    s.mechanics
        .register_trigger(Trigger::new(FIRST, BuffApplied, effects));

    // 初次施加时 200 落后于 250，内层加至 300 后反超，满层不再触发。
    let result = simulate(&s, 0).unwrap();
    close(state(&result, FIRST).speed, 300.);
    close(state(&result, FIRST).energy, 1.);
    close(state(&result, SECOND).energy, 1.);
}

#[test]
fn removal_and_replacement_refresh_speed_before_full_hp_refund() {
    let refund = Property::LimitedHealingOnHit {
        hits: 1,
        full_hp_energy: 5,
    };
    for replace in [false, true] {
        let (mut s, haste) = speed_scene(150., &[Property::SpeedAddedRatio, refund]);
        let target = Target::SelfUnit;
        let clear = if replace {
            let other = timed_status(&mut s, "other", Buff, 2, &[], None, target).unwrap();
            for id in [HASTE, "cw/status/other"] {
                let rule = s.mechanics.modifier_definitions.get_mut(id).unwrap();
                rule.stack_mode = StackMode::ReplaceGroup(7);
            }
            other
        } else {
            Effect::RemoveModifier {
                id: HASTE.into(),
                from_any_source: false,
                target,
            }
        };
        s.mechanics
            .register_trigger(Trigger::new(FIRST, BattleStart, vec![haste, clear]));
        for (event, amount) in [(EnergyGained, 1.), (ModifierRemoved, 10.)] {
            let reward = reward_first(TargetOrder::Fastest, amount);
            s.mechanics.register_trigger(Trigger {
                subject: Some(FIRST.into()),
                uses: 1,
                ..Trigger::new(FIRST, event, vec![reward])
            });
        }
        let result = simulate(&s, 0).unwrap();
        close(state(&result, FIRST).speed, 100.);
        close(state(&result, FIRST).energy, 5.);
        close(state(&result, SECOND).energy, 11.);
    }
}

const OWNER: UnitId = UnitId(0);
const SPRITE: UnitId = UnitId(2);
const BOOST: &str = "cw/status/boost";

fn sprite_scene() -> Scenario {
    let mut s = scene();
    let position = |slot| BattlePosition::Line {
        row: BattleRow::Front,
        slot,
    };
    s.mechanics.ally_positions = vec![position(0)];
    s.mechanics.memosprites.push(Memosprite {
        owner: OWNER,
        unit: unit(SPRITE, 10.),
        position: position(1),
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    let summon = Effect::SummonMemosprite { id: SPRITE };
    s.mechanics
        .register_trigger(Trigger::new(OWNER, BattleStart, vec![summon]));
    s
}

#[test]
fn team_buff_skips_a_sprite_recalled_by_the_first_recipient() {
    for stack in [false, true] {
        let mut s = sprite_scene();
        let target = Target::AllAllies;
        let buff = timed_status(
            &mut s,
            "boost",
            Buff,
            2,
            &[Property::MaxHpFlat],
            None,
            target,
        )
        .unwrap();
        let cast = if stack {
            s.mechanics
                .modifier_definitions
                .get_mut(BOOST)
                .unwrap()
                .max_stacks = 2;
            s.mechanics
                .register_trigger(Trigger::new(OWNER, BattleStart, vec![buff]));
            Effect::AddModifierStacks {
                id: BOOST.into(),
                amount: 1,
                target,
                from_any_source: false,
            }
        } else {
            buff
        };
        s.allies[0].actions = vec![action("cast", vec![cast])];
        let recall = Effect::DismissMemosprite { id: SPRITE };
        s.mechanics.register_trigger(Trigger {
            subject: Some(OWNER.into()),
            action: Some("cast".into()),
            ..Trigger::new(OWNER, BuffApplied, vec![recall])
        });
        s.mechanics.register_trigger(Trigger {
            action: Some("cast".into()),
            ..Trigger::new(OWNER, BuffApplied, vec![count(1.)])
        });

        let result = simulate(&s, 1).unwrap();
        let retired = state(&result, SPRITE);
        assert!(!retired.alive);
        assert_eq!(retired.modifiers.len(), usize::from(stack));
        let before = if stack { 1001. } else { 1000. };
        close(retired.max_hp, before);
        close(state(&result, OWNER).max_hp, before + 1.);
        close(state(&result, OWNER).energy, 1.);
    }
}

#[test]
fn removal_rechecks_the_next_holders_links_after_a_summon_callback() {
    use battle_core::mechanics::attributes::Attribute;
    let caster = UnitId(0);
    let owner = UnitId(1);
    let sprite = UnitId(3);
    let position = |slot| BattlePosition::Line {
        row: BattleRow::Front,
        slot,
    };
    for mode in [StatusLinkMode::Shared, StatusLinkMode::Copy] {
        let mut s = scenario(
            vec![unit(caster, 100.), unit(owner, 80.)],
            vec![vec![unit(UnitId(2), 1.)]],
        );
        s.max_av = 1.;
        s.mechanics.ally_positions = vec![position(0), position(1)];
        s.mechanics.memosprites.push(Memosprite {
            owner,
            unit: unit(sprite, 10.),
            position: position(2),
            dismiss_on_owner_death: true,
            currency_wars: None,
        });
        let buff = timed_status(
            &mut s,
            "boost",
            Buff,
            2,
            &[Property::MaxHpFlat, Property::Bonus(Attribute::Speed)],
            None,
            Target::AllAllies,
        )
        .unwrap();
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: sprite,
                modifier: BOOST.into(),
                direction: StatusLinkDirection::OwnerToSprite,
                mode,
            });
        let remove = Effect::RemoveModifier {
            id: BOOST.into(),
            target: Target::ParticipantRoster,
            from_any_source: false,
        };
        s.mechanics
            .register_trigger(Trigger::new(caster, BattleStart, vec![buff, remove]));
        // 开始移除时场上没有链接。第一人的回调使第二人的忆灵入场，立即接收原件。
        s.mechanics.register_trigger(Trigger {
            subject: Some(caster.into()),
            ..Trigger::new(
                owner,
                ModifierRemoved,
                vec![Effect::SummonMemosprite { id: sprite }],
            )
        });
        let observe = |target, amount| Effect::Conditional {
            condition: Condition::HasModifier {
                id: BOOST.into(),
                target,
            },
            then_effects: vec![count(amount)],
            else_effects: vec![],
        };
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::MemospriteEnter,
            vec![observe(Target::EventTarget, 1.)],
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(owner.into()),
            ..Trigger::new(
                owner,
                ModifierRemoved,
                vec![observe(Target::OwnedMemosprite, 10.)],
            )
        });
        let result = simulate(&s, 1).unwrap();
        let copy = mode == StatusLinkMode::Copy;
        close(state(&result, owner).energy, if copy { 11. } else { 1. });
        let received = state(&result, sprite);
        assert_eq!(received.modifiers.len(), usize::from(copy));
        close(received.max_hp, if copy { 1001. } else { 1000. });
        close(received.speed, if copy { 11. } else { 10. });
    }
}

#[test]
fn same_source_extension_adds_one_tick_and_one_buff_event() {
    let mut s = sprite_scene();
    s.max_av = 1.;
    let target = Target::OwnedMemosprite;
    let buff = timed_status(&mut s, "boost", Buff, 2, &[], None, target).unwrap();
    let rule = s.mechanics.modifier_definitions.get_mut(BOOST).unwrap();
    rule.stack_mode = StackMode::ExtendBySource;
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: SPRITE,
            modifier: BOOST.into(),
            direction: StatusLinkDirection::SpriteToOwner,
            mode: StatusLinkMode::Shared,
        });
    s.mechanics
        .register_trigger(Trigger::new(OWNER, BattleStart, vec![buff.clone(), buff]));
    let reward = Effect::Energy {
        amount: 1.,
        target: Target::EventSource,
    };
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        ..Trigger::new(OWNER, BuffApplied, vec![reward])
    });

    let result = simulate(&s, 1).unwrap();
    for id in [SPRITE, OWNER] {
        let modifiers = &state(&result, id).modifiers;
        assert_eq!(modifiers.len(), 1);
        assert_eq!(modifiers[0].remaining_ticks, Some(3));
    }
    close(state(&result, OWNER).energy, 2.);
}

#[test]
fn same_source_debuff_extension_notifies_with_the_original_snapshot() {
    for kind in [StatusKind::Debuff, StatusKind::Control] {
        let mut s = sprite_scene();
        s.max_av = 1.;
        let mark = timed_status(
            &mut s,
            "armor",
            kind,
            2,
            &[Property::DefenseReductionTaken],
            None,
            Target::OwnedMemosprite,
        )
        .unwrap();
        let id = "cw/status/armor";
        s.mechanics
            .modifier_definitions
            .get_mut(id)
            .unwrap()
            .stack_mode = StackMode::ExtendBySource;
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: SPRITE,
                modifier: id.into(),
                direction: StatusLinkDirection::SpriteToOwner,
                mode: StatusLinkMode::Shared,
            });
        s.mechanics
            .register_trigger(Trigger::new(OWNER, BattleStart, vec![mark.clone(), mark]));
        let key = ModifierKey::new(id);
        for (point, reward) in [(key.on_refresh(), 10.), (key.on_success(), 20.)] {
            s.mechanics
                .register_trigger(Trigger::new(OWNER, point, vec![count(reward)]));
        }
        s.mechanics.register_trigger(Trigger {
            subject: Some(SPRITE.into()),
            ..Trigger::new(
                OWNER,
                BattleEvent::DebuffApplied,
                vec![Effect::Conditional {
                    condition: Condition::All {
                        conditions: vec![
                            Condition::AppliedModifier { id: id.into() },
                            Condition::EventFlag {
                                flag: EventFlag::DefenseDownApplied,
                            },
                        ],
                    },
                    then_effects: vec![Effect::Energy {
                        amount: 1.,
                        target: Target::EventSource,
                    }],
                    else_effects: vec![],
                }],
            )
        });
        let result = simulate(&s, 1).unwrap();
        // 两次成功，一次刷新，两次负面通知。镜像跟随原件计时。
        close(state(&result, OWNER).energy, 52.);
        for holder in [SPRITE, OWNER] {
            let statuses = &state(&result, holder).modifiers;
            assert_eq!(statuses.len(), 1);
            assert_eq!(statuses[0].remaining_ticks, Some(3));
        }
    }
}

#[test]
fn unclassified_extension_updates_only_accepted_shared_mirrors() {
    for (mode, ticks) in [(StatusLinkMode::Shared, 3), (StatusLinkMode::Copy, 2)] {
        let mut s = sprite_scene();
        s.max_av = 1.;
        let mark =
            timed_status(&mut s, "boost", Buff, 2, &[], None, Target::OwnedMemosprite).unwrap();
        s.mechanics.status_rules.remove(BOOST);
        s.mechanics
            .modifier_definitions
            .get_mut(BOOST)
            .unwrap()
            .stack_mode = StackMode::ExtendBySource;
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: SPRITE,
                modifier: BOOST.into(),
                direction: StatusLinkDirection::SpriteToOwner,
                mode,
            });
        s.mechanics
            .register_trigger(Trigger::new(OWNER, BattleStart, vec![mark.clone(), mark]));
        for event in [BuffApplied, BattleEvent::DebuffApplied] {
            s.mechanics
                .register_trigger(Trigger::new(OWNER, event, vec![count(1.)]));
        }
        let result = simulate(&s, 1).unwrap();
        close(state(&result, OWNER).energy, 0.);
        for (holder, expected) in [(SPRITE, 3), (OWNER, ticks)] {
            let statuses = &state(&result, holder).modifiers;
            assert_eq!(statuses.len(), 1);
            assert_eq!(statuses[0].remaining_ticks, Some(expected));
        }
    }
}

#[test]
fn renewal_stack_callback_and_clock_step_follow_the_same_installation() {
    use battle_core::expression::Expression::Constant;
    for mode in [StatusLinkMode::Shared, StatusLinkMode::Copy] {
        for replace in [false, true] {
            let mut s = sprite_scene();
            s.max_av = 1.;
            let target = Target::SelfUnit;
            timed_status(
                &mut s,
                "boost",
                Buff,
                2,
                &[Property::MaxHpFlat],
                None,
                target,
            )
            .unwrap();
            let rule = s.mechanics.modifier_definitions.get_mut(BOOST).unwrap();
            rule.stack_mode = StackMode::ExtendBySource;
            rule.max_stacks = 3;
            s.mechanics
                .memosprite_status_links
                .push(MemospriteStatusLink {
                    memosprite: SPRITE,
                    modifier: BOOST.into(),
                    direction: StatusLinkDirection::OwnerToSprite,
                    mode,
                });
            let slot = ModifierVariable {
                source: target,
                holder: target,
                id: BOOST.into(),
                key: "value".into(),
            };
            let apply = |value, lifetime_step| Effect::ApplyModifier {
                id: BOOST.into(),
                target,
                stacks: Constant { value: 1. },
                options: Box::new(ModifierOptions {
                    variables: vec![(slot.key.clone(), Constant { value })],
                    lifetime_step,
                    ..Default::default()
                }),
            };
            let key = ModifierKey::new(BOOST);
            s.mechanics.register_trigger(Trigger::new(
                OWNER,
                key.on_refresh(),
                vec![
                    Effect::DynamicEnergy {
                        target,
                        amount: slot.read(),
                    },
                    Effect::AddModifierStacks {
                        id: BOOST.into(),
                        amount: 1,
                        target,
                        from_any_source: false,
                    },
                ],
            ));
            let mut nested = vec![
                Effect::DynamicHeal {
                    target: Target::AllAllies,
                    amount: Constant { value: 10. },
                },
                slot.set_if_defined(Constant { value: 4. }),
            ];
            if replace {
                nested.extend([
                    Effect::RemoveModifier {
                        id: BOOST.into(),
                        target,
                        from_any_source: false,
                    },
                    apply(8., None),
                ]);
            }
            s.mechanics
                .register_trigger(Trigger::new(OWNER, key.on_stack(), nested));
            let step = Some(LifetimeStep::ClockOnly);
            let mut effects = vec![
                apply(1., step),
                apply(2., step),
                Effect::DynamicEnergy {
                    target,
                    amount: slot.read(),
                },
            ];
            if mode == StatusLinkMode::Copy {
                let copy = ModifierVariable {
                    holder: Target::OwnedMemosprite,
                    ..slot.clone()
                };
                effects.push(Effect::DynamicEnergy {
                    target: copy.holder,
                    amount: copy.read(),
                });
            }
            s.mechanics
                .register_trigger(Trigger::new(OWNER, BattleStart, effects));
            let result = simulate(&s, 1).unwrap();
            let owner = state(&result, OWNER);
            let sprite = state(&result, SPRITE);
            close(owner.energy, if replace { 10. } else { 6. });
            let copy_value = if replace { 8. } else { 1. };
            let shared = mode == StatusLinkMode::Shared;
            close(sprite.energy, if shared { 0. } else { copy_value });
            // 原件和镜像先加层再治疗，撤销时上限回落至 1000。重施只恢复上限。
            // 独立副本保留治疗所得，下一次传递才接收新变量。
            for (holder, follows) in [(owner, true), (sprite, shared)] {
                let (stacks, ticks, hp) = match (follows, replace) {
                    (false, _) => (1, 2, 1001.),
                    (true, false) => (2, 1, 1002.),
                    (true, true) => (1, 2, 1000.),
                };
                assert_eq!(holder.modifiers.len(), 1);
                let mark = &holder.modifiers[0];
                assert_eq!((mark.stacks, mark.remaining_ticks), (stacks, Some(ticks)));
                close(holder.max_hp, 1000. + f64::from(stacks));
                close(holder.hp, hp);
            }
        }
    }
}
