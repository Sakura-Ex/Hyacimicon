use super::*;
use battle_core::expression::Expression;

const MARK: &str = "cw/status/mark";

fn marked(target: Target, source: Target) -> Condition {
    Condition::HasModifierFrom {
        id: MARK.into(),
        target,
        source,
    }
}

#[test]
fn modifier_source_filter_checks_the_bound_primary_then_the_new_caster() {
    let (hero, enemy) = (UnitId(0), UnitId(1));
    let mut s = scene();
    let initial = timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut(MARK)
        .unwrap()
        .stack_mode = StackMode::ReplaceGlobal;
    s.mechanics
        .register_trigger(Trigger::new(enemy, BattleEvent::BattleStart, vec![initial]));
    let filter = Effect::WithFilteredTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        condition: Condition::All {
            conditions: vec![
                marked(Target::ContextTarget, Target::AbilityTarget),
                Condition::Not {
                    condition: Box::new(marked(Target::ContextTarget, Target::SelfUnit)),
                },
            ],
        },
        effects: vec![count(1.)],
        empty_effects: vec![count(10.)],
    };
    s.allies[0].actions = vec![action(
        "switch",
        vec![
            filter,
            Effect::AddModifier {
                id: MARK.into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AbilityTarget,
            },
        ],
    )];
    // 替换先写入新状态，再以原施加者作为移除事件来源。
    s.mechanics.register_trigger(Trigger::new(
        hero,
        BattleEvent::ModifierRemoved,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::RemovedModifier { id: MARK.into() },
                    marked(Target::EventTarget, Target::ActionCaster),
                    Condition::Not {
                        condition: Box::new(marked(Target::EventTarget, Target::EventSource)),
                    },
                ],
            },
            then_effects: vec![count(20.)],
            else_effects: vec![],
        }],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, hero).energy, 1. + 20.);
    assert_eq!(state(&r, enemy).modifiers[0].source, hero.into());
}

#[test]
fn modifier_source_filter_rejects_searches_and_missing_scopes() {
    for (source, error) in [
        (Target::ContextTarget, "outside a target scope"),
        (
            Target::AllAllies,
            "unsupported modifier source target AllAllies",
        ),
        (
            Target::EnemyRandomUniform,
            "unsupported modifier source target EnemyRandomUniform",
        ),
    ] {
        let mut s = scene();
        s.allies[0].actions = vec![action(
            "check",
            vec![Effect::Conditional {
                condition: marked(Target::AllEnemies, source),
                then_effects: vec![count(1.)],
                else_effects: vec![],
            }],
        )];
        let message = simulate(&s, 1).unwrap_err();
        assert!(message.contains(error), "{message}");
    }
}

#[test]
fn modifier_source_filter_never_substitutes_the_listener_for_an_absent_source() {
    let mut s = scene();
    let mark = timed_status(
        &mut s,
        "mark",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![
            mark,
            Effect::Conditional {
                condition: Condition::All {
                    conditions: vec![
                        marked(Target::SelfUnit, Target::SelfUnit),
                        Condition::Not {
                            condition: Box::new(marked(Target::SelfUnit, Target::EventSource)),
                        },
                    ],
                },
                then_effects: vec![count(1.)],
                else_effects: vec![],
            },
        ],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 1.);
}

#[test]
fn modifier_source_filter_keeps_the_original_source_when_it_dies() {
    let (hero, enemy) = (UnitId(0), UnitId(1));
    let mut s = scene();
    let mark = timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(enemy, BattleEvent::BattleStart, vec![mark]));
    s.mechanics.register_trigger(Trigger::new(
        hero,
        BattleEvent::Death,
        vec![Effect::Conditional {
            condition: marked(Target::SelfUnit, Target::EventTarget),
            then_effects: vec![count(1.)],
            else_effects: vec![],
        }],
    ));
    s.allies[0].actions = vec![action("finish", vec![damage(2000., Target::AbilityTarget)])];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, enemy).hp, 0.);
    close(state(&r, hero).energy, 1.);
}
