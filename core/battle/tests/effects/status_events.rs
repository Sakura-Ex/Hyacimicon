use crate::common::*;
use battle_core::{
    engine::simulate,
    model::*,
    modifiers::{Property, StackMode},
};
fn scene() -> Scenario {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s
}
fn count(amount: f64) -> Effect {
    Effect::Energy {
        amount,
        target: Target::SelfUnit,
    }
}
#[test]
fn debuff_matches_only_the_written_instance() {
    let mut s = scene();
    let mut effects = vec![];
    for (key, kind) in [
        ("ice", StatusKind::Control),
        ("armor", StatusKind::Debuff),
        ("frost", StatusKind::Control),
    ] {
        effects.push(timed_status(&mut s, key, kind, 2, &[], None, Target::AllEnemies).unwrap());
        if kind == StatusKind::Control {
            s.mechanics
                .modifier_definitions
                .get_mut(&format!("cw/status/{key}"))
                .unwrap()
                .stack_mode = StackMode::ReplaceGroup(7);
        }
    }
    s.allies[0].actions = vec![action("apply", effects)];
    for (condition, amount) in [
        (
            Condition::AppliedModifier {
                id: "cw/status/ice".into(),
            },
            10.,
        ),
        (Condition::AppliedModifierGroup { group: 7 }, 1.),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::DebuffApplied,
            vec![Effect::Conditional {
                condition,
                then_effects: vec![count(amount)],
                else_effects: vec![],
            }],
        ));
    }
    close(state(&simulate(&s, 1).unwrap(), UnitId(0)).energy, 12.);
}
#[test]
fn blocked_healing_emits_no_heal_and_recovers_on_release() {
    let mut s = scene();
    s.allies[0].initial_hp = 500.;
    let target = Target::SelfUnit;
    let block = timed_status(
        &mut s,
        "block",
        StatusKind::Debuff,
        2,
        &[Property::Restrict(Permission::ReceiveHealing)],
        None,
        target,
    )
    .unwrap();
    let heal = Effect::Heal {
        scale: Scale::MaxHp,
        ratio: 0.,
        flat: 100.,
        target,
    };
    s.allies[0].actions = vec![action(
        "heal",
        vec![
            block,
            heal.clone(),
            Effect::RemoveModifier {
                id: "cw/status/block".into(),
                from_any_source: true,
                target,
            },
            heal,
        ],
    )];
    s.mechanics
        .register_trigger(Trigger::new(UnitId(0), BattleEvent::Heal, vec![count(1.)]));
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(0));
    close(u.hp, 600.);
    close(u.energy, 1.);
}

#[test]
fn restriction_also_blocks_an_already_running_heal() {
    let mut s = scene();
    s.allies[0].initial_hp = 500.;
    s.max_actions = 2;
    let target = Target::SelfUnit;
    let regen = timed_status(
        &mut s,
        "regen",
        StatusKind::Buff,
        3,
        &[Property::PeriodicHealing],
        None,
        target,
    )
    .unwrap();
    let block = timed_status(
        &mut s,
        "blocked",
        StatusKind::Debuff,
        3,
        &[Property::Restrict(Permission::ReceiveHealing)],
        None,
        target,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/regen")
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .event = BattleEvent::NormalTurnStartEnd;
    s.allies[0].actions = vec![action("regen", vec![regen.clone()])];
    assert!(state(&simulate(&s, 1).unwrap(), UnitId(0)).hp > 500.);
    s.allies[0].actions = vec![action("regen", vec![regen, block])];
    close(state(&simulate(&s, 1).unwrap(), UnitId(0)).hp, 500.);
}

#[test]
fn restraint_blocks_healing_until_the_captor_breaks() {
    let mut s = scene();
    s.allies[0].initial_hp = 500.;
    s.allies[0].stats.speed = 60.;
    s.waves[0][0].stats.speed = 100.;
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 10.);
    s.mechanics.max_toughness.insert(UnitId(1), 10.);
    let hold = s.register_restraint().unwrap();
    s.waves[0][0].actions = vec![action(
        "hold",
        vec![
            Effect::SelectNextEnemy {
                target: Target::EnemyRandomTaunt,
            },
            hold,
        ],
    )];
    let heal = Effect::Heal {
        scale: Scale::MaxHp,
        ratio: 0.,
        flat: 100.,
        target: Target::SelfUnit,
    };
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ActionEnd,
            vec![
                heal.clone(),
                Effect::Toughness {
                    amount: 20.,
                    target: Target::AllEnemies,
                },
                heal,
            ],
        )
    });
    let r = simulate(&s, 1).unwrap();
    assert!(state(&r, UnitId(1)).toughness_broken);
    close(state(&r, UnitId(0)).hp, 600.);
}

#[test]
fn buff_application_refresh_and_actual_stack_gain_keep_source_and_recipient() {
    let mut s = scene();
    let target = Target::AllEnemies;
    let apply = timed_status(&mut s, "boost", StatusKind::Buff, 3, &[], None, target).unwrap();
    let other = timed_status(&mut s, "other", StatusKind::Buff, 3, &[], None, target).unwrap();
    let negative = timed_status(&mut s, "slow", StatusKind::Debuff, 2, &[], None, target).unwrap();
    let id = "cw/status/boost";
    s.mechanics
        .modifier_definitions
        .get_mut(id)
        .unwrap()
        .max_stacks = 2;
    let gain = Effect::AddModifierStacks {
        id: id.into(),
        amount: 1,
        from_any_source: false,
        target,
    };
    s.allies[0].actions = vec![action(
        "apply",
        vec![
            gain.clone(),
            apply.clone(),
            apply,
            gain.clone(),
            gain,
            other,
            negative,
        ],
    )];
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BuffApplied,
            vec![
                count(1.),
                Effect::Conditional {
                    condition: Condition::All {
                        conditions: vec![
                            Condition::EventSourceInTeam,
                            Condition::AppliedModifier { id: id.into() },
                        ],
                    },
                    then_effects: vec![Effect::Energy {
                        amount: 3.,
                        target: Target::EventTarget,
                    }],
                    else_effects: vec![],
                },
            ],
        )
    });
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 4.);
    close(state(&r, UnitId(1)).energy, 9.);
}

fn shared_control_scene() -> Scenario {
    let owner = UnitId(0);
    let mut s = scenario(vec![unit(owner, 10.)], vec![vec![unit(UnitId(1), 100.)]]);
    s.max_actions = 1;
    s.allies[0].initial_hp = 500.;
    let control = timed_status(
        &mut s,
        "control",
        StatusKind::Control,
        2,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/control")
        .unwrap()
        .stack_mode = StackMode::ReplaceGroup(7);
    s.waves[0][0].actions = vec![action("control", vec![control])];

    let mut opening = Vec::new();
    for (id, slot) in [(UnitId(2), 1), (UnitId(3), 2)] {
        s.mechanics.memosprites.push(Memosprite {
            owner,
            unit: unit(id, 10.),
            position: BattlePosition::Line {
                row: BattleRow::Front,
                slot,
            },
            dismiss_on_owner_death: true,
            currency_wars: None,
        });
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: id,
                modifier: "cw/status/control".into(),
                direction: StatusLinkDirection::OwnerToSprite,
                mode: StatusLinkMode::Shared,
            });
        opening.push(Effect::SummonMemosprite { id });
    }
    // 第一只忆灵抵抗共享控制时消耗保护，移除回调在第二只接收控制前执行。
    opening.push(
        timed_status(
            &mut s,
            "guard",
            StatusKind::Buff,
            2,
            &[],
            None,
            Target::OwnedMemosprite,
        )
        .unwrap(),
    );
    s.mechanics.control_resists.insert("cw/status/guard".into());
    s.mechanics
        .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, opening));
    s
}

#[test]
fn shared_control_guard_removal_skips_only_recalled_sprites() {
    for recalled in [UnitId(2), UnitId(3)] {
        let mut s = shared_control_scene();
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(2).into()),
            ..Trigger::new(
                UnitId(0),
                BattleEvent::ModifierRemoved,
                vec![count(1.), Effect::DismissMemosprite { id: recalled }],
            )
        });
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(0)).energy, 1.);
        assert!(!state(&r, recalled).alive);
        assert!(state(&r, recalled).modifiers.is_empty());
        assert!(state(&r, UnitId(2)).modifiers.is_empty());
        if recalled == UnitId(2) {
            let received = &state(&r, UnitId(3)).modifiers;
            assert_eq!(received.len(), 1);
            assert_eq!(received[0].id, "cw/status/control");
            assert_eq!(received[0].source, EventId::Unit(UnitId(1)));
        }
    }
}

#[test]
fn shared_control_guard_removal_keeps_reapplication_from_new_source() {
    let mut s = shared_control_scene();
    let owner = UnitId(0);
    let sprite = UnitId(2);
    let replacement = Effect::AddModifier {
        id: "cw/status/control".into(),
        stacks: battle_core::expression::Expression::Constant { value: 1. },
        target: Target::SelfUnit,
    };
    s.mechanics.register_trigger(Trigger {
        subject: Some(sprite.into()),
        ..Trigger::new(
            owner,
            BattleEvent::ModifierRemoved,
            vec![
                count(1.),
                Effect::DismissMemosprite { id: sprite },
                replacement,
            ],
        )
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(
            owner,
            BattleEvent::ModifierRemoved,
            vec![Effect::Energy {
                amount: 2.,
                target: Target::EventSource,
            }],
        )
    });

    let r = simulate(&s, 1).unwrap();
    close(state(&r, owner).energy, 1.);
    close(state(&r, UnitId(1)).energy, 2.);
    assert!(!state(&r, sprite).alive);
    assert!(state(&r, sprite).modifiers.is_empty());
    // 内层重施改写了来源。外层传递恢复时，另一只忆灵应保留新来源的镜像。
    for id in [owner, UnitId(3)] {
        let retained = &state(&r, id).modifiers;
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].id, "cw/status/control");
        assert_eq!(retained[0].source, EventId::Unit(owner));
    }
}

mod application;
mod dispel;
mod entry;
mod inputs;
mod lifetime;
mod outcome;
mod parameters;
mod rebuild;
mod removal;
mod remove_self;
mod source_filter;
