//! 状态回调按当次实例与场景监听共同排序。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

const ACTOR: UnitId = UnitId(0);
const TARGET: UnitId = UnitId(1);

fn encounter() -> Scenario {
    let mut actor = unit(ACTOR, 100.);
    actor.actions = vec![action("strike", vec![damage(1., Target::AllEnemies)])];
    let mut s = scenario(vec![actor], vec![vec![unit(TARGET, 1.)]]);
    s.max_actions = 1;
    s.mechanics
        .dynamic_values
        .insert(ACTOR, [("order".into(), 0.)].into());
    let mark = war_buff(&mut s, "mark", &[]);
    s.mechanics.register_trigger(Trigger::new(
        ACTOR,
        BattleEvent::BattleStart,
        vec![mark, add_to_target()],
    ));
    s
}

fn add_to_target() -> Effect {
    Effect::AddModifier {
        id: "mark".into(),
        target: Target::AllEnemies,
        stacks: Expression::Constant { value: 1. },
    }
}

fn record(digit: f64) -> Effect {
    use Expression::*;
    Effect::SetDynamicValue {
        key: "order".into(),
        target: Target::SelfUnit,
        value: Add {
            left: Multiply {
                left: Variable {
                    key: "order".into(),
                }
                .into(),
                right: Constant { value: 10. }.into(),
            }
            .into(),
            right: Constant { value: digit }.into(),
        },
    }
}

fn hit(digit: f64) -> ModifierTrigger {
    ModifierTrigger {
        event: BattleEvent::Hit,
        effects: vec![record(digit)],
    }
}

#[test]
fn subject_target_and_scene_callbacks_share_order_and_finish_nested_events() {
    let mut s = encounter();
    let m = &mut s.mechanics;
    m.priority_modifier_triggers
        .insert("mark".into(), vec![(8, hit(9.)), (-8, hit(2.))]);
    m.priority_modifier_target_triggers
        .insert("mark".into(), vec![(4, hit(7.)), (-9, hit(1.))]);
    m.modifier_triggers
        .insert("mark".into(), vec![hit(4.), hit(5.)]);
    m.register_trigger_at(4, Trigger::new(ACTOR, BattleEvent::Hit, vec![record(8.)]));
    m.register_trigger(Trigger::new(ACTOR, BattleEvent::Hit, vec![record(6.)]));
    m.register_trigger_at(
        -8,
        Trigger::new(
            ACTOR,
            BattleEvent::Hit,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 1.,
            }],
        ),
    );
    m.register_trigger_at(
        70,
        Trigger::new(ACTOR, BattleEvent::EnergyGained, vec![record(3.)]),
    );
    #[cfg(feature = "diagnostics")]
    let s = battle_core::diagnostics::ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap())
        .unwrap()
        .battle;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, ACTOR).dynamic_values[&"order".into()], 123456789.);
}

#[test]
fn mark_applied_by_the_subject_responds_to_the_same_hit_on_the_target() {
    let mut s = encounter();
    war_buff(&mut s, "reply", &[]);
    s.mechanics.modifier_triggers.insert(
        "mark".into(),
        vec![ModifierTrigger {
            event: BattleEvent::Hit,
            effects: vec![Effect::AddModifier {
                id: "reply".into(),
                target: Target::EventTarget,
                stacks: Expression::Constant { value: 1. },
            }],
        }],
    );
    s.mechanics.modifier_target_triggers.insert(
        "reply".into(),
        vec![ModifierTrigger {
            event: BattleEvent::Hit,
            effects: vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 7.,
            }],
        }],
    );
    let r = simulate(&s, 1).unwrap();
    assert!(state(&r, TARGET).modifiers.iter().any(|m| m.id == "reply"));
    close(state(&r, ACTOR).energy, 7.);
}

#[test]
fn an_earlier_scene_replacement_cannot_inherit_a_deferred_target_response() {
    let mut s = encounter();
    let m = &mut s.mechanics;
    m.modifier_definitions.get_mut("mark").unwrap().stack_mode =
        battle_core::modifiers::StackMode::ReplaceGlobal;
    m.modifier_triggers.insert("mark".into(), vec![hit(1.)]);
    m.modifier_target_triggers
        .insert("mark".into(), vec![hit(2.)]);
    m.register_trigger_at(
        -1,
        Trigger::new(ACTOR, BattleEvent::Hit, vec![add_to_target()]),
    );
    let r = simulate(&s, 1).unwrap();
    close(state(&r, ACTOR).dynamic_values[&"order".into()], 1.);
}

#[test]
fn removing_and_reapplying_a_mark_skips_the_old_response() {
    let mut s = encounter();
    s.mechanics
        .priority_modifier_target_triggers
        .insert("mark".into(), vec![(-2, hit(1.)), (1, hit(3.))]);
    s.mechanics.register_trigger(Trigger::new(
        ACTOR,
        BattleEvent::Hit,
        vec![
            record(2.),
            Effect::RemoveModifier {
                id: "mark".into(),
                target: Target::EventTarget,
                from_any_source: false,
            },
            add_to_target(),
        ],
    ));
    let r = simulate(&s, 2).unwrap();
    close(state(&r, ACTOR).dynamic_values[&"order".into()], 12.);
    assert_eq!(state(&r, TARGET).modifiers.len(), 1);
}

#[test]
fn the_first_successful_rescue_stops_lower_priority_responses() {
    for priority in [-1, 1] {
        let mut s = encounter();
        s.allies[0].actions[0].effects = vec![damage(1200., Target::AllEnemies)];
        let event = BattleEvent::BeforeIncapacitation;
        s.mechanics.priority_modifier_triggers.insert(
            "mark".into(),
            vec![(
                priority,
                ModifierTrigger {
                    event,
                    effects: vec![Effect::PreventDeathHeal { fraction: 0.2 }],
                },
            )],
        );
        s.mechanics.register_trigger(Trigger::new(
            TARGET,
            event,
            vec![Effect::PreventDeathHeal { fraction: 0.4 }],
        ));
        let r = simulate(&s, 3).unwrap();
        close(state(&r, TARGET).hp, if priority < 0 { 200. } else { 400. });
    }
}

#[test]
fn prioritized_modifiers_require_a_known_mark_and_a_unit_event() {
    for (key, event, reason) in [
        (
            "missing",
            BattleEvent::Hit,
            "unknown trigger modifier missing",
        ),
        (
            "mark",
            BattleEvent::BattleStart,
            "modifier mark requires a unit event",
        ),
    ] {
        let mut s = encounter();
        s.mechanics
            .priority_modifier_triggers
            .insert(key.into(), vec![(1, ModifierTrigger { event, ..hit(1.) })]);
        assert_eq!(simulate(&s, 4).unwrap_err(), reason);
    }
}
