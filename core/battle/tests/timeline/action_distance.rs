//! 设定剩余路程时，按实际变化方向检查权限和状态。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*, modifiers::Property};

const HERO: UnitId = UnitId(0);

fn scene() -> Scenario {
    let mut s = scenario(vec![unit(HERO, 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s
}

fn begin(s: &mut Scenario, effects: Vec<Effect>) {
    s.mechanics
        .register_trigger(Trigger::new(HERO, BattleEvent::BattleStart, effects));
}

fn distance(value: f64) -> Effect {
    Effect::SetActionDistance {
        fraction: Expression::Constant { value },
        target: Target::SelfUnit,
    }
}

#[test]
fn absolute_distance_replaces_prior_movement_and_scales_with_speed() {
    for (speed, fraction, wait) in [(50., 0.25, 50.), (200., 1.5, 75.), (130., 0., 0.)] {
        let mut s = scene();
        s.allies[0].stats.speed = speed;
        s.mechanics
            .dynamic_values
            .insert(HERO, [("wait".into(), fraction)].into());
        begin(
            &mut s,
            vec![
                Effect::Advance {
                    fraction: -1.25,
                    target: Target::SelfUnit,
                },
                Effect::SetActionDistance {
                    fraction: Expression::Variable { key: "wait".into() },
                    target: Target::SelfUnit,
                },
            ],
        );
        close(simulate(&s, 2).unwrap().elapsed_av, wait);
    }
}

#[test]
fn only_actual_delay_consumes_a_mark_and_permissions_apply_by_direction() {
    for (restriction, fraction, wait, retained) in [
        (Permission::ReceiveDelay, 1.75, 100., true),
        (Permission::ReceiveDelay, 0.25, 25., true),
        (Permission::ReceiveAdvance, 0., 100., true),
        (Permission::ReceiveAdvance, 0.25, 100., true),
        (Permission::ReceiveAdvance, 1., 100., true),
        (Permission::ReceiveAdvance, 1.75, 175., false),
    ] {
        let mut s = scene();
        let lock = timed_status(
            &mut s,
            "lock",
            StatusKind::Buff,
            3,
            &[Property::Restrict(restriction)],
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
        begin(&mut s, vec![lock, mark, distance(fraction)]);
        let result = simulate(&s, 3).unwrap();
        close(result.elapsed_av, wait);
        assert_eq!(
            state(&result, HERO)
                .modifiers
                .iter()
                .any(|m| m.id == "cw/status/mark"),
            retained
        );
    }
}

#[test]
fn delay_drops_speed_bonuses_before_scheduling_even_without_listeners() {
    use battle_core::mechanics::attributes::Attribute;

    for movement in [
        distance(1.5),
        Effect::Advance {
            target: Target::SelfUnit,
            fraction: -0.5,
        },
    ] {
        for observe in [false, true] {
            let mut s = scene();
            let haste = timed_status(
                &mut s,
                "haste",
                StatusKind::Buff,
                3,
                &[Property::RemoveOnDelay, Property::Bonus(Attribute::Speed)],
                None,
                Target::SelfUnit,
            )
            .unwrap();
            let def = s
                .mechanics
                .modifier_definitions
                .get_mut("cw/status/haste")
                .unwrap();
            def.properties[1].value = Expression::Constant { value: 100. };
            begin(&mut s, vec![haste, movement.clone()]);
            if observe {
                s.mechanics.register_trigger(Trigger::new(
                    HERO,
                    BattleEvent::ModifierRemoved,
                    vec![Effect::Energy {
                        amount: 1.,
                        target: Target::AllEnemies,
                    }],
                ));
            }
            let r = simulate(&s, 42).unwrap();
            let hero = state(&r, HERO);
            assert!(hero.modifiers.is_empty());
            close(state(&r, UnitId(1)).energy, if observe { 1. } else { 0. });
            // 剩余 15000 距离按撤销加速后的 100 速度走完。
            assert_eq!((hero.speed, r.elapsed_av), (100., 150.));
        }
    }
}

#[test]
fn a_delay_removes_old_instances_together_and_keeps_the_reapplied_mark() {
    use battle_core::modifiers::StackMode;
    let mark = ModifierKey::new("cw/status/mark");
    for movement in [
        distance(1.25),
        Effect::Advance {
            target: Target::SelfUnit,
            fraction: -0.25,
        },
    ] {
        let mut s = scene();
        let apply = timed_status(
            &mut s,
            "mark",
            StatusKind::Buff,
            3,
            &[Property::RemoveOnDelay],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut(mark.as_ref())
            .unwrap()
            .stack_mode = StackMode::Independent;
        begin(&mut s, vec![apply.clone(), apply.clone(), movement]);
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(HERO, mark.on_remove(), vec![apply])
        });
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            mark.on_remove(),
            vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
        ));
        let r = simulate(&s, 1).unwrap();
        close(r.elapsed_av, 125.);
        let holder = state(&r, HERO);
        assert_eq!(holder.modifiers.len(), 1);
        close(holder.energy, 2.);
    }
}

#[test]
fn delay_checks_each_independent_instances_own_value() {
    use battle_core::modifiers::StackMode;
    let mut s = scene();
    let apply = timed_status(
        &mut s,
        "mark",
        StatusKind::Buff,
        3,
        &[Property::RemoveOnDelay],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let definition = s
        .mechanics
        .modifier_definitions
        .get_mut("cw/status/mark")
        .unwrap();
    definition.stack_mode = StackMode::Independent;
    definition.properties[0].value = Expression::Variable {
        key: "remove".into(),
    };
    let set = |value| Effect::SetDynamicValue {
        key: "remove".into(),
        target: Target::SelfUnit,
        value: Expression::Constant { value },
    };
    begin(
        &mut s,
        vec![set(0.), apply.clone(), set(1.), apply, distance(1.25)],
    );
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, HERO).modifiers.len(), 1);
}

#[test]
fn current_turn_keeps_its_next_shift() {
    let mut s = scene();
    s.max_actions = 2;
    s.allies[0].actions = vec![action(
        "wait",
        vec![
            Effect::AdvanceNext {
                fraction: 0.25,
                target: Target::SelfUnit,
            },
            distance(2.),
        ],
    )];
    close(simulate(&s, 4).unwrap().elapsed_av, 175.);
}

#[test]
fn selected_zero_distance_keeps_prior_wait_order() {
    let mut s = scene();
    s.allies.push(unit(UnitId(1), 60.));
    number_enemies(&mut s);
    for ally in &mut s.allies {
        ally.actions[0].energy_gain = 10.;
    }
    begin(
        &mut s,
        vec![Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            effects: vec![Effect::SetActionDistance {
                fraction: Expression::Constant { value: 0. },
                target: Target::ContextTarget,
            }],
        }],
    );
    let r = simulate(&s, 5).unwrap();
    close(r.elapsed_av, 0.);
    close(state(&r, HERO).energy, 10.);
    close(state(&r, UnitId(1)).energy, 0.);
}

#[test]
fn negative_and_overflowing_distances_are_errors() {
    for (fraction, reason) in [
        (-0.1, "negative action distance"),
        (f64::MAX, "nonfinite action distance"),
    ] {
        let mut s = scene();
        begin(&mut s, vec![distance(fraction)]);
        let err = simulate(&s, 6).unwrap_err();
        assert!(err.contains(reason), "{err}");
    }
}
