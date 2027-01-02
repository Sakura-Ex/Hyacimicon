//! 检查状态参数的求值、写入与刷新时机。
use crate::common::{scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::Expression::{self, Constant},
    model::{Target::*, *},
    modifiers::{ModifierDefinition, StackMode},
};

const HERO: UnitId = UnitId(0);

fn input(mode: StackMode, effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(HERO, 100.)],
        vec![vec![unit(UnitId(1), 10.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.modifier_definitions.insert(
        "charge".into(),
        ModifierDefinition {
            stack_mode: mode,
            max_stacks: 3,
            lifetime: None,
            properties: vec![],
        },
    );
    s.allies[0].actions[0].effects = effects;
    s
}

fn slot(holder: Target, key: &str) -> ModifierVariable {
    ModifierVariable {
        source: SelfUnit,
        holder,
        id: "charge".into(),
        key: key.into(),
    }
}

fn gain(target: Target, amount: Expression) -> Effect {
    Effect::DynamicEnergy { target, amount }
}

fn make<const N: usize>(id: &str, target: Target, values: [(&str, Expression); N]) -> Effect {
    Effect::ApplyModifier {
        id: id.into(),
        target,
        stacks: Constant { value: 1. },
        options: Box::new(ModifierOptions {
            variables: values
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
            ..Default::default()
        }),
    }
}

#[test]
fn refresh_evaluates_before_writing_and_preserves_unmentioned_keys() {
    let a = slot(AbilityTarget, "a");
    let b = slot(AbilityTarget, "b");
    let effects = vec![
        make(
            "charge",
            AbilityTarget,
            [
                ("a", Constant { value: 2. }),
                ("b", Constant { value: 7. }),
                ("c", Constant { value: 20. }),
            ],
        ),
        make("charge", AbilityTarget, [("a", b.read()), ("b", a.read())]),
        gain(SelfUnit, a.read()),
        gain(AbilityTarget, b.read()),
        gain(SelfUnit, slot(AbilityTarget, "c").read_or(0.)),
    ];
    for (mode, expected) in [
        (StackMode::AddBySource, 27.),
        (StackMode::ReplaceBySource, 7.),
    ] {
        let result = simulate(&input(mode, effects.clone()), 7).unwrap();
        assert_eq!(state(&result, HERO).energy, expected);
        assert_eq!(state(&result, UnitId(1)).energy, 2.);
    }
}

#[test]
fn invalid_parameter_key_is_reported() {
    for bad in [" ", "valid"] {
        let action = make(
            "charge",
            SelfUnit,
            [
                ("valid", Constant { value: 1. }),
                (bad, Constant { value: 2. }),
            ],
        );
        let err = simulate(&input(StackMode::AddBySource, vec![action]), 5).unwrap_err();
        assert!(err.contains("key"), "{err}");
    }
}

#[test]
fn each_success_installs_parameters_before_the_first_status_listener() {
    let mut s = input(StackMode::AddBySource, vec![]);
    crate::common::timed_status(&mut s, "watch", StatusKind::Buff, 2, &[], None, AllEnemies)
        .unwrap();
    let key = "value";
    let received = ModifierVariable {
        source: SelfUnit,
        holder: EventTarget,
        id: "cw/status/watch".into(),
        key: key.into(),
    };
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BuffApplied,
        vec![gain(EventTarget, received.read())],
    ));
    for (i, v) in [(1, 3.), (2, 9.)] {
        s.mechanics
            .dynamic_values
            .insert(UnitId(i), [("start".into(), v)].into());
    }
    let read = Expression::TargetVariable {
        target: ContextTarget,
        key: "start".into(),
        default: 77.,
    };
    s.allies[0].actions[0].effects = vec![make("cw/status/watch", AllEnemies, [(key, read)])];
    let result = simulate(&s, 7).unwrap();
    assert_eq!(state(&result, UnitId(1)).energy, 3.);
    assert_eq!(state(&result, UnitId(2)).energy, 9.);
}

#[test]
fn rejected_attempt_does_not_read_missing_values() {
    let mut s = input(StackMode::ReplaceBySource, vec![]);
    crate::common::timed_status(
        &mut s,
        "blocked",
        StatusKind::Debuff,
        1,
        &[],
        Some(Chance::Fixed(0.)),
        AbilityTarget,
    )
    .unwrap();
    let missing = slot(AbilityTarget, "unbound").read();
    s.allies[0].actions[0].effects =
        vec![make("cw/status/blocked", AbilityTarget, [("k", missing)])];
    simulate(&s, 7).unwrap();
}

#[test]
fn per_target_probability_overrides_the_registered_rate_once() {
    let chance = Expression::TargetVariable {
        target: ContextTarget,
        key: "chance".into(),
        default: 0.,
    };
    for rate in [Chance::Fixed(chance.clone()), Chance::Base(chance)] {
        let mut s = input(StackMode::ReplaceBySource, vec![]);
        let ordinary = crate::common::timed_status(
            &mut s,
            "roll",
            StatusKind::Debuff,
            1,
            &[],
            Some(Chance::Fixed(0.)),
            AllEnemies,
        )
        .unwrap();
        s.mechanics
            .dynamic_values
            .insert(UnitId(1), [("chance".into(), 1.)].into());
        s.allies[0].actions[0].effects = vec![
            Effect::ApplyModifier {
                id: "cw/status/roll".into(),
                stacks: Constant { value: 1. },
                target: AllEnemies,
                options: Box::new(ModifierOptions {
                    chance: Some(rate),
                    on_success: vec![gain(ContextTarget, Constant { value: 3. })],
                    on_failure: vec![gain(ContextTarget, Constant { value: 7. })],
                    ..Default::default()
                }),
            },
            ordinary,
            gain(
                SelfUnit,
                Expression::ModifierStacks {
                    target: AbilityTarget,
                    id: "cw/status/roll".into(),
                },
            ),
        ];
        let result = simulate(&s, 10).unwrap();
        for (i, value) in [(0, 1.), (1, 3.), (2, 7.)] {
            assert_eq!(state(&result, UnitId(i)).energy, value);
        }
    }
}

#[test]
fn invalid_probability_is_an_error_and_immunity_skips_reading_it() {
    use battle_core::modifiers::Property;
    for immune in [false, true] {
        let mut s = input(StackMode::ReplaceBySource, vec![]);
        crate::common::timed_status(
            &mut s,
            "blocked",
            StatusKind::Debuff,
            1,
            &[],
            None,
            AbilityTarget,
        )
        .unwrap();
        if immune {
            let guard = crate::common::timed_status(
                &mut s,
                "guard",
                StatusKind::Buff,
                1,
                &[Property::Immunity(StatusKind::Debuff)],
                None,
                AbilityTarget,
            )
            .unwrap();
            s.allies[0].actions[0].effects.push(guard);
        }
        s.allies[0].actions[0].effects.push(Effect::ApplyModifier {
            id: "cw/status/blocked".into(),
            target: AbilityTarget,
            stacks: Constant { value: 1. },
            options: Box::new(ModifierOptions {
                chance: Some(Chance::Fixed(Constant { value: 2. })),
                on_failure: vec![gain(SelfUnit, Constant { value: 1. })],
                ..Default::default()
            }),
        });
        let outcome = simulate(&s, 5);
        if immune {
            assert_eq!(state(&outcome.unwrap(), HERO).energy, 1.);
        } else {
            assert!(outcome.unwrap_err().contains("invalid effect probability"));
        }
    }
}
