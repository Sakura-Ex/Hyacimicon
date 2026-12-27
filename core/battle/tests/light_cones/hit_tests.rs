//! 独立期望值与合成战斗。所有属性均以入场面板为起点。
use super::common::*;
use battle_core::light_cones::{cone_effects, ConeTask};
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    engine::simulate,
    expression::Expression,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::*,
};

fn scene(id: u32) -> Scenario {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.allies[0].initial_hp = 500.;
    s.allies[0].actions = vec![action("test", vec![damage(100., Target::AllEnemies)])];
    s.mechanics.base_attack.insert(UnitId(0), 10.);
    for target in [UnitId(0), UnitId(1)] {
        s.mechanics.element_profiles.insert(
            target,
            ElementProfile {
                damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                resistance: Element::ALL.map(|e| (e, 0.)).into(),
            },
        );
    }
    for effect in cone_effects(id, 1).unwrap() {
        let priority = effect.priority;
        let trigger = effect
            .into_trigger(UnitId(0), |name, definition| {
                assert!(s
                    .mechanics
                    .modifier_definitions
                    .insert(name.into(), definition)
                    .is_none());
                Ok(name.into())
            })
            .unwrap();
        s.mechanics.register_trigger_at(priority, trigger);
    }
    s
}

fn dealt(s: Scenario) -> f64 {
    let result = simulate(&s, 42).unwrap();
    s.waves[0][0].initial_hp - state(&result, UnitId(1)).hp
}

fn add(s: &mut Scenario, id: &str, property: Property, value: f64) {
    let dot = matches!(property, Property::Dot(_));
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: dot.then_some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property,
                value: Expression::Constant { value },
            }],
        },
    );
    s.allies[0].actions[0].effects.insert(
        0,
        Effect::AddModifier {
            id: id.into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllEnemies,
        },
    );
}

#[test]
fn health_comparisons_and_insert_fallback() {
    for (hp, above, relative, insert) in [
        (499., 100., 100., 148.),
        (500., 100., 120., 148.),
        (501., 120., 120., 124.),
    ] {
        for (id, expected) in [(20009, above), (21012, relative), (21006, insert)] {
            let mut s = scene(id);
            s.waves[0][0].initial_hp = hp;
            if id == 21006 {
                s.allies[0].actions[0].effects = vec![Effect::ElementalDamage {
                    scale: Scale::Attack,
                    ratio: Expression::Constant { value: 0. },
                    flat: Expression::Constant { value: 100. },
                    element: DamageElement::Fixed {
                        element: Element::Physical,
                    },
                    attack_type: AttackType::Insert,
                    can_crit: false,
                    target: Target::AllEnemies,
                }];
            }
            close(dealt(s), expected);
        }
    }
    close(dealt(scene(21006)), 100.);
}

#[test]
fn full_energy_and_speed_steps_are_read_before_damage() {
    for (energy, expected) in [(0., 124.), (99.99, 124.), (100., 148.)] {
        let mut s = scene(21017);
        s.allies[0].initial_energy = energy;
        close(dealt(s), expected);
    }
    for (speed, expected) in [
        (109.9, 100.),
        (110., 106.),
        (135., 118.),
        (160., 136.),
        (250., 136.),
    ] {
        let mut s = scene(23001);
        s.allies[0].stats.speed = speed;
        close(dealt(s), expected);
    }
}

#[test]
fn flags_and_counts_are_per_target() {
    use Element::*;
    for (id, a, b, other) in [(21022, Wind, Thunder, Fire), (21026, Fire, Physical, Wind)] {
        for (tags, expected) in [
            (vec![other], 100.),
            (vec![a], 116.),
            (vec![b], 116.),
            (vec![a, b], 116.),
        ] {
            let mut s = scene(id);
            for (index, element) in tags.into_iter().enumerate() {
                add(&mut s, &format!("dot{index}"), Property::Dot(element), 1.)
            }
            close(dealt(s), expected);
        }
    }
    for n in 0..=4 {
        let mut s = scene(21001);
        for i in 0..n {
            add(&mut s, &format!("dot{i}"), Property::Dot(Fire), 1.)
        }
        close(dealt(s), 100. + 12. * f64::from(n.min(3)));
    }
    let mut s = scene(22004);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![Fire, Ice, Wind]);
    close(dealt(s), 112.);
    let mut s = scene(20011);
    add(&mut s, "slow", Property::Bonus(Attribute::Speed), -0.1);
    close(dealt(s), 124.);
    close(dealt(scene(20011)), 100.);
}

#[test]
fn defense_and_slow_share_one_critical_damage_bonus() {
    for (slow, defense) in [(true, false), (false, true), (true, true), (false, false)] {
        let mut s = scene(21044);
        s.allies[0].stats.crit_rate = 1.;
        if let Effect::Damage { can_crit, .. } = &mut s.allies[0].actions[0].effects[0] {
            *can_crit = true;
        }
        if slow {
            add(&mut s, "slow", Property::Bonus(Attribute::Speed), -0.1)
        }
        if defense {
            add(&mut s, "def", Property::DefenseReductionTaken, 0.1)
        }
        close(dealt(s), if slow || defense { 224. } else { 200. });
    }
}

#[test]
fn secondary_callbacks_are_installed_with_hit_rules() {
    let result = simulate(&scene(21013), 42).unwrap();
    close(state(&result, UnitId(0)).energy, 20.);
    let mut s = scene(24001);
    s.waves[0][0].initial_hp = 50.;
    let result = simulate(&s, 42).unwrap();
    assert!(state(&result, UnitId(0))
        .modifiers
        .iter()
        .any(|m| m.id == "timed_bonus"));
    let mut s = scene(23004);
    s.allies[0].actions[0].kind = ActionKind::Skill;
    s.allies[0].actions[0].effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 1.,
        flat: 0.,
        hits: 1,
        can_crit: false,
        target: Target::AllEnemies,
    }];
    add(&mut s, "dot", Property::Dot(Element::Wind), 1.);
    let result = simulate(&s, 42).unwrap();
    close(1000. - state(&result, UnitId(1)).hp, 12.4 * 1.24);
    assert!(!state(&result, UnitId(0))
        .modifiers
        .iter()
        .any(|m| m.id == "skill_bonus"));
}

#[test]
fn all_hit_ranks_have_independent_expected_values() {
    for (id, first, step) in [
        (20009, 0.20, 0.05),
        (20011, 0.24, 0.06),
        (21001, 0.12, 0.03),
        (21006, 0.24, 0.06),
        (21012, 0.20, 0.05),
        (21013, 0.32, 0.08),
        (21017, 0.24, 0.06),
        (21022, 0.16, 0.04),
        (21026, 0.16, 0.04),
        (21044, 0.24, 0.06),
        (22004, 0.04, 0.01),
        (23001, 0.06, 0.01),
        (23004, 0.24, 0.04),
        (24001, 0.08, 0.02),
    ] {
        for rank in 1..=5 {
            let rules = cone_effects(id, rank).unwrap();
            assert_eq!(
                rules.len(),
                if matches!(id, 21013 | 23004 | 24001) {
                    2
                } else {
                    1
                }
            );
            let ConeTask::Status { definition, .. } = &rules[0].task else {
                panic!("缺少属性")
            };
            let expected = first + step * f64::from(rank - 1);
            for (index, change) in definition.properties.iter().enumerate() {
                let Expression::Constant { value } = change.value else {
                    panic!("未绑定叠影")
                };
                close(
                    value,
                    if id == 23001 && index == 1 {
                        expected * 2.
                    } else {
                        expected
                    },
                );
            }
        }
        for rank in [0, 6] {
            assert!(cone_effects(id, rank).is_none())
        }
    }
}

#[test]
fn ultimate_alias_uses_speed_critical_damage_but_not_basic_bonus() {
    for (id, expected) in [(23001, 236.), (21013, 264.), (21006, 248.)] {
        let mut s = scene(id);
        s.allies[0].stats.speed = 130.;
        s.allies[0].stats.crit_rate = 1.;
        s.allies[0].actions[0].effects = vec![Effect::WithAttackTypeAlias {
            original: AttackType::Insert,
            regarded_as: AttackType::Ultimate,
            effects: vec![Effect::ElementalDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 100. },
                element: DamageElement::Fixed {
                    element: Element::Physical,
                },
                attack_type: AttackType::Insert,
                can_crit: true,
                target: Target::AllEnemies,
            }],
        }];
        close(dealt(s), expected);
    }
}

#[test]
fn conditional_critical_rate_switches_at_half_hp() {
    let mut s = scene(24001);
    s.allies[0].stats.crit_rate = 0.92;
    if let Effect::Damage { can_crit, .. } = &mut s.allies[0].actions[0].effects[0] {
        *can_crit = true
    }
    let mut found_noncrit = false;
    for seed in 0..100 {
        s.waves[0][0].initial_hp = 501.;
        let above = simulate(&s, seed).unwrap();
        if state(&above, UnitId(1)).hp > 400. {
            s.waves[0][0].initial_hp = 500.;
            let boundary = simulate(&s, seed).unwrap();
            close(state(&boundary, UnitId(1)).hp, 300.);
            found_noncrit = true;
            break;
        }
    }
    assert!(found_noncrit);
}
