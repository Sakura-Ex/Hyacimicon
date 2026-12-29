//! 脚本时点按任务执行，动作、选人和每次命中的粒度彼此独立。
mod modifier;
use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession},
    expression::Expression::{self, Constant},
    model::*,
};

fn fight(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("test", effects)];
    let mut s = scenario(
        vec![hero],
        vec![vec![unit(UnitId(1), 2.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s
}

fn energy(amount: f64) -> Effect {
    Effect::Energy {
        target: Target::SelfUnit,
        amount,
    }
}

fn number() -> Expression {
    Expression::TargetVariable {
        target: Target::SelfUnit,
        key: "order".into(),
        default: 0.,
    }
}

fn append(digit: f64) -> Effect {
    Effect::SetDynamicValue {
        key: "order".into(),
        target: Target::SelfUnit,
        value: Expression::Add {
            left: Expression::Multiply {
                left: number().into(),
                right: Constant { value: 10. }.into(),
            }
            .into(),
            right: Constant { value: digit }.into(),
        },
    }
}

#[test]
fn action_and_task_hooks_follow_execution_order_without_counting_skipped_branches() {
    let actor = UnitId(0);
    let hit = Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 10.,
        hits: 2,
        can_crit: false,
        target: Target::AbilityTarget,
    };
    let repeat = Effect::Repeat {
        count: Constant { value: 2. },
        effects: vec![hit.clone()],
    };
    let mut s = fight(vec![Effect::Conditional {
        condition: Condition::ActionName {
            name: "test".into(),
        },
        then_effects: vec![repeat.clone()],
        else_effects: vec![energy(50.)],
    }]);
    let action = &s.allies[0].actions[0];
    for (point, digit) in [
        (action.on_start(), 1.),
        (repeat.on_start(), 2.),
        (hit.on_start(), 3.),
        (EffectKind::Damage.on_end(), 4.),
        (repeat.on_end(), 5.),
        (action.on_end(), 6.),
        (EffectKind::Energy.on_start(), 9.),
    ] {
        s.mechanics
            .register_trigger(Trigger::new(actor, point, vec![append(digit)]));
    }
    let check = Effect::Conditional {
        condition: Condition::Compare {
            left: number(),
            comparison: Comparison::Equal,
            right: Constant { value: 12343456. },
        },
        then_effects: vec![damage(5., Target::AllEnemies)],
        else_effects: vec![],
    };
    s.mechanics
        .register_trigger(Trigger::new(actor, BattleEvent::ActionEnd, vec![check]));
    let result = simulate(&s, 1).unwrap();
    let mut hp = [state(&result, UnitId(1)).hp, state(&result, UnitId(2)).hp];
    hp.sort_by(f64::total_cmp);
    assert_eq!(hp, [955., 995.]);
}

#[test]
fn fixed_energy_changes_notify_only_the_declared_effect_kind() {
    let owner = UnitId(0);
    let dynamic = Effect::DynamicEnergy {
        amount: Constant { value: 2. },
        target: Target::SelfUnit,
    };
    let mut s = fight(vec![dynamic, energy(3.)]);
    for (point, digit) in [
        (EffectKind::DynamicEnergy.on_start(), 1.),
        (BattleEvent::EnergyChanged.into(), 2.),
        (EffectKind::DynamicEnergy.on_end(), 3.),
        (EffectKind::Energy.on_start(), 4.),
        (EffectKind::Energy.on_end(), 5.),
    ] {
        s.mechanics
            .register_trigger(Trigger::new(owner, point, vec![append(digit)]));
    }
    let result = simulate(&s, 1).unwrap();
    let hero = state(&result, owner);
    close(hero.energy, 5.);
    // 每次余额变化都发生在相应声明的开始和结束之间。
    close(hero.dynamic_values[&"order".into()], 123425.);
}

#[test]
fn reentrant_response_is_guarded_and_preserves_the_action_name() {
    let owner = UnitId(0);
    let mut s = fight(vec![energy(1.), energy(1.), energy(1.)]);
    // 同一条响应不再触发自己。它执行的回能仍可被其他规则观察。
    s.mechanics.register_trigger(Trigger::new(
        owner,
        EffectKind::Energy.on_end(),
        vec![energy(4.)],
    ));
    s.mechanics.register_trigger(Trigger {
        action: Some("test".into()),
        ..Trigger::new(
            owner,
            BattleEvent::EnergyChanged,
            vec![damage(1., Target::AllEnemies)],
        )
    });
    s.mechanics.register_trigger(Trigger::new(
        owner,
        EffectKind::Energy.on_start(),
        vec![append(1.)],
    ));
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::ActionEnd,
        vec![Effect::Conditional {
            condition: Condition::Compare {
                left: number(),
                comparison: Comparison::Equal,
                right: Constant { value: 111111. },
            },
            then_effects: vec![damage(10., Target::AllEnemies)],
            else_effects: vec![],
        }],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, owner).energy, 15.);
    close(state(&r, UnitId(1)).hp, 984.);
}

#[test]
fn selected_advance_keeps_each_receiver_and_callback_attacks_enter_once() {
    let owner = UnitId(0);
    let mut s = fight(vec![Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![Effect::Advance {
            target: Target::ContextTarget,
            fraction: 0.1,
        }],
    }]);
    for point in [EffectKind::Advance.on_start(), EffectKind::Advance.on_end()] {
        s.mechanics.register_trigger(Trigger::new(
            owner,
            point,
            vec![
                Effect::Energy {
                    amount: 4.,
                    target: Target::EventTarget,
                },
                damage(1., Target::EventTarget),
            ],
        ));
    }
    for point in [EffectKind::Damage.on_start(), EffectKind::Damage.on_end()] {
        s.mechanics
            .register_trigger(Trigger::new(owner, point, vec![energy(1.)]));
    }
    let r = simulate(&s, 1).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        close(state(&r, id).energy, 8.);
        close(state(&r, id).hp, 998.);
    }
    close(state(&r, owner).energy, 8.);
}

#[test]
fn advance_ends_follow_the_last_mark_and_retain_each_selected_position() {
    use battle_core::expression::TargetContextField;
    let owner = UnitId(0);
    for (selected, order) in [(false, 123.), (true, 112233.)] {
        let mut s = fight(vec![]);
        if !selected {
            s.waves[0].truncate(1);
        }
        let marker = ModifierKey::new("marker");
        let _ = war_buff(&mut s, marker.as_ref(), &[]);
        let pull = Effect::AdvanceWithSummons {
            target: if selected {
                Target::ContextTarget
            } else {
                Target::AllEnemies
            },
            excluded: vec![],
            after: Some(marker.as_ref().into()),
        };
        for (point, digit) in [
            (pull.on_start(), 1.),
            (marker.on_add(), 2.),
            (pull.on_end(), 3.),
        ] {
            s.mechanics
                .register_trigger(Trigger::new(owner, point, vec![append(digit)]));
        }
        let node = if selected {
            s.mechanics.register_trigger(Trigger::new(
                owner,
                pull.on_end(),
                vec![Effect::DynamicEnergy {
                    amount: Expression::TargetContext {
                        field: TargetContextField::TargetIndex,
                    },
                    target: Target::EventTarget,
                }],
            ));
            Effect::WithTargets {
                selection: TargetSelection::new(TargetSide::Opposing),
                effects: vec![pull],
            }
        } else {
            pull
        };
        s.allies[0].actions[0].effects = vec![node];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, owner).dynamic_values[&"order".into()], order);
        if selected {
            close(state(&r, UnitId(1)).energy, 1.);
            close(state(&r, UnitId(2)).energy, 2.);
        }
    }
}

#[test]
fn cancelled_advance_does_not_report_a_hit_on_a_departed_target() {
    let owner = UnitId(0);
    let advance = Effect::AdvanceWithSummons {
        target: Target::ContextTarget,
        excluded: vec![],
        after: None,
    };
    let mut s = fight(vec![Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![advance.clone()],
    }]);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            owner,
            advance.on_start(),
            vec![damage(2000., Target::EventTarget)],
        )
    });
    s.mechanics
        .register_trigger(Trigger::new(owner, advance.on_end(), vec![energy(1.)]));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 0.);
    close(state(&r, owner).energy, 1.);
}

fn fail(kind: &str) -> Effect {
    Effect::PendingTask {
        source: "example".into(),
        pointer: "/0".into(),
        kind: kind.into(),
    }
}

#[test]
fn failed_batch_does_not_publish_the_pending_ends() {
    let owner = UnitId(0);
    let marker = ModifierKey::new("marker");
    let pull = Effect::AdvanceWithSummons {
        target: Target::ContextTarget,
        excluded: vec![],
        after: Some(marker.as_ref().into()),
    };
    let mut s = fight(vec![Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![pull.clone()],
    }]);
    let _ = war_buff(&mut s, marker.as_ref(), &[]);
    s.mechanics
        .register_trigger(Trigger::new(owner, marker.on_add(), vec![fail("mark")]));
    s.mechanics
        .register_trigger(Trigger::new(owner, pull.on_end(), vec![fail("end")]));
    assert_eq!(
        simulate(&s, 1).unwrap_err(),
        "pending script task example#/0 (mark)"
    );
}

#[test]
fn error_does_not_send_a_normal_end_and_unknown_names_fail_on_binding() {
    let id = UnitId(0);
    let mut s = fight(vec![fail("original")]);
    s.mechanics.register_trigger(Trigger::new(
        id,
        EffectKind::PendingTask.on_end(),
        vec![fail("end")],
    ));
    assert_eq!(
        simulate(&s, 1).err().as_deref(),
        Some("pending script task example#/0 (original)")
    );
    s.mechanics.register_trigger(Trigger {
        action: Some("unknown".into()),
        ..Trigger::new(id, BattleEvent::EffectStart, vec![])
    });
    assert_eq!(
        BattleSession::new(&s, 1).err().as_deref(),
        Some("unknown effect kind unknown")
    );
}

#[test]
fn scheduled_axis_shares_action_points_and_keeps_the_effect_actor() {
    let hero = UnitId(0);
    let guest = action("guest", vec![energy(1.)]);
    let mut s = fight(vec![]);
    s.mechanics.scheduled_events.push(ScheduledEvent {
        id: guest.id.clone(),
        speed: 200.,
        enemy: false,
        effects: guest.effects.clone(),
    });
    s.mechanics.register_trigger(Trigger::new(
        hero,
        BattleEvent::BattleStart,
        vec![Effect::ScheduleEvent {
            id: guest.id.clone(),
            delay: Some(0.5),
        }],
    ));
    for (point, digit) in [
        (guest.on_start(), 1.),
        (BattleEvent::BeforeSkillUse.into(), 2.),
        (guest.on_end(), 5.),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(EventId::Axis(guest.id.clone())),
            ..Trigger::new(
                hero,
                point,
                vec![Effect::Limited {
                    scope: LimitScope::Action,
                    key: 1,
                    max_uses: 3,
                    effects: vec![append(digit)],
                }],
            )
        });
    }
    for (point, digit) in [
        (guest.effects[0].on_start(), 3.),
        (EffectKind::Energy.on_end(), 4.),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(hero.into()),
            ..Trigger::new(hero, point, vec![append(digit)])
        });
    }
    let result = simulate(&s, 1).unwrap();
    close(state(&result, hero).dynamic_values[&"order".into()], 12345.);
    close(state(&result, hero).energy, 1.);
}

#[test]
fn guarded_callback_does_not_spend_uses_on_its_nested_task() {
    let hero = UnitId(0);
    let mut s = fight(vec![energy(1.), energy(1.), energy(1.)]);
    s.mechanics.register_trigger(Trigger {
        uses: 2,
        ..Trigger::new(hero, EffectKind::Energy.on_end(), vec![energy(4.)])
    });
    let result = simulate(&s, 1).unwrap();
    close(state(&result, hero).energy, 11.);
}
