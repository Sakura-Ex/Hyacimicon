//! 技能读取按目标的动作表或当前施放绑定，变量仍由原写入入口管理。
use crate::common::{action, scenario, state, unit};
use battle_core::{
    dynamic_scope::DynamicScope,
    engine::simulate,
    expression::{Expression, SkillProperty::*, SkillSelector::*},
    model::{Target::*, *},
    modifiers::{ModifierDefinition, StackMode},
    variables::{ValueKey, VariableId},
};

const CASTER: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);

fn scene() -> Scenario {
    let mut s = scenario(
        vec![unit(CASTER, 100.), unit(ALLY, 50.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.modifier_definitions.insert(
        "mark".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    s
}

fn mark(target: Target) -> Effect {
    Effect::AddModifier {
        target,
        id: "mark".into(),
        stacks: Expression::Constant { value: 1. },
    }
}

fn save(key: &str, target: Target, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target,
        value,
    }
}

#[test]
fn named_target_supplies_its_slot_and_live_cost_independently_of_the_writer() {
    let mut s = scene();
    s.allies[0].actions[0].id = "pulse".into();
    s.allies[1].actions.push(Action {
        kind: ActionKind::Skill,
        sp_cost: 2,
        ..action("pulse", vec![])
    });
    s.mechanics.free_skill_modifiers.insert(ALLY, "mark".into());
    s.mechanics.register_trigger(Trigger::new(
        ALLY,
        BattleEvent::BattleStart,
        vec![Effect::BindNamedTarget {
            key: "partner".into(),
            target: SelfUnit,
        }],
    ));
    let cost = Expression::TargetSkillProperty {
        target: ContextTarget,
        skill: Named("pulse".into()),
        property: SkillPointCost,
    };
    let slot = Expression::TargetSkillProperty {
        target: SelfUnit,
        skill: Named("pulse".into()),
        property: SlotIndex,
    };
    let scope = DynamicScope::Ability;
    let id = VariableId::new(0);
    s.allies[0].actions[0].effects = vec![Effect::WithNamedTarget {
        key: "partner".into(),
        effects: vec![Effect::WithDynamicScope {
            scope,
            effects: vec![
                Effect::SetScopedDynamicValue {
                    scope,
                    id,
                    value: cost.clone(),
                },
                mark(ContextTarget),
                save("waived", SelfUnit, cost),
                save("before", SelfUnit, Expression::ScopedVariable { scope, id }),
                save("slot", SelfUnit, slot.clone()),
                save("slot", ContextTarget, slot),
            ],
        }],
        empty_effects: vec![],
    }];
    let result = simulate(&s, 7).unwrap();
    let values = &state(&result, CASTER).dynamic_values;
    assert_eq!(values[&ValueKey::from("before")], 2.);
    assert_eq!(values[&ValueKey::from("waived")], 0.);
    assert_eq!(values[&ValueKey::from("slot")], 0.);
    assert_eq!(
        state(&result, ALLY).dynamic_values[&ValueKey::from("slot")],
        1.
    );
}

#[test]
fn listeners_read_the_cast_slot_and_energy_requirement_after_payment() {
    let mut s = scene();
    s.allies[0].initial_energy = 40.;
    s.allies[0].actions[0].energy_cost = 12.5;
    // 同名的追击占第一个槽。当前技能应沿用实际选中的第二个槽。
    s.allies[0].actions.insert(
        0,
        Action {
            kind: ActionKind::FollowUp,
            ..action("wait", vec![])
        },
    );
    let pending = ModifierVariable {
        source: SelfUnit,
        holder: SelfUnit,
        id: "mark".into(),
        key: "cost".into(),
    };
    s.mechanics.register_trigger(Trigger::new(
        ALLY,
        BattleEvent::BattleStart,
        vec![mark(SelfUnit)],
    ));
    let current = |target, property| Expression::TargetSkillProperty {
        target,
        skill: Current,
        property,
    };
    for (event, effects) in [
        (
            BattleEvent::EnergyChanged,
            vec![pending.set(current(EventTarget, EnergyCost))],
        ),
        (
            BattleEvent::BeforeSkillUse,
            vec![
                save("quoted", SelfUnit, pending.read()),
                save("slot", SelfUnit, current(ActionCaster, SlotIndex)),
            ],
        ),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(CASTER.into()),
            ..Trigger::new(ALLY, event, effects)
        });
    }
    let result = simulate(&s, 7).unwrap();
    assert_eq!(state(&result, CASTER).energy, 27.5);
    let values = &state(&result, ALLY).dynamic_values;
    assert_eq!(values[&ValueKey::from("quoted")], 12.5);
    assert_eq!(values[&ValueKey::from("slot")], 1.);
    assert!(!values.contains_key(&pending.key));
}

#[test]
fn rejects_missing_ambiguous_and_wrong_owner_reads() {
    for (skill, expected) in [
        (Named(" ".into()), "skill name must not be blank"),
        (Named("absent".into()), "missing skill \"absent\""),
        (Named("wait".into()), "ambiguous skill \"wait\""),
        (Current, "no current skill"),
    ] {
        let mut s = scene();
        s.allies[1].actions.push(action("wait", vec![]));
        s.mechanics.register_trigger(Trigger {
            subject: Some(CASTER.into()),
            ..Trigger::new(
                ALLY,
                BattleEvent::BeforeSkillUse,
                vec![save(
                    "cost",
                    SelfUnit,
                    Expression::TargetSkillProperty {
                        target: SelfUnit,
                        skill,
                        property: EnergyCost,
                    },
                )],
            )
        });
        let error = simulate(&s, 7).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}
