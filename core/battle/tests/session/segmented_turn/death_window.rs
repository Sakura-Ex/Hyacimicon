//! 首击保留致死帧，选段返回后显式写入待判死者，最后补结算。
use super::*;
use battle_core::expression::Expression as E;

fn guarded(condition: Condition, effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: effects,
        else_effects: vec![],
    }
}

fn lethal() -> Effect {
    Effect::AttackInstance {
        effects: vec![damage(1000., Target::AbilityTarget)],
    }
}

fn mark(include: bool, target: Target) -> Effect {
    Effect::ApplyModifier {
        id: "late".into(),
        target,
        stacks: E::Constant { value: 1. },
        options: Box::new(ModifierOptions {
            include_pending_death: include,
            on_success: vec![gain(Target::SelfUnit, 2.)],
            ..Default::default()
        }),
    }
}

fn split(explicit: bool) -> Scenario {
    let mut effects = vec![
        Effect::OpenDeathWindow,
        lethal(),
        select(),
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingPendingDeath {
                    include_unselectable: false,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![guarded(
                Condition::TargetLife {
                    target: Target::ContextTarget,
                    state: UnitLifeState::PendingDeath,
                },
                vec![
                    gain(Target::SelfUnit, 1.),
                    mark(false, Target::ContextTarget),
                    mark(true, Target::ContextTarget),
                ],
            )],
        },
        Effect::AttackInstance {
            effects: vec![damage(2., Target::AbilityTarget)],
        },
    ];
    if explicit {
        effects.extend([Effect::CloseDeathWindow, Effect::CloseDeathWindow]);
    }
    let mut s = scene(effects);
    war_buff(&mut s, "late", &[]);
    s.mechanics
        .triggers
        .push(hook(BattleEvent::Death, gain(Target::SelfUnit, 4.)));
    s.mechanics.triggers.push(hook(
        BattleEvent::Kill,
        guarded(
            Condition::HadModifierBeforeDeath {
                id: "late".into(),
                target: Target::EventTarget,
                source: Some(Target::SelfUnit),
            },
            vec![gain(Target::SelfUnit, 8.)],
        ),
    ));
    s.mechanics.triggers.push(hook(
        BattleEvent::Death,
        Effect::SetDynamicValue {
            key: "lethal".into(),
            target: Target::SelfUnit,
            value: E::Event {
                field: EventValue::AttackId,
            },
        },
    ));
    s
}

#[test]
fn lethal_frame_survives_a_real_decision_and_a_fork() {
    for explicit in [true, false] {
        let s = split(explicit);
        let mut session = BattleSession::new(&s, 11).unwrap();
        let (id, op) = segment(&mut session);
        assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [UnitId(2)]);
        let mut branch = session.fork().unwrap();
        session.submit_targeted(id, op.clone(), UnitId(2)).unwrap();
        branch.submit(id, Some(op)).unwrap();
        for r in [done(session), done(branch), simulate(&s, 11).unwrap()] {
            let caster = state(&r, UnitId(0));
            close(caster.energy, 15.);
            close(caster.dynamic_values[&"lethal".into()], 1.);
            assert!(!state(&r, UnitId(1)).alive);
            close(state(&r, UnitId(2)).hp, 998.);
        }
    }
}

#[test]
fn exemption_consumes_the_pending_life_once_without_healing_or_kill() {
    let mut s = split(true);
    for value in [13., 92.] {
        s.mechanics.triggers.push(hook(
            BattleEvent::BeforeIncapacitation,
            Effect::AvertDeath {
                hp: E::Constant { value },
            },
        ));
    }
    let r = simulate(&s, 11).unwrap();
    close(state(&r, UnitId(1)).hp, 13.);
    close(state(&r, UnitId(0)).energy, 3.);
    assert!(state(&r, UnitId(1)).alive);
    assert!(!state(&r, UnitId(0))
        .dynamic_values
        .contains_key(&"lethal".into()));
}

#[test]
fn an_insert_cannot_borrow_the_parents_pending_targets() {
    let mut s = scene(vec![
        Effect::OpenDeathWindow,
        lethal(),
        Effect::ResolveAttackInserts,
        gain(Target::SelfUnit, 1.),
        Effect::CloseDeathWindow,
    ]);
    s.max_actions = 2;
    s.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("another", vec![damage(7., Target::AllEnemies)])
    });
    s.mechanics.triggers.push(Trigger {
        action: Some("split".into()),
        uses: 1,
        ..Trigger::new(
            UnitId(0),
            BattleEvent::Hit,
            vec![Effect::RequestAttackInsert {
                action: "another".into(),
            }],
        )
    });
    s.mechanics.triggers.push(Trigger {
        action: Some("another".into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::Hit,
            vec![gain(Target::SelfUnit, 2.)],
        )
    });
    let r = simulate(&s, 0).unwrap();
    close(state(&r, UnitId(0)).energy, 3.);
    close(state(&r, UnitId(2)).hp, 993.);
}

#[test]
fn unrelated_event_cannot_close_the_suspended_cast_window() {
    let mut s = scene(vec![Effect::OpenDeathWindow, lethal()]);
    s.mechanics
        .triggers
        .push(hook(BattleEvent::Hit, Effect::CloseDeathWindow));
    assert!(simulate(&s, 0).unwrap_err().contains("top-level cast"));
}

#[test]
fn wrapped_window_spans_a_decision_and_settles_before_the_next_task() {
    let mut s = split(true);
    let effects = &mut s.allies[0].actions[0].effects;
    for effect in effects {
        if matches!(effect, Effect::OpenDeathWindow | Effect::CloseDeathWindow) {
            *effect = ability_branch(vec![effect.clone()]);
        }
    }
    s.allies[0].actions[0]
        .effects
        .push(Effect::SetDynamicValue {
            target: Target::SelfUnit,
            key: "settled".into(),
            value: E::TargetEnergy {
                target: Target::SelfUnit,
            },
        });
    let mut session = BattleSession::new(&s, 11).unwrap();
    let (id, op) = segment(&mut session);
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    let result = done(session);
    let caster = state(&result, UnitId(0));
    close(caster.dynamic_values[&"settled".into()], 15.);
    close(caster.energy, 15.);
    close(caster.dynamic_values[&"lethal".into()], 1.);
    assert!(!state(&result, UnitId(1)).alive);
}

#[test]
fn nested_attack_frames_cannot_change_the_cast_death_window() {
    for operation in [Effect::OpenDeathWindow, Effect::CloseDeathWindow] {
        let effects = vec![ability_branch(vec![operation])];
        for nested in [
            Effect::AttackSegment {
                effects: effects.clone(),
            },
            Effect::AttackInstance {
                effects: effects.clone(),
            },
        ] {
            let s = scene(vec![Effect::OpenDeathWindow, nested]);
            let err = simulate(&s, 11).unwrap_err();
            assert!(err.contains("cast"), "{err}");
        }
    }
}
