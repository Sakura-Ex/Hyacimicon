//! 显式移除再施加，使用本次扣减后的整数余量。
use super::*;
use battle_core::expression::Expression as E;

const ID: &str = "cw/status/reserve";
const OWNER: UnitId = UnitId(0);
const HERE: Target = Target::SelfUnit;

fn number(value: f64) -> E {
    E::Constant { value }
}
fn read(key: &str) -> E {
    E::Variable { key: key.into() }
}
fn save(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: HERE,
    }
}

fn setup(effects: Vec<Effect>) -> Scenario {
    let mut s = scene();
    timed_status(&mut s, "reserve", StatusKind::Buff, 3, &[], None, HERE).unwrap();
    let def = s.mechanics.modifier_definitions.get_mut(ID).unwrap();
    def.stack_mode = StackMode::AddBySource;
    def.max_stacks = 10;
    s.allies[0].actions = vec![action("adjust", effects)];
    s
}

fn add(stacks: f64) -> Effect {
    Effect::AddModifier {
        id: ID.into(),
        stacks: number(stacks),
        target: HERE,
    }
}

fn rebuild(increment: E) -> ModifierOptions {
    ModifierOptions {
        initial_stacks: InitialStacks::Increment,
        stack_increment: Some(increment),
        skip_nonpositive_initial: true,
        ..Default::default()
    }
}

#[test]
fn rebuilding_after_removal_reports_only_real_instances_in_order() {
    for (initial, expected, sequence) in [(4., None, 12.), (7., None, 12.), (10., Some(3), 121.)] {
        let remaining = E::Subtract {
            left: Box::new(E::ModifierStacks {
                id: ID.into(),
                target: HERE,
            }),
            right: Box::new(number(7.)),
        };
        let options = ModifierOptions {
            on_success: vec![count(1.)],
            on_failure: vec![count(10.)],
            ..rebuild(read("remaining"))
        };
        let mut s = setup(vec![
            save("sequence", number(0.)),
            add(initial),
            save("remaining", remaining),
            Effect::RemoveModifier {
                id: ID.into(),
                from_any_source: false,
                target: HERE,
            },
            Effect::apply_modifier(ID, HERE, options),
        ]);
        let key = ModifierKey::new(ID);
        for (point, digit) in [
            (key.on_add(), 1.),
            (key.on_remove(), 2.),
            (key.on_refresh(), 3.),
        ] {
            let append = E::Add {
                left: Box::new(E::Multiply {
                    left: Box::new(read("sequence")),
                    right: Box::new(number(10.)),
                }),
                right: Box::new(number(digit)),
            };
            s.mechanics.register_trigger(Trigger::new(
                OWNER,
                point,
                vec![save("sequence", append)],
            ));
        }
        let result = simulate(&s, 1).unwrap();
        let holder = state(&result, OWNER);
        assert_eq!(
            holder
                .modifiers
                .iter()
                .map(|m| m.stacks)
                .collect::<Vec<_>>(),
            Vec::from_iter(expected)
        );
        close(holder.dynamic_values[&"sequence".into()], sequence);
        close(holder.energy, if expected.is_some() { 1. } else { 0. });
    }
}

#[test]
fn ordinary_first_layer_and_dynamic_increment_obey_separate_caps_by_source() {
    let ordinary = Effect::apply_modifier(
        ID,
        HERE,
        ModifierOptions {
            stack_increment: Some(read("gain")),
            max_stacks: Some(number(4.)),
            ..Default::default()
        },
    );
    let other = Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![Effect::apply_modifier(
            ID,
            HERE,
            ModifierOptions {
                source: Some(Target::ContextTarget),
                max_stacks: Some(number(6.)),
                ..rebuild(number(9.))
            },
        )],
    };
    let s = setup(vec![
        save("gain", number(8.)),
        ordinary.clone(),
        other,
        save(
            "first",
            E::ModifierStacks {
                id: ID.into(),
                target: HERE,
            },
        ),
        save("gain", number(5.)),
        ordinary,
        Effect::apply_modifier(ID, HERE, rebuild(number(-1.))),
    ]);
    let result = simulate(&s, 1).unwrap();
    let holder = state(&result, OWNER);
    close(holder.dynamic_values[&"first".into()], 1.);
    assert_eq!(holder.modifiers.len(), 2);
    for (source, stacks) in [(OWNER, 3), (UnitId(1), 6)] {
        assert!(holder
            .modifiers
            .iter()
            .any(|m| m.source == source.into() && m.stacks == stacks));
    }
}

#[test]
fn skipped_new_recipient_does_not_suppress_an_existing_recipients_increment() {
    let mut s = setup(vec![
        add(2.),
        Effect::ApplyModifier {
            id: ID.into(),
            stacks: number(0.),
            target: Target::AllAllies,
            options: Box::new(ModifierOptions {
                skip_nonpositive_initial: true,
                stack_increment: Some(number(3.)),
                ..Default::default()
            }),
        },
    ]);
    s.allies.push(unit(UnitId(1), 1.));
    s.waves[0][0].id = UnitId(2);
    let result = simulate(&s, 1).unwrap();
    assert_eq!(state(&result, OWNER).modifiers[0].stacks, 5);
    assert!(state(&result, UnitId(1)).modifiers.is_empty());
}

#[test]
fn existing_instance_uses_its_signed_delta_before_the_initial_policy() {
    for gain in [-2., 0.] {
        let options = ModifierOptions {
            skip_nonpositive_initial: false,
            ..rebuild(number(gain))
        };
        let s = setup(vec![add(3.), Effect::apply_modifier(ID, HERE, options)]);
        let result = simulate(&s, 1).unwrap();
        assert_eq!(
            state(&result, OWNER).modifiers[0].stacks,
            (3. + gain) as u32
        );
    }
}

#[test]
fn skipped_initial_still_checks_fractional_and_missing_values() {
    for (options, message) in [
        (
            ModifierOptions {
                skip_nonpositive_initial: false,
                ..rebuild(number(0.))
            },
            "modifier stacks",
        ),
        (
            ModifierOptions {
                stack_increment: None,
                ..rebuild(number(1.))
            },
            "explicit stack increment",
        ),
        (rebuild(number(-0.5)), "stack increment"),
    ] {
        let error =
            simulate(&setup(vec![Effect::apply_modifier(ID, HERE, options)]), 1).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}
