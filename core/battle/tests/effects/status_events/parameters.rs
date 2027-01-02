//! 状态的动态参数在每次施加时读取，重施加层保留原实例。
use super::*;
use battle_core::expression::Expression;

const ID: &str = "cw/status/charge";
const OWNER: UnitId = UnitId(0);
const TARGET: UnitId = UnitId(1);

fn setup() -> (Scenario, Effect) {
    let mut s = scene();
    let original = timed_status(
        &mut s,
        "charge",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    let definition = s.mechanics.modifier_definitions.get_mut(ID).unwrap();
    definition.stack_mode = StackMode::AddBySource;
    definition.max_stacks = 2;
    (s, original)
}

fn number(value: f64) -> Expression {
    Expression::Constant { value }
}

fn apply(options: ModifierOptions) -> Effect {
    Effect::ApplyModifier {
        id: ID.into(),
        stacks: number(1.),
        options: Box::new(options),
        target: Target::AbilityTarget,
    }
}

fn assign(key: &str, value: f64) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: number(value),
        target: Target::SelfUnit,
    }
}

#[test]
fn application_reads_new_values_and_preserves_instance_variables() {
    let (mut s, _) = setup();
    let variable = |key: &str| Expression::Variable { key: key.into() };
    let charge = apply(ModifierOptions {
        max_stacks: Some(variable("cap")),
        stack_increment: Some(variable("gain")),
        duration_ticks: Some(variable("ticks")),
        ..Default::default()
    });
    let marker = ModifierVariable {
        id: ID.into(),
        source: Target::SelfUnit,
        holder: Target::AbilityTarget,
        key: "marker".into(),
    };
    s.allies[0].actions = vec![action(
        "charge",
        vec![
            assign("cap", 3.),
            assign("gain", 3.),
            assign("ticks", 4.),
            charge.clone(),
            marker.set(number(7.)),
            assign("cap", 5.),
            assign("gain", 2.),
            assign("ticks", 6.),
            charge,
            Effect::DynamicEnergy {
                amount: marker.read(),
                target: Target::SelfUnit,
            },
        ],
    )];
    let result = simulate(&s, 1).unwrap();
    let marks = &state(&result, TARGET).modifiers;
    assert_eq!(marks.len(), 1);
    assert_eq!((marks[0].stacks, marks[0].remaining_ticks), (3, Some(6)));
    close(state(&result, OWNER).energy, 7.);
}

#[test]
fn instance_cap_limits_later_gains_without_changing_the_definition() {
    let (mut s, original) = setup();
    let parameters = ModifierOptions {
        max_stacks: Some(number(4.)),
        ..Default::default()
    };
    let gain = Effect::AddModifierStacks {
        id: ID.into(),
        amount: 10,
        from_any_source: false,
        target: Target::AllEnemies,
    };
    s.allies[0].actions = vec![action("charge", vec![apply(parameters), gain.clone()])];
    let result = simulate(&s, 1).unwrap();
    let mark = &state(&result, TARGET).modifiers[0];
    assert_eq!((mark.stacks, mark.remaining_ticks), (4, Some(2)));

    s.allies[0].actions = vec![action("static", vec![original, gain])];
    let result = simulate(&s, 1).unwrap();
    assert_eq!(state(&result, TARGET).modifiers[0].stacks, 2);
}

#[test]
fn signed_refresh_changes_only_existing_layers_and_respects_the_new_cap() {
    let (mut s, first) = setup();
    let refresh = |delta, cap, ticks| {
        apply(ModifierOptions {
            max_stacks: Some(number(cap)),
            stack_increment: Some(number(delta)),
            duration_ticks: Some(number(ticks)),
            ..Default::default()
        })
    };
    for (delta, cap, expected) in [(0., 2., 2), (0., 9., 5), (-2., 9., 3), (4., 6., 6)] {
        s.allies[0].actions = vec![action(
            "adjust",
            vec![first.clone(), refresh(4., 9., 3.), refresh(delta, cap, 5.)],
        )];
        let result = simulate(&s, 1).unwrap();
        let mark = &state(&result, TARGET).modifiers[0];
        assert_eq!((mark.stacks, mark.remaining_ticks), (expected, Some(5)));
    }
}

#[test]
fn invalid_amounts_and_unsupported_updates_report_the_field() {
    let (mut s, original) = setup();
    let cap = |n| ModifierOptions {
        max_stacks: Some(number(n)),
        ..Default::default()
    };
    let duration = |n| ModifierOptions {
        duration_ticks: Some(number(n)),
        ..Default::default()
    };
    let increment = |n| ModifierOptions {
        stack_increment: Some(number(n)),
        ..Default::default()
    };
    for (options, reason) in [
        (cap(0.), "stack cap"),
        (cap(1.5), "stack cap"),
        (cap(f64::from(u32::MAX) + 1.), "stack cap"),
        (duration(-1.), "duration"),
        (duration(0.), "duration"),
        (duration(1.5), "duration"),
        (increment(0.5), "stack increment"),
        (increment(-1.), "positive remainder"),
    ] {
        s.allies[0].actions = vec![action("invalid", vec![original.clone(), apply(options)])];
        let error = simulate(&s, 1).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
    let rule = s.mechanics.modifier_definitions.get_mut(ID).unwrap();
    rule.lifetime = None;
    rule.stack_mode = StackMode::ReplaceBySource;
    for (options, reason) in [
        (duration(1.), "lifetime event"),
        (increment(1.), "accumulating"),
    ] {
        s.allies[0].actions = vec![action("invalid", vec![apply(options)])];
        let error = simulate(&s, 1).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn redistribution_and_later_gains_use_the_applied_caps() {
    let (mut s, _) = setup();
    s.mechanics
        .modifier_definitions
        .get_mut(ID)
        .unwrap()
        .lifetime = None;
    s.waves[0].push(unit(UnitId(2), 1.));
    s.waves[0][0].initial_hp = 500.;
    s.waves[0][0].initial_energy = 4.;
    s.waves[0][1].initial_energy = 1.;
    let target = Target::ContextTarget;
    let grant = Effect::ApplyModifier {
        id: ID.into(),
        target,
        stacks: Expression::TargetEnergy { target },
        options: Box::new(ModifierOptions {
            max_stacks: Some(number(5.)),
            ..Default::default()
        }),
    };
    s.allies[0].actions = vec![action(
        "redistribute",
        vec![
            Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::All,
                effects: vec![grant],
            },
            Effect::RedistributeModifier {
                id: ID.into(),
                from_exit: false,
            },
            Effect::AddModifierStacks {
                id: ID.into(),
                amount: 1,
                from_any_source: false,
                target: Target::AllEnemies,
            },
        ],
    )];
    let result = simulate(&s, 1).unwrap();
    assert_eq!(state(&result, TARGET).modifiers[0].stacks, 2);
    assert_eq!(state(&result, UnitId(2)).modifiers[0].stacks, 5);
}

#[test]
fn nested_application_requires_a_declared_modifier_even_when_unreached() {
    let mut s = scene();
    s.allies[0].actions[0].effects = vec![Effect::Conditional {
        condition: Condition::AfterFirstWave,
        then_effects: vec![apply(ModifierOptions::default())],
        else_effects: vec![],
    }];
    assert!(matches!(battle_core::engine::BattleSession::new(&s, 1), Err(e) if e.contains(ID)));
}

#[test]
fn refresh_applies_parameters_only_on_success_and_binds_both_outcomes() {
    let (mut s, original) = setup();
    let marker = ModifierVariable {
        id: ID.into(),
        key: "value".into(),
        source: Target::SelfUnit,
        holder: Target::ContextTarget,
    };
    let read = |target| Effect::DynamicEnergy {
        target,
        amount: marker.read(),
    };
    let refresh = |rate, ticks| {
        apply(ModifierOptions {
            max_stacks: Some(number(4.)),
            stack_increment: Some(number(5.)),
            duration_ticks: Some(number(ticks)),
            chance: Some(Chance::Fixed(number(rate))),
            variables: vec![("value".into(), number(ticks))],
            on_success: vec![read(Target::SelfUnit)],
            on_failure: vec![read(Target::ContextTarget)],
            ..Default::default()
        })
    };
    s.allies[0].actions = vec![action(
        "refresh",
        vec![original, refresh(1., 7.), refresh(0., 3.)],
    )];
    let result = simulate(&s, 1).unwrap();
    let mark = &state(&result, TARGET).modifiers[0];
    assert_eq!((mark.stacks, mark.remaining_ticks), (4, Some(7)));
    close(state(&result, OWNER).energy, 7.);
    close(state(&result, TARGET).energy, 7.);
}

#[test]
fn explicit_source_owns_the_mark_while_the_action_supplies_inputs_and_outcomes() {
    let (mut s, _) = setup();
    let variable = |key: &str| Expression::Variable { key: key.into() };
    let value = ModifierVariable {
        source: Target::AbilityTarget,
        holder: Target::ContextTarget,
        id: ID.into(),
        key: "input".into(),
    };
    let grant = Effect::ApplyModifier {
        id: ID.into(),
        stacks: variable("initial"),
        target: Target::SelfUnit,
        options: Box::new(ModifierOptions {
            source: Some(Target::AbilityTarget),
            chance: Some(Chance::Fixed(variable("chance"))),
            variables: vec![("input".into(), variable("amount"))],
            on_success: vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: value.read(),
            }],
            ..Default::default()
        }),
    };
    s.allies[0].actions = vec![action(
        "share",
        vec![
            assign("initial", 1.),
            assign("chance", 1.),
            assign("amount", 7.),
            Effect::AddModifier {
                id: ID.into(),
                stacks: number(1.),
                target: Target::SelfUnit,
            },
            grant.clone(),
            grant,
        ],
    )];
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BuffApplied,
        vec![Effect::Energy {
            target: Target::EventSource,
            amount: 1.,
        }],
    ));
    let result = simulate(&s, 1).unwrap();
    let owner = state(&result, OWNER);
    let source = state(&result, TARGET);
    assert!(source.modifiers.is_empty());
    assert_eq!(owner.modifiers.len(), 2);
    for (actor, stacks) in [(OWNER, 1), (TARGET, 2)] {
        assert!(owner
            .modifiers
            .iter()
            .any(|m| m.id == ID && m.source == EventId::Unit(actor) && m.stacks == stacks));
    }
    close(owner.energy, 15.);
    close(source.energy, 2.);
}

#[test]
fn missing_modifier_source_skips_the_whole_application_and_group_sources_error() {
    let (mut s, _) = setup();
    let borrowed = |source| {
        apply(ModifierOptions {
            source: Some(source),
            variables: vec![(
                "unused".into(),
                Expression::Variable {
                    key: "unbound".into(),
                },
            )],
            on_success: vec![count(1.)],
            on_failure: vec![count(2.)],
            ..Default::default()
        })
    };
    s.allies[0].actions = vec![action("missing", vec![borrowed(Target::OwnedMemosprite)])];
    let result = simulate(&s, 1).unwrap();
    assert!(state(&result, TARGET).modifiers.is_empty());
    close(state(&result, OWNER).energy, 0.);
    s.allies[0].actions = vec![action("group", vec![borrowed(Target::AllEnemies)])];
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("unsupported modifier source"));
}

#[test]
fn silent_writes_affect_only_the_current_application_and_keep_branch_effects() {
    for silence_first in [true, false] {
        let (mut s, _) = setup();
        let grant = |silent| {
            apply(ModifierOptions {
                silent,
                max_stacks: Some(number(4.)),
                on_success: vec![count(10.)],
                ..Default::default()
            })
        };
        let mut sequence = vec![grant(true), grant(false)];
        if !silence_first {
            sequence.insert(0, grant(false));
        }
        s.allies[0].actions = vec![action("charge", sequence)];
        let key = ModifierKey::new(ID);
        for (point, amount) in [
            (key.on_add(), 1.),
            (key.on_refresh(), 2.),
            (key.on_stack(), 4.),
            (key.on_success(), 8.),
        ] {
            s.mechanics
                .register_trigger(Trigger::new(OWNER, point, vec![count(amount)]));
        }
        s.mechanics.register_trigger(Trigger::new(
            OWNER,
            BattleEvent::BuffApplied,
            vec![count(16.)],
        ));
        let result = simulate(&s, 1).unwrap();
        assert_eq!(
            state(&result, TARGET).modifiers[0].stacks,
            if silence_first { 2 } else { 3 }
        );
        // 正常首次通知合计 25，正常叠层合计 30，每次成功分支另记 10。
        close(
            state(&result, OWNER).energy,
            if silence_first { 50. } else { 85. },
        );
    }
}

#[test]
fn silent_application_still_ticks_and_removes_the_exact_instance() {
    let (mut s, _) = setup();
    let grant = apply(ModifierOptions {
        silent: true,
        lifetime_step: Some(LifetimeStep::ClockOnly),
        duration_ticks: Some(number(1.)),
        on_success: vec![count(1.)],
        ..Default::default()
    });
    s.allies[0].actions = vec![action("temporary", vec![grant])];
    let key = ModifierKey::new(ID);
    for (point, amount) in [
        (key.on_add(), 10.),
        (key.on_success(), 20.),
        (key.on_remove(), 3.),
    ] {
        s.mechanics
            .register_trigger(Trigger::new(OWNER, point, vec![count(amount)]));
    }
    let result = simulate(&s, 1).unwrap();
    assert!(state(&result, TARGET).modifiers.is_empty());
    close(state(&result, OWNER).energy, 4.);
}
