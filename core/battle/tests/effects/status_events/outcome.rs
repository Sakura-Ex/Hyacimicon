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
