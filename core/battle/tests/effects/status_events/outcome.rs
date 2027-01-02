//! 状态回调读取本次写入结果和当前接收者。
use super::*;
use battle_core::expression::{Expression, TargetContextField};

const MARK: &str = "cw/status/mark";

fn apply(target: Target, on_success: Vec<Effect>, on_failure: Vec<Effect>) -> Effect {
    Effect::ApplyModifier {
        id: MARK.into(),
        stacks: Expression::Constant { value: 1. },
        target,
        options: Box::new(battle_core::model::ModifierOptions {
            on_success,
            on_failure,
            ..Default::default()
        }),
    }
}

fn marked_scene() -> (Scenario, Effect) {
    let mut s = scene();
    s.waves[0].push(unit(UnitId(2), 1.));
    let mark = timed_status(
        &mut s,
        "mark",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    (s, mark)
}

#[test]
fn listener_removal_precedes_success_and_keeps_the_written_outcome() {
    let (mut s, _) = marked_scene();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BuffApplied,
        vec![Effect::RemoveModifier {
            id: MARK.into(),
            from_any_source: true,
            target: Target::EventTarget,
        }],
    ));
    let check = Effect::Conditional {
        condition: Condition::HasModifier {
            id: MARK.into(),
            target: Target::ContextTarget,
        },
        then_effects: vec![count(10.)],
        else_effects: vec![count(1.)],
    };
    let mark = apply(Target::EnemyLowestHp, vec![check], vec![count(20.)]);
    s.allies[0].actions = vec![action("apply", vec![mark])];
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(0)).energy, 1.);
    assert!(state(&r, UnitId(1)).modifiers.is_empty());
}

/// 选人获得的敌方落点在回执中沿用禁选规则。资源和状态引用仍可读写该接收者。
#[test]
fn a_status_response_preserves_the_original_enemy_selection() {
    for target in [
        Target::AllEnemies,
        Target::EnemyLowestHp,
        Target::AbilityTarget,
    ] {
        let (mut s, _) = marked_scene();
        let hide = crate::common::restrict_turn(
            &mut s,
            "hide",
            Permission::Target,
            Target::ContextTarget,
            None,
        );
        let effects = vec![
            hide,
            damage(10., Target::ContextTarget),
            Effect::Energy {
                amount: 2.,
                target: Target::ContextTarget,
            },
        ];
        s.allies[0].actions = vec![action("mark", vec![apply(target, effects, vec![])])];
        let r = simulate(&s, 6).unwrap();
        close(state(&r, UnitId(1)).hp, 1000.);
        close(state(&r, UnitId(2)).hp, 1000.);
        let energy = state(&r, UnitId(1)).energy + state(&r, UnitId(2)).energy;
        close(energy, if target == Target::AllEnemies { 4. } else { 2. });
    }
}

#[test]
fn extension_precedes_immunity_and_keeps_outer_target_indices() {
    let (mut s, mark) = marked_scene();
    s.mechanics
        .modifier_definitions
        .get_mut(MARK)
        .unwrap()
        .stack_mode = StackMode::ExtendBySource;
    let immune = timed_status(
        &mut s,
        "immune",
        StatusKind::Debuff,
        2,
        &[Property::Immunity(StatusKind::Buff)],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    let reward = Effect::DynamicEnergy {
        amount: Expression::TargetContext {
            field: TargetContextField::TargetIndex,
        },
        target: Target::ContextTarget,
    };
    let extend = Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![apply(Target::ContextTarget, vec![reward], vec![])],
    };
    s.allies[0].actions = vec![action("extend", vec![mark, immune, extend])];
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BuffApplied,
        vec![count(1.)],
    ));
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(0)).energy, 4.);
    for (id, energy) in [(UnitId(1), 1.), (UnitId(2), 2.)] {
        let u = state(&r, id);
        close(u.energy, energy);
        let mark = u.modifiers.iter().find(|m| m.id == MARK).unwrap();
        assert_eq!(mark.remaining_ticks, Some(3));
    }
}

#[test]
fn spent_guard_stops_reentrant_and_remaining_applications() {
    let (mut s, _) = marked_scene();
    let target = Target::AllEnemies;
    s.mechanics.death_guards.insert(MARK.into(), 0.1);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::ModifierRemoved,
        vec![apply(target, vec![count(10.)], vec![count(20.)])],
    ));
    let guard = apply(
        target,
        vec![damage(1100., Target::ContextTarget), count(1.)],
        vec![count(30.)],
    );
    s.allies[0].actions = vec![action("guard", vec![guard])];
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(0)).energy, 1.);
    close(state(&r, UnitId(1)).hp, 100.);
    close(state(&r, UnitId(2)).hp, 1000.);
    assert!(r.units.iter().all(|u| u.modifiers.is_empty()));
}

#[test]
fn validation_checks_modifier_definitions_even_in_unused_branches() {
    let mut s = scene();
    let target = Target::SelfUnit;
    let nested = Effect::AddModifier {
        id: "missing".into(),
        stacks: Expression::Constant { value: 1. },
        target,
    };
    s.allies[0].actions = vec![action(
        "validate",
        vec![apply(target, vec![], vec![nested])],
    )];
    let error = |s: &Scenario| battle_core::engine::BattleSession::new(s, 7).err();
    assert_eq!(
        error(&s).as_deref(),
        Some("unknown modifier definition cw/status/mark")
    );
    war_buff(&mut s, MARK, &[]);
    assert_eq!(
        error(&s).as_deref(),
        Some("unknown modifier definition missing")
    );
}

#[test]
fn success_selects_by_new_speed_without_requiring_a_failure_only_primary() {
    let mut s = scene();
    s.waves[0].push(unit(UnitId(2), 1.5));
    let lock = restrict_turn(
        &mut s,
        "hide",
        Permission::PrimaryTarget,
        Target::AllAllies,
        None,
    );
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![lock],
    ));
    let target = Target::EnemyLowestHp;
    timed_status(
        &mut s,
        "mark",
        StatusKind::Buff,
        2,
        &[Property::SpeedAddedRatio],
        None,
        target,
    )
    .unwrap();
    let reward = Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::NextAction,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![Effect::Energy {
            amount: 5.,
            target: Target::ContextTarget,
        }],
    };
    let mark = apply(
        target,
        vec![reward],
        vec![damage(10., Target::AbilityTarget)],
    );
    s.allies[0].actions = vec![action("apply", vec![mark])];
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(1)).energy, 5.);
    close(state(&r, UnitId(2)).energy, 0.);
}

fn with_resist(chance: Chance<Expression>) -> Effect {
    let target = Target::ContextTarget;
    let flag = "resisted";
    let options = ModifierOptions {
        chance: Some(chance),
        on_success: vec![Effect::Energy { target, amount: 3. }],
        on_failure: vec![Effect::DynamicEnergy {
            target,
            amount: Expression::TargetVariable {
                target,
                key: flag.into(),
                default: 1.,
            },
        }],
        on_resisted: vec![Effect::SetDynamicValue {
            target,
            key: flag.into(),
            value: Expression::Constant { value: 7. },
        }],
        ..Default::default()
    };
    Effect::ApplyModifier {
        id: MARK.into(),
        stacks: Expression::Constant { value: 1. },
        target: Target::AllEnemies,
        options: Box::new(options),
    }
}

#[test]
fn resistance_precedes_failure_without_leaking_to_immunity_or_fixed_misses() {
    let base = || Chance::Base(Expression::Constant { value: 1. });
    for (property, chance, first, second) in [
        (Property::EffectRes, base(), 7., 3.),
        (Property::Immunity(StatusKind::Buff), base(), 1., 3.),
        (
            Property::EffectRes,
            Chance::Fixed(Expression::Constant { value: 0. }),
            1.,
            1.,
        ),
    ] {
        let (mut s, _) = marked_scene();
        s.waves[0][0].initial_hp = 500.;
        let block = timed_status(
            &mut s,
            "block",
            StatusKind::Debuff,
            2,
            &[property],
            None,
            Target::EnemyLowestHp,
        )
        .unwrap();
        s.allies[0].actions = vec![action("try", vec![block, with_resist(chance)])];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(1)).energy, first);
        close(state(&r, UnitId(2)).energy, second);
    }
}

#[test]
fn first_and_remaining_holders_of_group_protection_run_resistance_once_each() {
    let mut s = scene();
    s.waves[0].push(unit(UnitId(2), 1.));
    let target = Target::AllEnemies;
    let guard = timed_status(&mut s, "guard", StatusKind::Buff, 2, &[], None, target).unwrap();
    s.mechanics.control_resists.insert("cw/status/guard".into());
    timed_status(&mut s, "mark", StatusKind::Control, 2, &[], None, target).unwrap();
    let control = with_resist(Chance::Fixed(Expression::Constant { value: 1. }));
    s.allies[0].actions = vec![action("try", vec![guard, control])];
    let r = simulate(&s, 1).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        let u = state(&r, id);
        close(u.energy, 7.);
        assert!(u.modifiers.is_empty());
    }
}

#[test]
fn resistance_branch_is_validated_even_for_certain_success() {
    let (mut s, _) = marked_scene();
    let mut mark = apply(Target::SelfUnit, vec![], vec![]);
    let Effect::ApplyModifier { options, .. } = &mut mark else {
        panic!("expected modifier")
    };
    options.on_resisted.push(Effect::AddModifier {
        id: "missing".into(),
        stacks: Expression::Constant { value: 1. },
        target: Target::ContextTarget,
    });
    s.allies[0].actions = vec![action("validate", vec![mark])];
    assert_eq!(
        battle_core::engine::BattleSession::new(&s, 1)
            .err()
            .as_deref(),
        Some("unknown modifier definition missing")
    );
}

/// 同一单位重新入选时采用新选区，显式引用当前目标时沿用回执的生命绑定。
#[test]
fn status_callbacks_follow_the_selected_life_of_the_receipt() {
    for target in [Target::ContextTarget, Target::AbilityTarget] {
        let (mut s, _) = marked_scene();
        s.waves[0][0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        let gain = |target| Effect::DynamicEnergy {
            target,
            amount: OutcomeField::Actual.read(),
        };
        let nested = apply(
            target,
            vec![
                damage(100000., Target::ContextTarget),
                damage(10., Target::ContextTarget),
                gain(Target::ContextTarget),
            ],
            vec![],
        );
        let op = Effect::WithResult {
            effect: Box::new(damage(1., Target::AbilityTarget)),
            on_each: vec![
                nested,
                damage(20., Target::ContextTarget),
                gain(Target::SelfUnit),
            ],
            on_complete: vec![],
        };
        s.allies[0].actions = vec![action("mark", vec![op])];
        let r = simulate(&s, 6).unwrap();
        let foe = state(&r, UnitId(1));
        let expected = if target == Target::ContextTarget {
            (500., 0.)
        } else {
            (490., 1.)
        };
        assert_eq!((foe.hp, foe.energy), expected, "{target:?}");
        assert_eq!(state(&r, UnitId(0)).energy, 1.);
    }
}
