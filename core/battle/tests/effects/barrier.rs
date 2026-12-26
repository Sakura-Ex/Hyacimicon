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
