//! 状态监听的来源、生命周期与控制保护。
use crate::common::{action, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

const VICTIM: UnitId = UnitId(0);
const CASTER: UnitId = UnitId(1);
const ATTACKER: UnitId = UnitId(2);

fn add(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: Expression::Constant { value: 1. },
    }
}

fn encounter(kill_caster: bool, protected: bool) -> Scenario {
    // 开战时 CASTER 留下震荡。VICTIM 先行动，随后 ATTACKER 打中 VICTIM。
    let mut victim = unit(VICTIM, 140.);
    victim.actions = vec![action("counter", vec![damage(2., Target::AllEnemies)])];
    let mut caster = unit(CASTER, 1.);
    if kill_caster {
        caster.initial_hp = 1.;
    }
    let mut attacker = unit(ATTACKER, 100.);
    attacker.actions = vec![action("strike", vec![damage(1., Target::AllEnemies)])];
    let mut s = scenario(vec![victim], vec![vec![caster, attacker]]);
    s.max_actions = 2;
    let m = &mut s.mechanics;
    let mark = ModifierDefinition {
        stack_mode: StackMode::ReplaceGlobal,
        max_stacks: 1,
        lifetime: Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks: 2,
        }),
        properties: vec![],
    };
    m.modifier_definitions
        .insert("unstable".into(), mark.clone());
    m.modifier_definitions.insert(
        "shake".into(),
        ModifierDefinition {
            properties: vec![PropertyChange {
                property: Property::Restrict(Permission::Action),
                value: Expression::Constant { value: 1. },
            }],
            ..mark.clone()
        },
    );
    for (id, kind) in [
        ("unstable", StatusKind::Debuff),
        ("shake", StatusKind::Control),
    ] {
        m.status_rules.insert(
            id.into(),
            StatusRule {
                kind,
                dispellable: true,
                chance: None,
            },
        );
    }
    m.register_trigger(Trigger::new(
        CASTER,
        BattleEvent::BattleStart,
        vec![add("unstable", Target::AllEnemies)],
    ));
    if protected {
        m.modifier_definitions.insert("guard".into(), mark);
        m.control_resists.insert("guard".into());
        m.register_trigger(Trigger::new(
            VICTIM,
            BattleEvent::BattleStart,
            vec![add("guard", Target::SelfUnit)],
        ));
    }

    m.modifier_triggers.insert(
        "unstable".into(),
        vec![ModifierTrigger {
            event: BattleEvent::AfterBeingAttacked,
            effects: vec![
                add("shake", Target::EventTarget),
                Effect::RemoveModifier {
                    id: "unstable".into(),
                    from_any_source: false,
                    target: Target::EventTarget,
                },
            ],
        }],
    );
    s
}

#[test]
fn mark_uses_the_original_source_even_after_defeat() {
    for dead in [false, true] {
        let r = simulate(&encounter(dead, false), 11).unwrap();
        assert_eq!(state(&r, CASTER).alive, !dead);
        let marks = &state(&r, VICTIM).modifiers;
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].id, "shake");
        assert_eq!(marks[0].source, CASTER.into());
        let protected = simulate(&encounter(dead, true), 11).unwrap();
        assert!(state(&protected, VICTIM).modifiers.is_empty());
    }
}

#[test]
fn expired_or_cleansed_marks_do_not_react() {
    for cleanse in [false, true] {
        let mut s = encounter(true, true);
        if cleanse {
            s.allies[0].actions[0].effects.push(Effect::Dispel {
                kind: StatusKind::Debuff,
                count: None,
                target: Target::SelfUnit,
            });
        } else {
            s.mechanics
                .modifier_definitions
                .get_mut("unstable")
                .unwrap()
                .lifetime
                .as_mut()
                .unwrap()
                .ticks = 1;
        }
        let r = simulate(&s, 11).unwrap();
        let marks = &state(&r, VICTIM).modifiers;
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].id, "guard");
    }
}

#[test]
fn reapplying_the_same_mark_does_not_inherit_a_pending_response() {
    let mut s = encounter(false, false);
    let rules = s.mechanics.modifier_triggers.get_mut("unstable").unwrap();
    rules.insert(
        0,
        ModifierTrigger {
            event: BattleEvent::AfterBeingAttacked,
            effects: vec![
                Effect::RemoveModifier {
                    id: "unstable".into(),
                    from_any_source: false,
                    target: Target::EventTarget,
                },
                add("unstable", Target::EventTarget),
            ],
        },
    );
    let r = simulate(&s, 11).unwrap();
    let marks = &state(&r, VICTIM).modifiers;
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].id, "unstable");
}

#[test]
fn stacking_or_refreshing_keeps_the_remaining_responses() {
    for cap in [2, 1] {
        let mut s = encounter(false, false);
        let m = &mut s.mechanics;
        let mark = m.modifier_definitions.get_mut("unstable").unwrap();
        mark.stack_mode = StackMode::AddBySource;
        mark.max_stacks = cap;
        let rules = m.modifier_triggers.get_mut("unstable").unwrap();
        rules[0].effects = vec![add("shake", Target::EventTarget)];
        rules.insert(
            0,
            ModifierTrigger {
                event: BattleEvent::AfterBeingAttacked,
                effects: vec![add("unstable", Target::EventTarget)],
            },
        );

        let r = simulate(&s, 11).unwrap();
        let marks = &state(&r, VICTIM).modifiers;
        assert_eq!(
            marks.iter().find(|m| m.id == "unstable").unwrap().stacks,
            cap
        );
        assert!(marks.iter().any(|m| m.id == "shake"), "cap={cap}");
    }
}
