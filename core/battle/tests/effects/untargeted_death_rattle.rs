//! 不绑定击杀者的亡语可以连锁，队友承受攻击时触发个人受击响应。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::Expression::Constant,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

fn explosion() -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("strike", vec![damage(2., Target::EnemyLowestHp)])];
    let mut first = unit(UnitId(1), 1.);
    first.initial_hp = 1.;
    let mut second = unit(UnitId(2), 1.);
    second.initial_hp = 10.;
    let survivor = unit(UnitId(3), 1.);
    for fish in [&mut first, &mut second] {
        fish.actions.push(Action {
            kind: ActionKind::FollowUp,
            ..action("explode", vec![damage(20., Target::AllAllies)])
        });
    }
    let mut s = scenario(vec![hero], vec![vec![first, second, survivor]]);
    s.max_actions = 3;
    s.max_av = 150.; // 允许两次亡语，排除队员第二回合的伤害。
    for fish in [UnitId(1), UnitId(2)] {
        s.mechanics.register_trigger(Trigger::new(
            fish,
            BattleEvent::DeathRattle,
            vec![Effect::RequestUntargetedDeathRattle {
                action: "explode".into(),
            }],
        ));
    }
    s
}

#[test]
fn a_friendly_kill_queues_the_second_explosion() {
    let r = simulate(&explosion(), 1).unwrap();
    assert!(!state(&r, UnitId(1)).alive);
    assert!(!state(&r, UnitId(2)).alive);
    // 第一条龙鱼的爆炸击倒第二条。第二次爆炸继续伤害幸存者。
    assert_eq!(r.actions, 3);
    close(state(&r, UnitId(3)).hp, 960.);
}

#[test]
fn a_friendly_explosion_triggers_the_barrier() {
    let mut s = explosion();
    s.max_actions = 2;
    s.mechanics.modifier_definitions.insert(
        "barrier".into(),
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
    s.mechanics.register_trigger(Trigger::new(
        UnitId(3),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "barrier".into(),
            stacks: Constant { value: 1. },
            target: Target::SelfUnit,
        }],
    ));
    s.mechanics.modifier_triggers.insert(
        "barrier".into(),
        vec![ModifierTrigger {
            event: BattleEvent::AfterBeingAttacked,
            effects: vec![Effect::Conditional {
                condition: Condition::TriggeredBlockDamage,
                then_effects: vec![Effect::RemoveModifier {
                    id: "barrier".into(),
                    from_any_source: false,
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        }],
    );
    let r = simulate(&s, 1).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    let beetle = state(&r, UnitId(3));
    close(beetle.hp, 1000.);
    assert!(beetle.modifiers.is_empty());
}

#[test]
fn friendly_attacks_notify_the_recipient_without_an_enemy_team_signal() {
    let mut s = explosion();
    s.max_actions = 2;
    let id = UnitId(3);
    for (event, key) in [
        (BattleEvent::BeforeBeingAttacked, "before"),
        (BattleEvent::AfterBeingAttacked, "after"),
        (BattleEvent::UnitAttacked, "observer"),
        (BattleEvent::BeforeGroupHit, "hostile_group"),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(id.into()),
            ..Trigger::new(
                id,
                event,
                vec![Effect::SetDynamicValue {
                    key: key.into(),
                    target: Target::SelfUnit,
                    value: Constant { value: 1. },
                }],
            )
        });
    }
    let r = simulate(&s, 1).unwrap();
    let flags = &state(&r, id).dynamic_values;
    assert_eq!(flags[&"before".into()], 1.);
    assert_eq!(flags[&"after".into()], 1.);
    assert!(!flags.contains_key(&battle_core::variables::ValueKey::from("observer")));
    assert!(!flags.contains_key(&battle_core::variables::ValueKey::from("hostile_group")));
}
