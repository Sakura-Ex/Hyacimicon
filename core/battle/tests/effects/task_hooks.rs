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
fn error_does_not_send_a_normal_end_and_unknown_names_fail_on_binding() {
    let id = UnitId(0);
    let fail = |kind: &str| Effect::PendingTask {
        source: "example".into(),
        pointer: "/0".into(),
        kind: kind.into(),
    };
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
