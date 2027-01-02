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

#[test]
fn target_hit_listener_keeps_caster_panel_and_reads_current_vulnerability() {
    use battle_core::elements::{DamageElement, Element, ElementProfile};
    let mut s = encounter(false, false);
    for id in [VICTIM, CASTER, ATTACKER] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Imaginary, 0.)].into(),
                resistance: [(Element::Imaginary, 0.)].into(),
            },
        );
    }
    let m = &mut s.mechanics;
    m.modifier_triggers.clear();
    m.modifier_damage_snapshots
        .insert("unstable".into(), Element::Imaginary);
    m.modifier_target_triggers.insert(
        "unstable".into(),
        vec![ModifierTrigger {
            event: BattleEvent::Hit,
            effects: vec![Effect::AdditionalDamage {
                from_context: false,
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 1. },
                flat: Expression::Constant { value: 0. },
                element: DamageElement::Fixed {
                    element: Element::Imaginary,
                },
                attack_type: AttackType::Pursued,
                can_crit: false,
                target: Target::EventTarget,
                counts_as_hit: false,
            }],
        }],
    );
    for (key, property, target) in [
        ("bonus", Property::DamageBonus, Target::SelfUnit),
        ("weak", Property::Vulnerability, Target::AllEnemies),
    ] {
        let mut mark = m.modifier_definitions["unstable"].clone();
        mark.properties.push(PropertyChange {
            property,
            value: Expression::Constant { value: 1. },
        });
        m.modifier_definitions.insert(key.into(), mark);
        m.register_trigger(Trigger::new(
            CASTER,
            BattleEvent::BattleStart,
            vec![add(key, target)],
        ));
    }
    s.waves[0][1].actions[0]
        .effects
        .push(damage(1., Target::AllEnemies));
    let r = simulate(&s, 7).unwrap();
    // 每段为 (1 点直接伤害 + 10 点施加时攻击力) × 2 倍实时易伤。
    crate::common::close(state(&r, VICTIM).hp, 956.);
}

#[test]
fn committed_hit_keeps_the_triggering_instance_after_source_revival() {
    let mut s = encounter(false, false);
    s.max_actions = 1;
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            VICTIM,
            BattleEvent::Hit,
            vec![damage(1500., Target::EventSource)],
        )
    });
    let gain = |amount| Effect::Energy {
        target: Target::AllEnemies,
        amount,
    };
    let consume = Effect::WithCommittedHit {
        effect: Box::new(damage(10., Target::AllEnemies)),
        on_each: vec![Effect::Conditional {
            condition: Condition::OutcomeSourceCurrent,
            then_effects: vec![],
            else_effects: vec![
                Effect::RemoveSelfModifier,
                Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 1.,
                },
            ],
        }],
        on_complete: vec![],
    };
    s.mechanics.modifier_triggers.insert(
        "unstable".into(),
        vec![ModifierTrigger {
            event: BattleEvent::TurnStart,
            effects: vec![consume, gain(10.)],
        }],
    );
    let r = simulate(&s, 11).unwrap();
    let holder = state(&r, VICTIM);
    assert_eq!((holder.hp, holder.energy), (990., 1.));
    assert!(holder.modifiers.is_empty());
    assert_eq!(state(&r, CASTER).hp, 498.);
}
