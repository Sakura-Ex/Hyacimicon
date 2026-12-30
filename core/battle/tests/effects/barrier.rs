//! 双方共用的屏障按受击组判定一次。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::Expression::Constant,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

fn battle(ally_attacks: bool, effects: Vec<Effect>) -> Scenario {
    let mut a = unit(UnitId(0), 120.);
    let mut b = unit(UnitId(1), 60.);
    let holder = if ally_attacks { b.id } else { a.id };
    if !ally_attacks {
        a.stats.speed = 60.;
        b.stats.speed = 120.;
    }
    let attacker = if ally_attacks { &mut a } else { &mut b };
    attacker.actions = vec![action("strike", effects)];
    let mut s = scenario(vec![a], vec![vec![b]]);
    s.max_actions = 1;
    let m = &mut s.mechanics;
    m.modifier_definitions.insert(
        "field".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::BlockDamageExcludeDot,
                value: Constant { value: 1. },
            }],
        },
    );
    m.register_trigger(Trigger::new(
        holder,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "field".into(),
            target: Target::SelfUnit,
            stacks: Constant { value: 1. },
        }],
    ));
    m.modifier_triggers.insert(
        "field".into(),
        vec![ModifierTrigger {
            event: BattleEvent::AfterBeingAttacked,
            effects: vec![Effect::Conditional {
                condition: Condition::TriggeredBlockDamage,
                then_effects: vec![Effect::RemoveModifier {
                    id: "field".into(),
                    from_any_source: false,
                    target: Target::EventTarget,
                }],
                else_effects: vec![],
            }],
        }],
    );
    s
}

#[test]
fn blocks_all_hits_in_one_group_then_expires_on_either_side() {
    for ally in [true, false] {
        let mut s = battle(
            ally,
            vec![
                damage(20., Target::AllEnemies),
                Effect::TrueDamage {
                    amount: Constant { value: 7. },
                    target: Target::AllEnemies,
                },
                damage(30., Target::AllEnemies),
            ],
        );
        let id = UnitId(if ally { 1 } else { 0 });
        for next in [false, true] {
            if next {
                let attacker = if ally {
                    &mut s.allies[0]
                } else {
                    &mut s.waves[0][0]
                };
                attacker.actions[0]
                    .effects
                    .extend([Effect::AttackFinish, damage(10., Target::AllEnemies)]);
            }
            let r = simulate(&s, 0).unwrap();
            let target = state(&r, id);
            close(target.hp, if next { 990. } else { 1000. });
            assert!(target.modifiers.is_empty());
        }
    }
}

#[test]
fn zero_damage_does_not_spend_a_barrier() {
    let r = simulate(&battle(true, vec![damage(0., Target::AllEnemies)]), 0).unwrap();
    assert_eq!(state(&r, UnitId(1)).modifiers.len(), 1);
}

#[test]
fn area_hit_only_spends_the_barrier_that_blocked_damage() {
    let mut s = battle(true, vec![damage(20., Target::AllEnemies)]);
    let mut other = unit(UnitId(2), 60.);
    other.stats.damage_reduction = 1.;
    s.waves[0].push(other);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "field".into(),
            target: Target::SelfUnit,
            stacks: Constant { value: 1. },
        }],
    ));
    let r = simulate(&s, 0).unwrap();
    assert!(state(&r, UnitId(1)).modifiers.is_empty());
    assert_eq!(state(&r, UnitId(2)).modifiers.len(), 1);
}

fn fire_panel() -> battle_core::elements::ElementProfile {
    use battle_core::elements::Element;
    battle_core::elements::ElementProfile {
        damage_bonus: [(Element::Fire, 0.)].into(),
        resistance: [(Element::Fire, 0.)].into(),
    }
}

#[test]
fn finishing_damage_spends_the_barrier_of_the_parent_attack() {
    use battle_core::elements::{DamageElement, Element};
    let mut s = battle(true, vec![damage(0., Target::AllEnemies)]);
    for id in [UnitId(0), UnitId(1)] {
        s.mechanics.element_profiles.insert(id, fire_panel());
    }
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::AfterAttack,
        vec![Effect::AdditionalDamage {
            from_context: false,
            scale: Scale::Attack,
            ratio: Constant { value: 0. },
            flat: Constant { value: 20. },
            element: DamageElement::Fixed {
                element: Element::Fire,
            },
            attack_type: AttackType::Pursued,
            counts_as_hit: false,
            can_crit: false,
            target: Target::AllEnemies,
        }],
    ));
    let r = simulate(&s, 0).unwrap();
    let target = state(&r, UnitId(1));
    close(target.hp, 1000.);
    assert!(target.modifiers.is_empty());
}

#[test]
fn starskiff_reports_damage_after_the_barrier() {
    let mut s = battle(true, vec![damage(1., Target::AllEnemies)]);
    s.mechanics.element_profiles.insert(UnitId(1), fire_panel());
    s.max_av = 60.;
    s.mechanics.starskiff = Some(Starskiff {
        id: "fleet".into(),
        stats: unit(UnitId(0), 200.).stats,
        element_profile: fire_panel(),
        members: vec![UnitId(0)],
        fire_base_damage: 100.,
        trait_level: 1,
        true_damage_ratio: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::UnitAttacked,
            vec![Effect::SetDynamicValue {
                key: "received".into(),
                target: Target::SelfUnit,
                value: battle_core::expression::Expression::Event {
                    field: EventValue::TargetAttackDamage,
                },
            }],
        )
    });
    let r = simulate(&s, 0).unwrap();
    let target = state(&r, UnitId(1));
    close(target.hp, 1000.);
    assert!(target.modifiers.is_empty());
    close(state(&r, UnitId(0)).dynamic_values[&"received".into()], 0.);
}

#[test]
fn independent_axis_only_notifies_confirmed_fire_targets() {
    let (actor, first, second) = (UnitId(0), UnitId(1), UnitId(2));
    let mut revived = unit(first, 1.);
    revived.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let mut s = scenario(vec![unit(actor, 1.)], vec![vec![revived, unit(second, 1.)]]);
    s.max_actions = 1;
    for id in [first, second] {
        s.mechanics.element_profiles.insert(id, fire_panel());
        for (event, amount) in [
            (BattleEvent::AfterBeingAttacked, 1.),
            (BattleEvent::UnitAttacked, 10.),
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(id.into()),
                ..Trigger::new(
                    id,
                    event,
                    vec![Effect::Energy {
                        amount,
                        target: Target::SelfUnit,
                    }],
                )
            });
        }
    }
    s.mechanics.starskiff = Some(Starskiff {
        id: "fleet".into(),
        stats: unit(actor, 200.).stats,
        element_profile: fire_panel(),
        members: vec![actor],
        fire_base_damage: 100.,
        trait_level: 1,
        true_damage_ratio: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(first.into()),
        ..Trigger::new(
            first,
            BattleEvent::BeforeBeingAttacked,
            vec![Effect::ForceDefeatSelf],
        )
    });
    let r = simulate(&s, 0).unwrap();
    // 第一人换命后仍然在场，旧火伤的受击资格没有确认。
    assert_eq!((state(&r, first).hp, state(&r, first).energy), (500., 0.));
    assert_eq!(state(&r, second).energy, 11.);
    close(state(&r, second).hp, 900.);
}

#[test]
fn fixed_base_damage_still_consumes_the_barrier() {
    let s = battle(
        true,
        vec![Effect::TraitDamage {
            element: battle_core::elements::Element::Physical,
            amount: 100.,
            target: Target::AllEnemies,
        }],
    );
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(1));
    close(u.hp, 1000.);
    assert!(u.modifiers.is_empty());
}
