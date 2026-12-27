//! 同段先扣至零的护卫仍可承接指定份额，退场后不再分摊。
use crate::common::*;
use battle_core::{
    elements::{Element, ElementProfile},
    engine::simulate,
    model::*,
};

const HERO: UnitId = UnitId(0);
const GUARD: UnitId = UnitId(1);
const ALLY: UnitId = UnitId(2);

fn scene(rule: AttackShareRecipient, effects: Vec<Effect>) -> Scenario {
    sharing_scene(rule, effects, false)
}

fn sharing_scene(rule: AttackShareRecipient, effects: Vec<Effect>, allied_guard: bool) -> Scenario {
    let (attacker, guard, protected) = if allied_guard {
        (UnitId(2), UnitId(0), UnitId(1))
    } else {
        (HERO, GUARD, ALLY)
    };
    let mut actor = unit(attacker, 200.);
    actor.actions = vec![action("hit", effects)];
    let defenders = vec![unit(guard, 10.), unit(protected, 10.)];
    let mut s = if allied_guard {
        scenario(defenders, vec![vec![actor]])
    } else {
        scenario(vec![actor], vec![defenders])
    };
    s.max_actions = 1;
    for id in [HERO, GUARD, ALLY] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.)].into(),
                resistance: [(Element::Fire, 0.)].into(),
            },
        );
    }
    use battle_core::modifiers::{ModifierDefinition, StackMode};
    s.mechanics.modifier_definitions.insert(
        "guard".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    let apply = Effect::AddModifier {
        id: "guard".into(),
        target: Target::AllAllies,
        stacks: battle_core::expression::Expression::Constant { value: 1. },
    };
    s.mechanics.damage_shares.insert("guard".into(), 1.);
    s.mechanics
        .attack_damage_shares
        .insert("guard".into(), rule);
    s.mechanics
        .register_trigger(Trigger::new(guard, BattleEvent::BattleStart, vec![apply]));
    s.mechanics.register_trigger(Trigger::new(
        attacker,
        BattleEvent::DamageResolved,
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::SharedDamage,
            },
            then_effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        }],
    ));
    s
}

#[test]
fn shared_elation_uses_each_recipients_own_vulnerability() {
    use battle_core::{
        expression::Expression as X,
        modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
    };
    let mut s = scene(
        AttackShareRecipient::Alive,
        vec![Effect::ElationDamage {
            element: Element::Fire,
            ratio: 1.,
            target: Target::AllEnemies,
        }],
    );
    s.allies[0].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("moment", vec![])
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        performers: vec![AhaPerformer {
            owner: HERO,
            number: 1,
            action: "moment".into(),
            promoted_action: None,
        }],
        ..Default::default()
    });
    s.mechanics.damage_shares.insert("guard".into(), 0.5);
    let baseline = simulate(&s, 1).unwrap();
    let half = 1000. - state(&baseline, ALLY).hp;
    assert!(half > 0.);
    close(1000. - state(&baseline, GUARD).hp, 3. * half);
    for (holder, id, value) in [(GUARD, "guard_bonus", 0.2), (ALLY, "ally_bonus", 0.4)] {
        s.mechanics.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceGlobal,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::ElationVulnerability,
                    value: X::Constant { value },
                }],
            },
        );
        s.mechanics.register_trigger(Trigger::new(
            holder,
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: id.into(),
                target: Target::SelfUnit,
                stacks: X::Constant { value: 1. },
            }],
        ));
    }
    let r = simulate(&s, 1).unwrap();
    close(state(&r, GUARD).hp, 1000. - 3. * half * 1.2);
    close(state(&r, ALLY).hp, 1000. - half * 1.4);
}

#[test]
fn the_pending_zero_window_ends_before_the_next_hit() {
    for (rule, shares) in [
        (AttackShareRecipient::Alive, 0.),
        (AttackShareRecipient::AliveOrPendingZero, 1.),
    ] {
        let hit = damage(100., Target::AllEnemies);
        let mut s = scene(rule, vec![hit.clone(), hit]);
        s.waves[0][0].initial_hp = 50.;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, GUARD).hp, 0.);
        close(state(&r, ALLY).hp, 900.);
        close(state(&r, HERO).energy, shares);
    }
}

#[test]
fn shares_only_attack_hits_and_preserves_ordinary_dot_sharing() {
    for attack_only in [true, false] {
        let mut s = scene(
            AttackShareRecipient::Alive,
            vec![
                damage(100., Target::AllEnemies),
                Effect::InstantDot {
                    element: Element::Fire,
                    ratio: 1.,
                    target: Target::AllEnemies,
                },
            ],
        );
        if !attack_only {
            s.mechanics.attack_damage_shares.clear();
        }
        let r = simulate(&s, 1).unwrap();
        close(state(&r, GUARD).hp, if attack_only { 790. } else { 780. });
        close(state(&r, ALLY).hp, if attack_only { 990. } else { 1000. });
        close(state(&r, HERO).energy, if attack_only { 1. } else { 2. });
    }
}

#[test]
fn a_modifier_can_consume_protection_after_the_whole_attack() {
    let hit = damage(50., Target::AllEnemies);
    let mut s = scene(
        AttackShareRecipient::Alive,
        vec![
            Effect::AttackInstance {
                effects: vec![hit.clone(), hit.clone()],
            },
            Effect::AttackInstance { effects: vec![hit] },
        ],
    );
    s.mechanics.modifier_triggers.insert(
        "guard".into(),
        vec![ModifierTrigger {
            event: BattleEvent::AfterBeingAttacked,
            effects: vec![Effect::RemoveModifier {
                id: "guard".into(),
                target: Target::EventTarget,
                from_any_source: false,
            }],
        }],
    );
    let r = simulate(&s, 1).unwrap();
    close(state(&r, GUARD).hp, 750.);
    close(state(&r, ALLY).hp, 950.);
    close(state(&r, HERO).energy, 2.);
}

#[test]
fn orphan_attack_share_registration_is_rejected() {
    let mut s = scene(
        AttackShareRecipient::Alive,
        vec![damage(10., Target::AllEnemies)],
    );
    s.mechanics.damage_shares.clear();
    assert!(simulate(&s, 1).unwrap_err().contains("guard"));
}

#[test]
fn an_allied_guard_uses_the_same_registered_window() {
    for (rule, shares) in [
        (AttackShareRecipient::Alive, 0.),
        (AttackShareRecipient::AliveOrPendingZero, 1.),
    ] {
        let mut s = sharing_scene(rule, vec![damage(100., Target::AllEnemies)], true);
        s.allies[0].initial_hp = 50.;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).energy, shares);
    }
}

#[test]
fn a_pending_provider_can_spend_its_own_charge_to_rescue_another_recipient() {
    use battle_core::expression::Expression;
    let mut s = sharing_scene(
        AttackShareRecipient::AliveOrPendingZero,
        vec![damage(100., Target::AllEnemies)],
        true,
    );
    let (first, provider) = (UnitId(0), UnitId(1));
    s.mechanics.damage_shares.insert("guard".into(), 0.5);
    s.allies[0].initial_hp = 50.;
    s.allies[1].initial_hp = 40.;
    for (owner, key) in [(first, "ordinary"), (provider, "spent")] {
        s.mechanics
            .dynamic_values
            .insert(owner, [(key.into(), 0.)].into());
    }
    let write = |key: &str, target| Effect::SetDynamicValue {
        key: key.into(),
        target,
        value: Expression::Constant { value: 1. },
    };
    // 两人都已扣到零。提供者可以响应濒死事件，其他受击回调继续按存活条件过滤。
    for (event, effects) in [
        (
            BattleEvent::UnitHpLost,
            vec![write("ordinary", Target::EventTarget)],
        ),
        (
            BattleEvent::BeforeIncapacitation,
            vec![
                write("spent", Target::SelfUnit),
                Effect::RestoreEventHp { fraction: 0.25 },
            ],
        ),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(first.into()),
            ..Trigger::new(provider, event, effects)
        });
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, first).hp, 250.);
    assert!(!state(&r, provider).alive);
    close(state(&r, provider).dynamic_values[&"spent".into()], 1.);
    close(state(&r, first).dynamic_values[&"ordinary".into()], 0.);
}

#[test]
fn a_pending_provider_can_remove_its_own_status_during_rescue() {
    let mut s = sharing_scene(
        AttackShareRecipient::AliveOrPendingZero,
        vec![damage(100., Target::AllEnemies)],
        true,
    );
    let (first, provider) = (UnitId(0), UnitId(1));
    s.mechanics.damage_shares.insert("guard".into(), 0.5);
    s.allies[0].initial_hp = 50.;
    s.allies[1].initial_hp = 40.;
    s.mechanics
        .modifier_definitions
        .get_mut("guard")
        .unwrap()
        .stack_mode = battle_core::modifiers::StackMode::ReplaceGroup(7);
    let rescue = Effect::RestoreEventHp { fraction: 0.25 };
    // 施救者在本人获救前消耗状态，队友身上的同名状态仍在。
    s.mechanics.register_trigger(Trigger {
        subject: Some(first.into()),
        ..Trigger::new(
            provider,
            BattleEvent::BeforeIncapacitation,
            vec![
                Effect::Conditional {
                    condition: Condition::HasModifierGroup {
                        group: 7,
                        target: Target::SelfUnit,
                    },
                    then_effects: vec![Effect::RemoveModifier {
                        id: "guard".into(),
                        target: Target::SelfUnit,
                        from_any_source: true,
                    }],
                    else_effects: vec![],
                },
                rescue.clone(),
            ],
        )
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(provider.into()),
        ..Trigger::new(first, BattleEvent::BeforeIncapacitation, vec![rescue])
    });
    let r = simulate(&s, 42).unwrap();
    for id in [first, provider] {
        close(state(&r, id).hp, 250.);
        assert_eq!(
            state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id.as_str() == "guard"),
            id == first
        );
    }
}

#[test]
fn a_guard_can_check_a_survivor_while_pending_but_not_after_death() {
    let (guard, recipient) = (UnitId(0), UnitId(1));
    for (initial_hp, expected) in [(50., 3.), (1000., 16.)] {
        let mut s = sharing_scene(
            AttackShareRecipient::AliveOrPendingZero,
            vec![
                damage(100., Target::AllEnemies),
                damage(100., Target::AllEnemies),
            ],
            true,
        );
        s.mechanics.damage_shares.insert("guard".into(), 0.5);
        s.allies[0].initial_hp = initial_hp;
        let report = |amount| Effect::Energy {
            amount,
            target: Target::EventTarget,
        };
        for (event, effects) in [
            (BattleEvent::UnitHpLost, vec![report(5.)]),
            (
                BattleEvent::HpGuardCheck,
                vec![
                    Effect::Conditional {
                        condition: Condition::EventFlag {
                            flag: EventFlag::TargetIsSelf,
                        },
                        then_effects: vec![report(50.)],
                        else_effects: vec![report(1.)],
                    },
                    report(2.),
                ],
            ),
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(recipient.into()),
                ..Trigger::new(guard, event, effects)
            });
        }
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, guard).alive, initial_hp > 50.);
        // 存活时两段均响应普通与防护事件。归零时仅第一段的防护事件可响应。
        close(state(&r, recipient).energy, expected);
    }
}
