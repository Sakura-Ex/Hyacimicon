//! 非致死限制只作用于本次命中扣盾后的生命损失。
use crate::common::{action, close, scenario, state, unit};
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    engine::simulate,
    expression::Expression,
    model::*,
};

const SOURCE: UnitId = UnitId(0);
const TARGET: UnitId = UnitId(1);
const ELEMENT: DamageElement = DamageElement::Fixed {
    element: Element::Wind,
};

fn hit(amount: f64, nonlethal: bool) -> Effect {
    Effect::FormulaDamage {
        nonlethal,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: amount },
        element: ELEMENT,
        attack_type: AttackType::Direct,
        final_formula: FinalFormulaType::ByBaseDamage,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

fn record(key: &str, field: EventValue) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Event { field },
        target: Target::SelfUnit,
    }
}

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut source = unit(SOURCE, 100.);
    source.actions = vec![action("strike", effects)];
    let mut target = unit(TARGET, 1.);
    target.initial_hp = 100.;
    let mut s = scenario(vec![source], vec![vec![target]]);
    s.max_actions = 1;
    for id in [SOURCE, TARGET] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.)].into(),
                resistance: [(Element::Wind, 0.)].into(),
            },
        );
    }
    s
}

#[cfg(feature = "diagnostics")]
#[test]
fn formula_damage_without_a_nonlethal_flag_can_kill() {
    let capped = serde_json::to_value(hit(200., true)).unwrap();
    let mut ordinary = capped.clone();
    ordinary.as_object_mut().unwrap().remove("nonlethal");
    for (encoded, survives) in [(ordinary, false), (capped, true)] {
        let effect = serde_json::from_value(encoded).unwrap();
        let result = simulate(&scene(vec![effect]), 42).unwrap();
        assert_eq!(state(&result, TARGET).alive, survives);
    }
}

#[test]
fn nonlethal_hit_absorbs_shield_before_capping_hp_loss_and_keeps_full_damage() {
    for (amount, loss) in [(120., 80.), (200., 99.)] {
        let mut s = scene(vec![hit(amount, true)]);
        s.mechanics.register_trigger(Trigger::new(
            TARGET,
            BattleEvent::BattleStart,
            vec![Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 40.,
                max_total: 40.,
                duration_turns: 1,
                target: Target::SelfUnit,
            }],
        ));
        s.mechanics.register_trigger(Trigger::new(
            SOURCE,
            BattleEvent::Hit,
            vec![
                record("damage", EventValue::Damage),
                record("absorbed", EventValue::ShieldAbsorbed),
                record("loss", EventValue::HpLoss),
                record("effective", EventValue::EffectiveDamage),
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        let values = &state(&r, SOURCE).dynamic_values;
        close(values[&"damage".into()], amount);
        close(values[&"absorbed".into()], 40.);
        close(values[&"loss".into()], loss);
        close(values[&"effective".into()], 40. + loss);
        let target = state(&r, TARGET);
        assert!(target.alive);
        close(target.shield, 0.);
        close(target.hp, 100. - loss);
    }
}

#[test]
fn only_a_lethal_hit_spends_the_guard_when_one_hp_is_below_the_rounding_step() {
    let hp = 2.0_f64.powi(54);
    for (nonlethal, balance, used) in [(true, 10., 0.), (false, 6., 1.)] {
        let mut s = scene(vec![hit(1., false)]);
        s.allies[0].initial_hp = hp;
        s.allies[0].stats.max_hp = hp;
        s.mechanics.ally_positions = vec![BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        }];
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("hit", vec![hit(hp, nonlethal)])];
        s.mechanics
            .dynamic_values
            .insert(SOURCE, [("meter".into(), 10.), ("used".into(), 0.)].into());
        s.mechanics.front_lethal_guards.insert(
            SOURCE,
            FrontLethalGuard {
                resource: "meter".into(),
                used: "used".into(),
                cost: 4.,
                after_payment: vec![],
            },
        );
        let r = simulate(&s, 42).unwrap();
        let owner = state(&r, SOURCE);
        assert_eq!(owner.hp, 1.);
        assert_eq!(owner.dynamic_values[&"meter".into()], balance);
        assert_eq!(owner.dynamic_values[&"used".into()], used);
    }
}

fn record_lethal_hit() -> Effect {
    Effect::Conditional {
        condition: Condition::EventFlag {
            flag: EventFlag::Lethal,
        },
        then_effects: vec![
            record("lethal_damage", EventValue::Damage),
            record("lethal_loss", EventValue::HpLoss),
        ],
        else_effects: vec![],
    }
}

#[test]
fn next_formula_hit_in_the_same_action_can_kill() {
    let mut s = scene(vec![hit(200., true), hit(10., false)]);
    s.mechanics.register_trigger(Trigger::new(
        SOURCE,
        BattleEvent::Hit,
        vec![record_lethal_hit()],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.outcome, Outcome::Victory);
    let values = &state(&r, SOURCE).dynamic_values;
    close(values[&"lethal_damage".into()], 10.);
    close(values[&"lethal_loss".into()], 1.);
}

#[test]
fn additional_damage_triggered_by_a_nonlethal_hit_can_kill() {
    let mut s = scene(vec![hit(200., true)]);
    s.mechanics.register_trigger(Trigger::new(
        SOURCE,
        BattleEvent::DamageResolved,
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::AdditionalDamage,
            },
            then_effects: vec![record_lethal_hit()],
            else_effects: vec![
                record("direct_loss", EventValue::HpLoss),
                Effect::AdditionalDamage {
                    from_context: false,
                    scale: Scale::Attack,
                    ratio: Expression::Constant { value: 0. },
                    flat: Expression::Constant { value: 10. },
                    element: ELEMENT,
                    attack_type: AttackType::Pursued,
                    can_crit: false,
                    target: Target::EventTarget,
                    counts_as_hit: false,
                },
            ],
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.outcome, Outcome::Victory);
    let values = &state(&r, SOURCE).dynamic_values;
    close(values[&"direct_loss".into()], 99.);
    close(values[&"lethal_damage".into()], 10.);
    close(values[&"lethal_loss".into()], 1.);
}
