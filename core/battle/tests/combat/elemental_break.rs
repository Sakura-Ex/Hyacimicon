use crate::common::*;
use battle_core::{
    elements::Element::{self, *},
    engine::simulate,
    expression::Expression,
    model::*,
    modifiers::{Property, PropertyChange},
};

fn hit(element: Element, ignore_weakness: f64, efficiency: f64) -> Effect {
    Effect::ElementalToughness {
        amount: 10.,
        element,
        ignore_weakness,
        efficiency,
        super_break: None,
        break_damage: BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target: Target::AllEnemies,
    }
}

// 50 AV 时出手一次，未延后的敌人在 100 AV 行动。最大韧性 20 对应倍率 1。
fn scene(element: Element) -> Scenario {
    let mut hero = unit(UnitId(0), 200.);
    let mut skill = action("break", vec![hit(element, 0., 0.)]);
    skill.sp_cost = 1;
    skill.kind = ActionKind::Skill;
    hero.actions = vec![skill, idle()];
    let mut enemy = unit(UnitId(1), 100.);
    enemy.stats.toughness_broken = false;
    enemy.actions = vec![action("reply", vec![damage(10., Target::AllEnemies)])];
    let mut s = scenario(vec![hero], vec![vec![enemy]]);
    s.ally_skill_points.initial = 1;
    s.max_av = 60.;
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![element]);
    s.mechanics.toughness.insert(UnitId(1), 10.);
    s.mechanics.max_toughness.insert(UnitId(1), 20.);
    s
}
#[test]
fn replacing_global_break_burn_reports_the_first_attacker_after_the_second_break() {
    let (first, second, enemy) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(first, 200.), unit(second, 180.)],
        vec![vec![unit(enemy, 10.)]],
    );
    s.max_actions = 2;
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(enemy, 10.);
    s.mechanics.max_toughness.insert(enemy, 10.);
    s.mechanics.natural_weaknesses.insert(enemy, vec![Fire]);
    s.allies[0].actions = vec![action("first", vec![hit(Fire, 0., 0.)])];
    s.allies[1].actions = vec![action(
        "again",
        vec![
            Effect::ExitBreakState {
                target: Target::AllEnemies,
            },
            Effect::ResetToughness {
                target: Target::AllEnemies,
                value: ToughnessReset::Full,
                forbid_when_empty: false,
                skip_team_lock: false,
            },
            hit(Fire, 0., 0.),
        ],
    )];
    s.mechanics.register_trigger(Trigger {
        subject: Some(enemy.into()),
        ..Trigger::new(
            first,
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::RemovedModifier {
                    id: "break/burn".into(),
                },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::EventSource,
                }],
                else_effects: vec![],
            }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    let statuses = &state(&r, enemy).modifiers;
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].source, second.into());
    close(state(&r, first).energy, 1.);
    close(state(&r, second).energy, 0.);
}

#[test]
fn before_damage_can_finish_or_prevent_the_pending_break() {
    let enemy = UnitId(1);
    for (effect, broken, gauge, breaks) in [
        (
            Effect::TriggerBreak {
                target: Target::EventTarget,
                ignore_lock: false,
            },
            true,
            0.,
            1.,
        ),
        (
            Effect::ResetToughness {
                target: Target::EventTarget,
                value: ToughnessReset::Full,
                forbid_when_empty: false,
                skip_team_lock: false,
            },
            false,
            20.,
            0.,
        ),
    ] {
        let mut s = scene(Fire);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BeforeDamage,
            vec![effect],
        ));
        s.mechanics.register_trigger(Trigger::new(
            enemy,
            BattleEvent::Break,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 1.,
            }],
        ));
        let result = simulate(&s, 1).unwrap();
        let target = state(&result, enemy);
        close(target.energy, breaks);
        assert_eq!(target.toughness_broken, broken);
        close(target.toughness, gauge);
        close(target.hp, 1000.);
        assert!(target.modifiers.is_empty());
    }
}

#[test]
fn recovery_notifies_once_after_freeze_and_before_the_enemy_acts() {
    let mut s = scene(Ice);
    let id = UnitId(1);
    s.mechanics.toughness_recovery.insert(id);
    s.mechanics.register_trigger(Trigger {
        subject: Some(id.into()),
        ..Trigger::new(
            id,
            BattleEvent::ToughnessRecovered,
            vec![Effect::Conditional {
                condition: Condition::ToughnessBroken {
                    target: Target::EventTarget,
                },
                then_effects: vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 50.,
                }],
                else_effects: vec![Effect::Energy {
                    target: Target::EventTarget,
                    amount: 1.,
                }],
            }],
        )
    });
    for (av, energy) in [(126., 0.), (176., 1.), (276., 1.)] {
        s.max_av = av;
        close(state(&simulate(&s, 1).unwrap(), id).energy, energy);
    }
}

#[test]
fn reserved_break_ids_cannot_replace_builtin_statuses() {
    for id in [
        "break/freeze",
        "break/entanglement",
        "break/imprisonment",
        "break/shock",
        "break/burn",
        "break/bleed",
        "break/wind_shear",
    ] {
        let mut s = scene(Ice);
        let _ = war_buff(&mut s, id, &[]);
        assert!(simulate(&s, 1).unwrap_err().contains(id));
    }
}
#[test]
fn invalid_raw_toughness_is_rejected() {
    for amount in [-30., f64::NAN, f64::INFINITY] {
        let mut s = scene(Fire);
        s.allies[0].actions[0].effects = vec![Effect::Toughness {
            amount,
            target: Target::AllEnemies,
        }];
        assert!(simulate(&s, 1).is_err());
    }
}

#[test]
fn freeze_blocks_followups_requested_before_and_after_break() {
    for element in [Ice, Fire] {
        let mut s = scene(element);
        let mut counter = action("counter", vec![damage(100., Target::AllEnemies)]);
        counter.kind = ActionKind::FollowUp;
        s.waves[0][0].actions.push(counter);
        let request = Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some("counter".into()),
            target: Target::AllEnemies,
        };
        let effects = &mut s.allies[0].actions[0].effects;
        effects.insert(0, request.clone());
        effects.push(request);
        let r = simulate(&s, 5).unwrap();
        close(
            state(&r, UnitId(0)).hp,
            if element == Ice { 1000. } else { 800. },
        );
    }
}

#[test]
fn detonation_selects_four_break_dots_and_leaves_control_alone() {
    for (element, initial, tick) in [
        (Physical, 200., 160.),
        (Thunder, 100., 200.),
        (Fire, 200., 100.),
        (Wind, 150., 100.),
        (Quantum, 50., 0.),
        (Ice, 100., 0.),
        (Imaginary, 50., 0.),
    ] {
        let mut s = scene(element);
        s.allies[0].actions[0].effects.push(Effect::Detonate {
            element: None,
            ratio: 1.5,
            target: Target::AllEnemies,
        });
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(1)).hp, 1000. - initial - 1.5 * tick);
        assert_eq!(state(&r, UnitId(1)).modifiers.len(), 1);
    }
}

#[test]
fn seven_elements_use_distinct_coefficients_and_delay_once() {
    for (e, initial, distance, speed) in [
        (Physical, 200., 7500., 100.),
        (Fire, 200., 7500., 100.),
        (Ice, 100., 7500., 100.),
        (Thunder, 100., 7500., 100.),
        (Wind, 150., 7500., 100.),
        (Quantum, 50., 9500., 100.),
        (Imaginary, 50., 10500., 90.),
    ] {
        let mut s = scene(e);
        s.max_actions = 1;
        s.allies[0].actions[0].effects.push(hit(e, 0., 0.));
        let r = simulate(&s, 5).unwrap();
        let u = state(&r, UnitId(1));
        close(u.hp, 1000. - initial);
        close(u.toughness, 0.);
        close(u.speed, speed);
        close(u.remaining_distance, distance);
        assert_eq!(u.modifiers.len(), 1);
    }
}

#[test]
fn periodic_damage_uses_rank_and_expires_after_two_openings() {
    for (e, elite, hp) in [
        (Physical, false, 480.),
        (Physical, true, 660.),
        (Fire, false, 600.),
        (Thunder, false, 500.),
        (Wind, false, 650.),
        (Wind, true, 250.),
    ] {
        let mut s = scene(e);
        if elite {
            s.mechanics.elite_enemies.insert(UnitId(1));
        }
        s.max_av = 330.;
        let r = simulate(&s, 2).unwrap();
        let u = state(&r, UnitId(1));
        close(u.hp, hp);
        assert!(u.modifiers.is_empty());
    }
}
#[test]
fn control_expires_at_opening_and_freeze_skips_then_advances() {
    for (e, av, hp, attacked) in [
        (Ice, 174., 800., false),
        (Ice, 176., 800., true),
        (Quantum, 146., 890., true),
        (Imaginary, 168., 950., true),
    ] {
        let mut s = scene(e);
        s.max_av = av;
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, UnitId(1));
        close(u.hp, hp);
        close(u.speed, 100.);
        assert!(u.modifiers.is_empty());
        close(state(&r, UnitId(0)).hp, if attacked { 990. } else { 1000. });
    }
}

#[test]
fn quantum_counts_attacks_not_hits_and_caps_at_five() {
    for (speed, expected) in [(200., 830.), (500., 650.)] {
        let mut s = scene(Quantum);
        s.allies[0].stats.speed = speed;
        s.allies[0].actions[1] = action("multi", vec![damage(0., Target::AllEnemies); 3]);
        s.max_av = 146.;
        close(state(&simulate(&s, 0).unwrap(), UnitId(1)).hp, expected);
    }
}
#[test]
fn efficiency_stacks_and_bypass_only_affects_unmatched_targets() {
    let mut s = scene(Fire);
    let mut other = unit(UnitId(2), 100.);
    other.stats.toughness_broken = false;
    s.waves[0].push(other);
    s.mechanics.natural_weaknesses.insert(UnitId(2), vec![Ice]);
    for id in [UnitId(1), UnitId(2)] {
        s.mechanics.toughness.insert(id, 40.);
        s.mechanics.max_toughness.insert(id, 40.);
    }
    let buff = war_buff(&mut s, "eff", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("eff")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::BreakEfficiency,
            value: Expression::Constant { value: 0.5 },
        });
    for (ratio, remaining) in [(0., 40.), (0.5, 30.), (1., 20.)] {
        s.allies[0].actions[0].effects = vec![buff.clone(), hit(Fire, ratio, 0.5)];
        let r = simulate(&s, 3).unwrap();
        close(state(&r, UnitId(1)).toughness, 20.);
        close(state(&r, UnitId(2)).toughness, remaining);
    }
}
#[test]
fn bypass_break_preserves_element_and_control_immunity_leaves_standard_delay() {
    let mut s = scene(Imaginary);
    s.mechanics.natural_weaknesses.clear();
    let guard = crate::common::timed_status(
        &mut s,
        "guard",
        StatusKind::Buff,
        2,
        &[battle_core::modifiers::Property::Immunity(
            StatusKind::Control,
        )],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.allies[0].actions[0].effects = vec![guard, hit(Imaginary, 1., 0.)];
    s.max_actions = 1;
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(1));
    close(u.hp, 950.);
    close(u.speed, 100.);
    close(u.remaining_distance, 7500.);
}
#[test]
fn implanted_weakness_is_active_immediately_and_removed_before_next_reduction() {
    let mut s = scene(Ice);
    s.mechanics.toughness.insert(UnitId(1), 20.);
    s.mechanics.natural_weaknesses.insert(UnitId(0), vec![]);
    s.mechanics
        .modifier_weaknesses
        .insert("implant".into(), vec![Fire]);
    let mut implant = war_buff(&mut s, "implant", &[]);
    if let Effect::AddModifier { target, .. } = &mut implant {
        *target = Target::AbilityTarget;
    }
    s.allies[0].actions[0].effects = vec![
        implant,
        hit(Fire, 0., 0.),
        Effect::RemoveModifier {
            id: "implant".into(),
            target: Target::AbilityTarget,
            from_any_source: true,
        },
        hit(Fire, 0., 0.),
    ];
    close(state(&simulate(&s, 0).unwrap(), UnitId(1)).toughness, 10.);
}

#[test]
fn overlapping_implants_keep_remaining_and_natural_weaknesses() {
    let mut s = scene(Ice);
    s.mechanics.toughness.insert(UnitId(1), 40.);
    s.mechanics.max_toughness.insert(UnitId(1), 40.);
    s.mechanics.natural_weaknesses.insert(UnitId(0), vec![]);
    let mut effects = vec![];
    for id in ["first", "second"] {
        s.mechanics
            .modifier_weaknesses
            .insert(id.into(), vec![Ice, Fire]);
        let mut implant = war_buff(&mut s, id, &[]);
        if let Effect::AddModifier { target, .. } = &mut implant {
            *target = Target::AbilityTarget;
        }
        effects.push(implant);
    }
    for id in ["first", "second"] {
        effects.push(Effect::RemoveModifier {
            id: id.into(),
            target: Target::AbilityTarget,
            from_any_source: true,
        });
        effects.push(hit(Fire, 0., 0.));
    }
    effects.push(hit(Ice, 0., 0.));
    s.allies[0].actions[0].effects = effects;
    close(state(&simulate(&s, 0).unwrap(), UnitId(1)).toughness, 20.);
}

#[test]
fn same_attack_cannot_stack_its_own_entanglement() {
    let mut s = scene(Quantum);
    s.allies[0].actions[0]
        .effects
        .push(damage(0., Target::AllEnemies));
    s.max_av = 146.;
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, 890.);
}

#[test]
fn break_effect_scales_extra_delay_and_damage_but_not_speed_or_standard_delay() {
    let mut s = scene(Imaginary);
    s.max_actions = 1;
    if let Effect::ElementalToughness { break_damage, .. } = &mut s.allies[0].actions[0].effects[0]
    {
        break_damage.break_effect = 1.;
    }
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(1));
    close(u.hp, 900.);
    close(u.speed, 90.);
    close(u.remaining_distance, 13500.);
}

#[test]
fn dispel_removes_slow_without_reversing_delay() {
    let mut s = scene(Imaginary);
    s.max_actions = 1;
    s.allies[0].actions[0].effects.push(Effect::Dispel {
        kind: StatusKind::Control,
        count: None,
        target: Target::AllEnemies,
    });
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(1));
    close(u.speed, 100.);
    close(u.remaining_distance, 10500.);
    assert!(u.modifiers.is_empty());
}

#[test]
fn partial_bypass_breaks_with_the_attack_element_and_keeps_resistance() {
    let mut s = scene(Ice);
    s.waves[0][0].stats.resistance = 0.2;
    s.allies[0].actions[0].effects = vec![hit(Fire, 0.5, 0.); 2];
    let r = simulate(&s, 2).unwrap();
    let u = state(&r, UnitId(1));
    close(u.toughness, 0.);
    close(u.hp, 840.);
    assert_eq!(u.modifiers[0].id, "break/burn");
}

#[test]
fn second_tick_reads_recovered_gauge() {
    let mut s = scene(Fire);
    s.mechanics.toughness_recovery.insert(UnitId(1));
    s.max_av = 226.;
    let r = simulate(&s, 2).unwrap();
    let u = state(&r, UnitId(1));
    close(u.hp, 610.);
    close(u.toughness, 20.);
}

#[test]
fn invalid_ratios_and_missing_weaknesses_fail_explicitly() {
    let mut s = scene(Fire);
    for ratio in [-0.1, 1.01, f64::NAN] {
        s.allies[0].actions[0].effects = vec![hit(Fire, ratio, 0.)];
        assert!(simulate(&s, 1)
            .unwrap_err()
            .contains("invalid elemental toughness"));
    }
    s.mechanics.natural_weaknesses.clear();
    s.allies[0].actions[0].effects = vec![hit(Fire, 0.5, 0.)];
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("missing natural weaknesses"));
}

fn extra_gauge(properties: &[(Property, f64)], hits: usize) -> Scenario {
    let mut s = scene(Fire);
    let effect = timed_status(
        &mut s,
        "second_gauge",
        StatusKind::Debuff,
        9,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/second_gauge")
        .unwrap()
        .properties = properties
        .iter()
        .map(|&(property, value)| PropertyChange {
            property,
            value: Expression::Constant { value },
        })
        .collect();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![effect],
    ));
    s.allies[0].actions[0].effects = vec![hit(Fire, 0., 0.); hits];
    s.max_actions = 1;
    s
}
#[test]
fn extra_gauge_breaks_once_and_the_original_gauge_stays_empty() {
    for (hits, hp) in [(1, 800.), (2, 600.), (3, 600.)] {
        let s = extra_gauge(&[(Property::ExoToughnessRatio, 0.4)], hits);
        let r = simulate(&s, 54).unwrap();
        let enemy = state(&r, UnitId(1));
        close(enemy.hp, hp);
        close(enemy.exo_toughness, if hits == 1 { 8. } else { 0. });
        close(enemy.toughness, 0.);
    }
}
#[test]
fn weakness_recovery_discards_unspent_extra_toughness() {
    let mut s = extra_gauge(&[(Property::ExoToughnessRatio, 0.4)], 1);
    s.mechanics.toughness_recovery.insert(UnitId(1));
    s.max_av = 130.;
    s.max_actions = 3;
    let r = simulate(&s, 54).unwrap();
    close(state(&r, UnitId(1)).toughness, 20.);
    close(state(&r, UnitId(1)).exo_toughness, 0.);
    close(state(&r, UnitId(0)).hp, 990.);
}
#[test]
fn multi_gauges_consume_a_single_reduction_and_stop_at_the_configured_count() {
    // 主条 10，额外三条为 5、10、10。第四次命中后无条可扣。
    for (hits, hp) in [(1, 800.), (2, 600.), (3, 400.), (4, 200.), (5, 200.)] {
        let s = extra_gauge(
            &[
                (Property::MultiToughnessRatio, 0.25),
                (Property::MultiToughnessCount, 3.),
                (Property::MultiToughnessIncrement, 2.),
                (Property::MultiToughnessMaxRatio, 0.5),
            ],
            hits,
        );
        let r = simulate(&s, 54).unwrap();
        close(state(&r, UnitId(1)).hp, hp);
    }
}
#[test]
fn a_locked_enemy_never_spends_its_extra_gauge() {
    let s = extra_gauge(
        &[
            (Property::ExoToughnessRatio, 0.4),
            (Property::ToughnessLock, 1.),
        ],
        3,
    );
    let r = simulate(&s, 54).unwrap();
    let enemy = state(&r, UnitId(1));
    close(enemy.hp, 1000.);
    close(enemy.toughness, 10.);
}

#[test]
fn one_hit_can_cross_the_original_and_two_extra_gauges() {
    let mut s = extra_gauge(
        &[
            (Property::MultiToughnessRatio, 0.25),
            (Property::MultiToughnessCount, 3.),
            (Property::MultiToughnessIncrement, 2.),
            (Property::MultiToughnessMaxRatio, 0.5),
        ],
        1,
    );
    s.allies[0].actions[0].effects = vec![hit(Fire, 0., 2.)];
    let r = simulate(&s, 54).unwrap();
    let enemy = state(&r, UnitId(1));
    close(enemy.hp, 400.);
    close(enemy.exo_toughness, 5.);
}

#[test]
fn explicit_stacks_keep_entanglement_damage_and_cap() {
    for (amount, hp) in [(1, 830.), (u32::MAX, 650.)] {
        let mut s = scene(Quantum);
        let extra = Effect::AddModifierStacks {
            id: "break/entanglement".into(),
            amount,
            target: Target::AllEnemies,
            from_any_source: true,
        };
        let effects = &mut s.allies[0].actions[0].effects;
        effects.insert(0, extra.clone());
        effects.push(extra);
        s.max_av = 146.;
        close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, hp);
    }
}

#[test]
fn cancelled_break_does_not_contribute_to_attack_toughness_loss() {
    for reset in [false, true] {
        let mut s = scene(Fire);
        s.allies[0].actions[0].effects = vec![Effect::AttackInstance {
            effects: vec![hit(Fire, 0., 0.), damage(1., Target::AllEnemies)],
        }];
        if reset {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(0),
                BattleEvent::BeforeDamage,
                vec![Effect::ResetToughness {
                    target: Target::EventTarget,
                    value: ToughnessReset::Full,
                    forbid_when_empty: false,
                    skip_team_lock: false,
                }],
            ));
        }
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::AttackCompleted,
            vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: Expression::Event {
                    field: EventValue::ToughnessLoss,
                },
            }],
        ));
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(0)).energy, if reset { 0. } else { 10. });
    }
}

fn enemy_property(s: &mut Scenario, property: Property, value: f64) -> Effect {
    let _ = war_buff(s, "change", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("change")
        .unwrap()
        .properties
        .push(PropertyChange {
            property,
            value: Expression::Constant { value },
        });
    Effect::AddModifier {
        id: "change".into(),
        target: Target::AllEnemies,
        stacks: Expression::Constant { value: 1. },
    }
}

#[test]
fn temporary_maximum_changes_reset_and_clamps_on_removal() {
    for (remove, expected) in [(false, 50.), (true, 20.)] {
        let mut s = scene(Fire);
        let mut effects = vec![
            enemy_property(&mut s, Property::MaxToughnessFlat, 30.),
            Effect::ResetToughness {
                target: Target::AllEnemies,
                value: ToughnessReset::Full,
                forbid_when_empty: false,
                skip_team_lock: false,
            },
        ];
        if remove {
            effects.push(Effect::RemoveModifier {
                id: "change".into(),
                target: Target::AllEnemies,
                from_any_source: false,
            });
        }
        s.allies[0].actions[0].effects = effects;
        close(
            state(&simulate(&s, 7).unwrap(), UnitId(1)).toughness,
            expected,
        );
    }
}
#[test]
fn hidden_weakness_is_revealed_only_by_matching_hit() {
    for (element, visible) in [(Wind, false), (Ice, true)] {
        let mut s = scene(Fire);
        s.mechanics.toughness.insert(UnitId(1), 20.);
        s.allies[0].actions[0].effects = vec![
            Effect::SetHiddenWeakness {
                target: Target::AllEnemies,
                element: Some(Ice),
            },
            hit(element, 0., 0.),
        ];
        let r = simulate(&s, 7).unwrap();
        let enemy = state(&r, UnitId(1));
        close(enemy.toughness, if visible { 10. } else { 20. });
        let weaknesses = enemy.weaknesses.as_ref().unwrap();
        assert_eq!(weaknesses.all.contains(&Ice), visible);
        assert!(weaknesses.natural.contains(&Fire));
    }
}
#[test]
fn ice_resistance_changes_only_ice_damage_even_without_dot() {
    let loss = |element, delta| {
        let mut s = scene(Fire);
        for id in [UnitId(0), UnitId(1)] {
            s.mechanics.element_profiles.insert(
                id,
                battle_core::elements::ElementProfile {
                    damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                    resistance: Element::ALL.map(|e| (e, 0.)).into(),
                },
            );
        }
        s.allies[0].actions[0].effects = vec![
            enemy_property(&mut s, Property::ElementResistanceDelta(Ice), delta),
            Effect::ElementalDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 100. },
                element: battle_core::elements::DamageElement::Fixed { element },
                attack_type: AttackType::Direct,
                can_crit: false,
                target: Target::AllEnemies,
            },
        ];
        1000. - state(&simulate(&s, 7).unwrap(), UnitId(1)).hp
    };
    close(loss(Wind, -0.2), loss(Wind, 0.));
    assert!(loss(Ice, -0.2) > loss(Ice, 0.));
}

#[test]
fn hit_reads_distinguish_break_dots_from_imprisonment_and_entanglement() {
    use battle_core::{
        expression::HitValue,
        modifiers::{HitFilter, HitStat, ModifierDefinition, StackMode},
    };
    for (element, field, initial, next) in [
        (Imaginary, HitValue::Imprisoned, 50., 20.),
        (Quantum, HitValue::Imprisoned, 50., 10.),
        (Imaginary, HitValue::DotCount, 50., 10.),
        (Fire, HitValue::DotCount, 200., 20.),
    ] {
        let mut s = scene(element);
        s.mechanics.modifier_definitions.insert(
            "probe".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                lifetime: None,
                max_stacks: 1,
                properties: vec![PropertyChange {
                    property: Property::HitBonus {
                        filter: HitFilter::Any,
                        stat: HitStat::Damage,
                    },
                    value: Expression::Hit { field },
                }],
            },
        );
        s.allies[0].actions[0].effects.extend([
            Effect::AddModifier {
                id: "probe".into(),
                target: Target::SelfUnit,
                stacks: Expression::Constant { value: 1. },
            },
            damage(10., Target::AllEnemies),
        ]);
        let result = simulate(&s, 5).unwrap();
        close(state(&result, UnitId(1)).hp, 1000. - initial - next);
    }
}

#[test]
fn weakness_source_reads_hidden_element_only_after_effective_reduction() {
    use battle_core::weakness::{WeaknessElement, WeaknessSource};

    let target = Target::AbilityTarget;
    let check = |element, source, amount| Effect::Conditional {
        condition: Condition::HasWeakness {
            target,
            element: WeaknessElement::Fixed(element),
            source,
        },
        then_effects: vec![Effect::Energy { amount, target }],
        else_effects: vec![],
    };
    for (lock, value, revealed) in [
        (Property::ToughnessLock, 0., true),
        (Property::ToughnessLock, 1., false),
        (Property::TeamToughnessLock, 1., false),
    ] {
        let mut s = scene(Fire);
        s.mechanics.toughness.insert(UnitId(1), 20.);
        s.allies[0].actions[0].effects = vec![
            enemy_property(&mut s, lock, value),
            Effect::SetHiddenWeakness {
                target,
                element: Some(Ice),
            },
            check(Fire, WeaknessSource::Effective, 1.),
            check(Ice, WeaknessSource::Effective, 2.),
            hit(Ice, 0., 0.),
            check(Ice, WeaknessSource::Effective, 4.),
            check(Ice, WeaknessSource::Natural, 8.),
        ];
        let result = simulate(&s, 7).unwrap();
        let enemy = state(&result, UnitId(1));
        close(enemy.energy, if revealed { 5. } else { 1. });
        close(enemy.toughness, if revealed { 10. } else { 20. });
        assert_eq!(
            enemy.weaknesses.as_ref().unwrap().all.contains(&Ice),
            revealed
        );
    }
}
