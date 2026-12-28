//! 组合引爆与移除，逐个核对伤害、保留状态、移除事件和新加实例。
use super::*;

fn remove() -> Effect {
    Effect::RemoveDots {
        target: Target::AllEnemies,
    }
}

#[test]
fn detonate_then_remove_consumes_all_sources_and_only_dots() {
    use battle_core::mechanics::attributes::Attribute;
    let mut s = scene();
    // 三人各出手一次，留出目标的自然回合来检查后续跳伤。
    for (a, speed) in s.allies.iter_mut().zip([150., 140., 130.]) {
        a.stats.speed = speed;
    }
    s.max_av = 120.;
    let slow = timed_status(
        &mut s,
        "slow",
        StatusKind::Debuff,
        3,
        &[Property::Bonus(Attribute::Speed)],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/slow")
        .unwrap()
        .properties[0]
        .value = Expression::Constant { value: -5. };
    s.mechanics.status_rules.insert(
        "bleed".into(),
        StatusRule {
            kind: StatusKind::Debuff,
            dispellable: false,
            chance: None,
        },
    );
    s.allies[2].actions[0].effects = vec![
        slow,
        detonate(1.25, None),
        remove(),
        remove(),
        detonate(1., None),
        Effect::Conditional {
            condition: Condition::Slowed {
                target: Target::AllEnemies,
            },
            then_effects: vec![Effect::Energy {
                amount: 10.,
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        },
    ];
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::ModifierRemoved,
        vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    ));
    let r = simulate(&s, 7).unwrap();
    let enemy = state(&r, UnitId(3));
    // 两个来源的触电、叠两层的风化、裂伤和灼烧。每个实例仅产生一次移除事件。
    close(enemy.hp, 1000. - 1.25 * (10. + 20. + 20. + 20. + 20.));
    assert_eq!(enemy.modifiers.len(), 1);
    assert_eq!(enemy.modifiers[0].id, "cw/status/slow");
    assert_eq!(enemy.modifiers[0].remaining_ticks, Some(2));
    close(state(&r, UnitId(2)).energy, 15.);
}

#[test]
fn removal_callbacks_observe_the_finished_batch_and_can_reapply() {
    let mut s = scene();
    s.allies[2].actions[0].effects = vec![remove()];
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::EventTargetHasDot { element: Fire },
                then_effects: vec![Effect::Energy {
                    amount: 10.,
                    target: Target::SelfUnit,
                }],
                else_effects: vec![apply("fire")],
            }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 0.);
    let active = &state(&r, UnitId(3)).modifiers;
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].id, "fire");
    assert_eq!(active[0].source, EventId::Unit(UnitId(0)));
}

#[test]
fn clearing_a_bound_target_leaves_the_other_holder_intact() {
    let mut s = scene();
    s.waves[0].push(unit(UnitId(4), 100.));
    let profile = s.mechanics.element_profiles[&UnitId(3)].clone();
    s.mechanics.element_profiles.insert(UnitId(4), profile);
    s.allies[2].actions[0].effects = vec![Effect::RemoveDots {
        target: Target::AbilityTarget,
    }];
    let r = simulate(&s, 1).unwrap();
    let mut counts = [3, 4].map(|i| state(&r, UnitId(i)).modifiers.len());
    counts.sort();
    assert_eq!(counts, [0, 5]);
}

#[test]
fn consumed_skill_and_break_burn_do_not_tick_again() {
    let mut s = break_scene(Fire);
    s.allies[0].actions[0].effects.push(remove());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 1000. - 200. - 2. * 110.);
    assert!(state(&r, UnitId(1)).modifiers.is_empty());
}

#[test]
fn clearing_dots_preserves_non_dot_break_states() {
    for (element, id) in [
        (Ice, "break/freeze"),
        (Quantum, "break/entanglement"),
        (Imaginary, "break/imprisonment"),
    ] {
        let mut s = break_scene(element);
        s.max_av = 75.;
        s.allies[0].actions[0].effects.push(remove());
        let r = simulate(&s, 1).unwrap();
        let active = &state(&r, UnitId(1)).modifiers;
        assert_eq!(active.len(), 1, "{element:?}");
        assert_eq!(active[0].id, id);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn removal_uses_the_public_effect_format() {
    let effect: Effect =
        serde_json::from_str(r#"{"type":"remove_dots","target":"ability_target"}"#).unwrap();
    assert!(matches!(
        effect,
        Effect::RemoveDots {
            target: Target::AbilityTarget
        }
    ));
}
