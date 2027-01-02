//! 状态可以指定治疗者，保留默认施加者的语义。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::Expression::Constant,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
#[test]
fn modifier_healing_uses_the_selected_healer_for_bonuses_and_events() {
    for explicit in [false, true] {
        let holder = UnitId(0);
        let enemy = UnitId(1);
        let mut hero = unit(holder, 100.);
        hero.initial_hp = 500.;
        hero.actions = vec![action("strike", vec![damage(1., Target::AllEnemies)])];
        let mut s = scenario(vec![hero], vec![vec![unit(enemy, 10.)]]);
        s.max_actions = 1;
        let m = &mut s.mechanics;
        for (id, actor, target, properties) in [
            ("erosion", enemy, Target::AllEnemies, vec![]),
            (
                "outgoing",
                holder,
                Target::SelfUnit,
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::HealingBonus),
                    value: Constant { value: 0.5 },
                }],
            ),
        ] {
            m.modifier_definitions.insert(
                id.into(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceGlobal,
                    max_stacks: 1,
                    lifetime: None,
                    properties,
                },
            );
            m.register_trigger(Trigger::new(
                actor,
                BattleEvent::BattleStart,
                vec![Effect::AddModifier {
                    id: id.into(),
                    target,
                    stacks: Constant { value: 1. },
                }],
            ));
        }
        m.modifier_triggers.insert(
            "erosion".into(),
            vec![ModifierTrigger {
                event: BattleEvent::AfterAttack,
                effects: vec![if explicit {
                    Effect::HealBy {
                        healer: Target::EventSource,
                        amount: Constant { value: 100. },
                        target: Target::EventSource,
                    }
                } else {
                    Effect::DynamicHeal {
                        amount: Constant { value: 100. },
                        target: Target::EventSource,
                    }
                }],
            }],
        );
        for id in [holder, enemy] {
            m.register_trigger(Trigger {
                subject: Some(id.into()),
                ..Trigger::new(
                    id,
                    BattleEvent::Heal,
                    vec![Effect::Energy {
                        amount: 1.,
                        target: Target::SelfUnit,
                    }],
                )
            });
        }
        let r = simulate(&s, 1).unwrap();
        let (hp, at_holder, at_enemy) = if explicit {
            (650., 1., 0.)
        } else {
            (600., 0., 1.)
        };
        close(state(&r, holder).hp, hp);
        close(state(&r, holder).energy, at_holder);
        close(state(&r, enemy).energy, at_enemy);
    }
}
