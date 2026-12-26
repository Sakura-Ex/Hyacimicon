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
