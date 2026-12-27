//! 以实际攻击实例区分段数、命中目标数与攻击次数。
use super::common::*;
use battle_core::light_cones::{bind_effects, cone_effects, ConeTask};
use battle_core::{engine::simulate, expression::Expression, model::*, modifiers::*};

fn scene(id: u32, n: u8, effects: Vec<Effect>) -> Scenario {
    ranked_scene(id, 1, n, effects)
}
fn ranked_scene(id: u32, rank: u8, n: u8, effects: Vec<Effect>) -> Scenario {
    let owner = UnitId(0);
    let mut s = scenario(
        vec![unit(owner, 100.)],
        vec![(1..=n).map(|i| unit(UnitId(i.into()), 1.)).collect()],
    );
    use battle_core::elements::{Element, ElementProfile};
    for i in 0..=n {
        s.mechanics.element_profiles.insert(
            UnitId(i.into()),
            ElementProfile {
                damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                resistance: Element::ALL.map(|e| (e, 0.)).into(),
            },
        );
    }
    s.max_actions = 1;
    s.allies[0].actions = vec![action("hit", effects)];
    s.mechanics.base_attack.insert(owner, 10.);
    s.mechanics.base_speed.insert(owner, 100.);
    let listeners = bind_effects(
        cone_effects(id, rank).unwrap(),
        owner,
        |name, definition| {
            assert!(s
                .mechanics
                .modifier_definitions
                .insert(name.into(), definition)
                .is_none());
            Ok(name.into())
        },
    )
    .unwrap();
    for (priority, trigger) in listeners {
        s.mechanics.register_trigger_at(priority, trigger);
    }
    s
}
fn attack() -> Effect {
    Effect::AttackInstance {
        effects: vec![damage(10., Target::AllEnemies); 2],
    }
}
fn energy(s: &Scenario) -> f64 {
    state(&simulate(s, 42).unwrap(), UnitId(0)).energy
}

#[test]
fn attack_energy_distinguishes_targets_hits_and_charges() {
    for (id, n, attacks, expected) in [
        (20012, 2, 3, 4.),
        (21004, 2, 3, 4.),
        (21048, 2, 3, 6.),
        (23008, 1, 2, 6.),
        (23008, 4, 1, 9.),
        (22000, 1, 1, 0.),
        (20013, 1, 1, 0.),
    ] {
        close(energy(&scene(id, n, vec![attack(); attacks])), expected);
    }
    let mut s = scene(21048, 1, vec![attack()]);
    s.waves[0][0].stats.toughness_broken = false;
    close(energy(&s), 0.);
    let mut s = scene(20013, 1, vec![attack(); 2]);
    s.allies[0].actions[0].kind = ActionKind::Skill;
    close(energy(&s), 8.);
}

#[test]
fn next_attack_consumes_one_shared_buff_after_its_last_hit() {
    let cost = Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 0.1 },
        minimum_hp: 1.,
        target: Target::SelfUnit,
    };
    let s = scene(23009, 1, vec![cost.clone(), cost, attack(), attack()]);
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(1)).hp, 1000. - 20. * 1.24 - 20.);
    assert!(state(&result, UnitId(0)).modifiers.is_empty());
}

#[test]
fn layers_use_application_cap_and_refresh() {
    for (id, kind, limit) in [
        (23015, ActionKind::Basic, 2),
        (22005, ActionKind::Skill, 3),
        (21005, ActionKind::Basic, 1),
    ] {
        let mut s = scene(id, 1, vec![attack()]);
        s.allies[0].actions[0].kind = kind;
        s.max_actions = 5;
        let r = simulate(&s, 42).unwrap();
        let mods = &state(&r, UnitId(0)).modifiers;
        assert_eq!(mods.len(), 1, "{id}");
        assert_eq!(mods[0].stacks, limit, "{id}");
    }
}

#[test]
fn target_count_replaces_the_previous_attack() {
    let mut s = scene(24004, 3, vec![attack()]);
    let r = simulate(&s, 42).unwrap();
    let mods = &state(&r, UnitId(0)).modifiers;
    assert!(mods.iter().any(|m| m.stacks == 3));
    assert_eq!(mods.len(), 2);
    s.allies[0].actions[0].effects.push(Effect::AttackInstance {
        effects: vec![damage(1., Target::EnemyLowestHp)],
    });
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, UnitId(0)).modifiers.iter().all(|m| m.stacks == 1));
}

#[test]
fn layer_values_bind_one_stack_at_all_ranks() {
    for (id, index, cap, first, step) in [
        (21027, 0, 3, 0.04, 0.01),
        (21037, 0, 4, 0.08, 0.01),
        (21065, 0, 2, 0.12, 0.02),
        (22005, 0, 3, 0.08, 0.02),
        (22008, 0, 10, 0.03, 0.005),
        (23015, 0, 2, 0.18, 0.03),
        (23030, 1, 2, 0.36, 0.06),
    ] {
        for rank in 1..=5 {
            let rules = cone_effects(id, rank).unwrap();
            let ConeTask::Status { definition, .. } = &rules[index].task else {
                panic!()
            };
            assert_eq!(definition.stack_mode, StackMode::AddBySource);
            assert_eq!(definition.max_stacks, cap);
            let Expression::Constant { value } = definition.properties[0].value else {
                panic!()
            };
            assert!(
                (value - first - step * f64::from(rank - 1)).abs() < 1e-7,
                "{id} {rank}"
            );
        }
    }
    for id in [
        20012, 20013, 21004, 21005, 21027, 21037, 21048, 21065, 22000, 22005, 22008, 23008, 23009,
        23015, 23030, 24004,
    ] {
        assert!(cone_effects(id, 0).is_none() && cone_effects(id, 6).is_none());
    }
}

#[test]
fn critical_hits_stack_only_until_owner_turn_end() {
    let mut hit = damage(1., Target::AllEnemies);
    if let Effect::Damage { can_crit, .. } = &mut hit {
        *can_crit = true
    }
    let mut s = scene(
        21037,
        1,
        vec![Effect::AttackInstance {
            effects: vec![hit; 5],
        }],
    );
    assert!(state(&simulate(&s, 42).unwrap(), UnitId(0))
        .modifiers
        .is_empty());
    s.allies[0].stats.crit_rate = 1.;
    let r = simulate(&s, 42).unwrap();
    let m = &state(&r, UnitId(0)).modifiers[0];
    assert_eq!((m.stacks, m.remaining_ticks), (4, Some(1)));
    s.max_av = 101.;
    s.max_actions = 10;
    assert!(state(&simulate(&s, 42).unwrap(), UnitId(0))
        .modifiers
        .is_empty());
}

#[test]
fn distinct_targets_are_not_truncated_at_five() {
    let s = scene(24004, 6, vec![attack()]);
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, UnitId(0)).modifiers.iter().any(|m| m.stacks == 6));
}

#[test]
fn single_listener_query_and_shared_definition_conflicts() {
    for id in [
        20012, 20013, 21004, 21005, 21027, 21037, 21048, 21065, 22000, 22005, 22008, 23008, 23009,
        23015, 23030, 24004,
    ] {
        for rank in 1..=5 {
            let effects = cone_effects(id, rank).unwrap();
            assert_eq!(
                battle_core::light_cones::cone_effect(id, rank).is_some(),
                effects.len() == 1
            );
        }
    }
    let mut rules = cone_effects(23009, 1).unwrap();
    let ConeTask::Status { definition, .. } = &mut rules[1].task else {
        panic!()
    };
    definition.max_stacks = 2;
    assert!(bind_effects(rules, UnitId(0), |key, _| Ok(key.into())).is_err());
}

#[test]
fn follow_up_counts_once_for_all_hits() {
    use battle_core::elements::{DamageElement, Element};
    let basic = scene(22008, 1, vec![attack()]);
    assert!(state(&simulate(&basic, 42).unwrap(), UnitId(0))
        .modifiers
        .is_empty());
    let hit = Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 1. },
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type: AttackType::Insert,
        can_crit: false,
        target: Target::AllEnemies,
    };
    let s = scene(
        22008,
        2,
        vec![Effect::AttackInstance {
            effects: vec![hit; 3],
        }],
    );
    let r = simulate(&s, 42).unwrap();
    let m = &state(&r, UnitId(0)).modifiers[0];
    assert_eq!((m.stacks, m.remaining_ticks), (1, Some(2)));
}

#[test]
fn energy_and_damage_scaling_across_ranks() {
    for rank in 1..=5 {
        let offset = f64::from(rank - 1);
        for (id, first, step) in [
            (20012, 4., 1.),
            (20013, 8., 1.),
            (21004, 4., 1.),
            (21048, 3., 0.5),
            (22000, 4., 1.),
        ] {
            let rules = cone_effects(id, rank).unwrap();
            for rule in rules {
                let ConeTask::Immediate(task) = rule.task else {
                    panic!()
                };
                let task = match &task {
                    Effect::Limited { effects, .. } => &effects[0],
                    other => other,
                };
                let Effect::RegenerateEnergy {
                    amount: Expression::Constant { value: amount },
                    ..
                } = task
                else {
                    panic!()
                };
                close(*amount, first + step * offset);
            }
        }
        for (id, index, property, first, step) in [
            (21005, 0, 0, 0.12, 0.03),
            (23008, 1, 0, 12., 2.),
            (23009, 0, 0, 0.24, 0.04),
            (23015, 0, 1, 0.06, 0.01),
            (24004, 0, 0, 0.04, 0.01),
            (24004, 1, 0, 0.08, 0.02),
        ] {
            let rules = cone_effects(id, rank).unwrap();
            let ConeTask::Status { definition, .. } = &rules[index].task else {
                panic!()
            };
            let Expression::Constant { value } = definition.properties[property].value else {
                panic!()
            };
            assert!((value - first - step * offset).abs() < 1e-7);
        }
    }
}

#[test]
fn capped_energy_uses_wearer_maximum_at_all_ranks() {
    for rank in 1..=5 {
        for max in [0_f64, 100., 160., 300.] {
            let mut s = ranked_scene(21034, rank, 1, vec![attack()]);
            s.allies[0].max_energy = max;
            let r = simulate(&s, 42).unwrap();
            let amount = 1000. - state(&r, UnitId(1)).hp;
            let expected = 20. * (1. + max.min(160.) * (0.002 + 0.0005 * f64::from(rank - 1)));
            assert!((amount - expected).abs() < 1e-5, "{rank} {max}: {amount}");
        }
    }
}

#[test]
fn ultimate_refunds_after_payment_and_applies_two_distinct_bonuses() {
    for rank in 1..=5 {
        for max in [299., 300., 360.] {
            let mut s = ranked_scene(23045, rank, 1, vec![attack()]);
            let owner = UnitId(0);
            let hero = &mut s.allies[0];
            hero.max_energy = max;
            hero.initial_energy = max;
            hero.actions.push(Action {
                kind: ActionKind::Ultimate,
                energy_cost: max,
                ..action(
                    "ult",
                    vec![Effect::Damage {
                        scale: Scale::Attack,
                        ratio: 1.,
                        flat: 0.,
                        hits: 1,
                        can_crit: false,
                        target: Target::AllEnemies,
                    }],
                )
            });
            s.mechanics.triggers.push(Trigger::new(
                owner,
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::Ultimate,
                    action: Some("ult".into()),
                    target: Target::SelfUnit,
                }],
            ));
            let r = simulate(&s, 42).unwrap();
            let hero = state(&r, owner);
            let count = if max >= 300. { 2 } else { 1 };
            close(hero.energy, if count == 2 { max * 0.1 } else { 0. });
            assert_eq!(hero.modifiers.len(), count);
            assert!(hero.modifiers.iter().all(|m| m.remaining_ticks == Some(2)));
            close(
                1000. - state(&r, UnitId(1)).hp,
                10. * (1. + count as f64 * (0.4 + 0.1 * f64::from(rank - 1))),
            );
        }
    }
}
