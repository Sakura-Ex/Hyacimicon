//! 同段先扣至零的护卫仍可承接指定份额，退场后不再分摊。
mod deferred;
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
fn observing_completion_preserves_shares_during_ability_initialization() {
    let mut s = scene(
        AttackShareRecipient::Alive,
        vec![
            damage(10., Target::AllEnemies),
            Effect::AttackFinish,
            Effect::AddAbility {
                id: "relay".into(),
                target: Target::SelfUnit,
                variables: vec![],
            },
        ],
    );
    s.mechanics.ability_lifecycles.insert(
        "relay".into(),
        AbilityLifecycle {
            on_add: vec![damage(20., Target::AllEnemies), Effect::AttackFinish],
            on_remove: vec![],
        },
    );
    let baseline = simulate(&s, 1).unwrap();
    s.mechanics
        .register_trigger(Trigger::new(HERO, BattleEvent::AttackCompleted, vec![]));
    let observed = simulate(&s, 1).unwrap();
    #[cfg(feature = "diagnostics")]
    assert_eq!(
        serde_json::to_value(&baseline).unwrap(),
        serde_json::to_value(&observed).unwrap()
    );
    for result in [&baseline, &observed] {
        // 两段都攻击两人，护卫承担自己的伤害和队友的全部份额。
        close(state(result, ALLY).hp, 1000.);
        close(state(result, GUARD).hp, 940.);
        close(state(result, HERO).energy, 2.);
    }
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
fn both_zero_hp_recipients_can_spend_a_rescue_before_death() {
    use battle_core::{expression::Expression, modifiers::StackMode, variables::VariableRegistrar};
    let (recipient, provider) = (UnitId(0), UnitId(1));
    let mut s = sharing_scene(
        AttackShareRecipient::AliveOrPendingZero,
        vec![damage(120., Target::AllEnemies)],
        true,
    );
    s.mechanics.damage_shares.insert("guard".into(), 0.5);
    s.mechanics
        .modifier_definitions
        .get_mut("guard")
        .unwrap()
        .stack_mode = StackMode::ReplaceGroup(11);
    s.allies[0].initial_hp = 45.;
    s.allies[1].initial_hp = 35.;
    let charge = s
        .mechanics
        .variables_for(provider)
        .variable("charge", 1.)
        .unwrap();
    let spend = Effect::Conditional {
        condition: Condition::HasModifierGroup {
            group: 11,
            target: Target::SelfUnit,
        },
        then_effects: vec![
            Effect::SetLocalVariable {
                id: charge,
                value: Expression::Constant { value: 0. },
            },
            Effect::SetDynamicValue {
                key: "spent".into(),
                value: Expression::Constant { value: 1. },
                target: Target::SelfUnit,
            },
            Effect::RemoveModifier {
                id: "guard".into(),
                target: Target::SelfUnit,
                from_any_source: true,
            },
            Effect::PreventDeathByHealer {
                ratio: 0.1,
                flat: 25.,
            },
        ],
        else_effects: vec![],
    };
    s.mechanics.register_trigger(Trigger {
        subject: Some(recipient.into()),
        ..Trigger::new(provider, BattleEvent::BeforeIncapacitation, vec![spend])
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(provider.into()),
        ..Trigger::new(
            recipient,
            BattleEvent::BeforeIncapacitation,
            vec![Effect::RestoreEventHpPoints { amount: 80. }],
        )
    });
    let result = simulate(&s, 42).unwrap();
    close(state(&result, recipient).hp, 125.);
    close(state(&result, provider).hp, 80.);
    close(
        state(&result, provider).dynamic_values[&"charge".into()],
        0.,
    );
    close(state(&result, provider).dynamic_values[&"spent".into()], 1.);
    assert!(state(&result, provider).modifiers.is_empty());
    assert_eq!(state(&result, recipient).modifiers.len(), 1);
}

#[test]
fn pending_guard_only_responds_to_protection_until_death() {
    let (provider, survivor) = (UnitId(0), UnitId(1));
    let mut s = sharing_scene(
        AttackShareRecipient::AliveOrPendingZero,
        vec![
            damage(100., Target::AllEnemies),
            damage(100., Target::AllEnemies),
        ],
        true,
    );
    s.mechanics.damage_shares.insert("guard".into(), 0.5);
    s.allies[0].initial_hp = 30.;
    for (event, amount) in [
        (BattleEvent::HpGuardCheck, 3.),
        (BattleEvent::UnitHpLost, 20.),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(survivor.into()),
            ..Trigger::new(
                provider,
                event,
                vec![Effect::Energy {
                    amount,
                    target: Target::EventTarget,
                }],
            )
        });
    }
    let result = simulate(&s, 42).unwrap();
    assert!(!state(&result, provider).alive);
    close(state(&result, survivor).energy, 3.);
}

#[test]
fn hp_guard_can_spend_its_own_charge_while_awaiting_a_death_check() {
    use battle_core::{expression::Expression, variables::VariableRegistrar};
    let (guard, survivor) = (UnitId(0), UnitId(1));
    for pending in [false, true] {
        let mut s = sharing_scene(
            AttackShareRecipient::AliveOrPendingZero,
            vec![damage(100., Target::AllEnemies)],
            true,
        );
        s.mechanics.damage_shares.insert("guard".into(), 0.5);
        if pending {
            s.allies[0].initial_hp = 30.;
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
        }
        let charge = s
            .mechanics
            .variables_for(guard)
            .variable("charge", 1.)
            .unwrap();
        let mark = war_buff(&mut s, "one_use", &[]);
        s.mechanics
            .register_trigger(Trigger::new(guard, BattleEvent::BattleStart, vec![mark]));
        let protect = Effect::Conditional {
            condition: Condition::HasModifier {
                id: "one_use".into(),
                target: Target::SelfUnit,
            },
            then_effects: vec![
                Effect::SetLocalVariable {
                    id: charge,
                    value: Expression::Constant { value: 0. },
                },
                Effect::RemoveModifier {
                    id: "one_use".into(),
                    from_any_source: false,
                    target: Target::SelfUnit,
                },
                Effect::Energy {
                    amount: 7.,
                    target: Target::EventTarget,
                },
            ],
            else_effects: vec![],
        };
        s.mechanics.register_trigger(Trigger {
            subject: Some(survivor.into()),
            ..Trigger::new(guard, BattleEvent::HpGuardCheck, vec![protect])
        });
        let result = simulate(&s, 42).unwrap();
        close(state(&result, survivor).energy, 7.);
        let provider = state(&result, guard);
        close(provider.hp, if pending { 500. } else { 850. });
        close(provider.dynamic_values[&"charge".into()], 0.);
        assert!(!provider.modifiers.iter().any(|m| m.id == "one_use"));
    }
}

fn formula_hit(attack_type: AttackType, target: Target) -> Effect {
    use battle_core::{elements::DamageElement, expression::Expression as E};
    Effect::FormulaDamage {
        scale: Scale::Attack,
        ratio: E::Constant { value: 0. },
        flat: E::Constant { value: 10. },
        element: DamageElement::Fixed {
            element: Element::Fire,
        },
        attack_type,
        final_formula: FinalFormulaType::Default,
        can_crit: false,
        nonlethal: false,
        target,
    }
}

fn active_dot(target: Target) -> Effect {
    Effect::DotAttack {
        element: Element::Fire,
        ratio: 1.,
        target,
    }
}

fn observe_attack_targets(effects: Vec<Effect>) -> BattleResult {
    let mut s = scene(AttackShareRecipient::Alive, effects);
    for (event, amount) in [
        (BattleEvent::BeforeAttackHit, 1.),
        (BattleEvent::ActionTargetResolved, 5.),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            event,
            vec![Effect::Energy {
                target: Target::EventTarget,
                amount,
            }],
        ));
    }
    simulate(&s, 1).unwrap()
}

#[test]
fn instant_formula_dot_does_not_preview_an_attack() {
    let dot = formula_hit(AttackType::Dot, Target::AllEnemies);
    let selected = TargetPattern::All.with_effects(
        TargetSide::Opposing,
        vec![formula_hit(AttackType::Dot, Target::ContextTarget)],
    );
    for effects in [
        vec![dot.clone()],
        vec![damage(1., Target::SelfUnit), dot.clone()],
        vec![Effect::AttackInstance { effects: vec![dot] }],
        vec![damage(1., Target::SelfUnit), selected],
    ] {
        let r = observe_attack_targets(effects);
        for id in [GUARD, ALLY] {
            close(state(&r, id).hp, 990.);
            close(state(&r, id).energy, 0.);
        }
        close(state(&r, HERO).energy, 0.);
    }
}

#[test]
fn direct_formula_and_active_dot_keep_their_attack_notifications() {
    // 限定分摊跳过持续伤害，两种主动命中都要通知实际受击者。
    let direct = formula_hit(AttackType::Direct, Target::AllEnemies);
    let dot = active_dot(Target::AllEnemies);
    for (hit, guard_hp, ally_hp, shares) in [(direct, 980., 1000., 1.), (dot, 990., 990., 0.)] {
        let r = observe_attack_targets(vec![damage(1., Target::SelfUnit), hit]);
        close(state(&r, GUARD).hp, guard_hp);
        close(state(&r, ALLY).hp, ally_hp);
        close(state(&r, HERO).energy, shares);
        for id in [GUARD, ALLY] {
            close(state(&r, id).energy, 6.);
        }
    }
}

#[test]
fn invalid_dot_formulas_still_require_an_instant_dot_configuration() {
    for (crit, formula) in [
        (true, FinalFormulaType::Default),
        (false, FinalFormulaType::ByBaseDamage),
        (false, FinalFormulaType::ByPureDamage),
    ] {
        let mut dot = formula_hit(AttackType::Dot, Target::AllEnemies);
        if let Effect::FormulaDamage {
            can_crit,
            final_formula,
            ..
        } = &mut dot
        {
            *can_crit = crit;
            *final_formula = formula;
        }
        let s = scene(AttackShareRecipient::Alive, vec![dot]);
        let error = simulate(&s, 1).unwrap_err();
        assert!(
            error.contains("use instant_dot or a periodic modifier"),
            "{error}"
        );
    }
}

#[test]
fn instant_formula_dot_allows_completion_before_the_tail() {
    let target = Target::SelfUnit;
    for (tail, remaining) in [
        (formula_hit(AttackType::Dot, target), 5.),
        (formula_hit(AttackType::Direct, target), 10.),
        (active_dot(target), 10.),
    ] {
        let mut s = scene(
            AttackShareRecipient::Alive,
            vec![
                damage(1., target),
                Effect::AttackFinish,
                Effect::Energy {
                    target,
                    amount: -5.,
                },
                tail,
            ],
        );
        // 收尾先回 10 点时扣完剩 5 点。后续仍有命中时，先在零能量扣费，再回 10 点。
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            BattleEvent::AttackCompleted,
            vec![Effect::Energy {
                target,
                amount: 10.,
            }],
        ));
        let r = simulate(&s, 1).unwrap();
        close(state(&r, HERO).hp, 989.);
        close(state(&r, HERO).energy, remaining);
    }
}
