use crate::common::*;
use battle_core::{
    elements::{
        Element::{self, *},
        ElementProfile,
    },
    engine::simulate,
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

fn apply(id: &str) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: Expression::Constant { value: 1. },
        target: Target::AllEnemies,
    }
}
fn detonate(ratio: f64, element: Option<Element>) -> Effect {
    Effect::Detonate {
        ratio,
        element,
        target: Target::AllEnemies,
    }
}
fn scene() -> Scenario {
    let mut s = scenario(
        vec![
            unit(UnitId(0), 200.),
            unit(UnitId(1), 180.),
            unit(UnitId(2), 150.),
        ],
        vec![vec![unit(UnitId(3), 100.)]],
    );
    s.max_av = 75.;
    s.allies[1].stats.attack = 20.;
    s.allies[2].stats.attack = 99.;
    for id in [UnitId(0), UnitId(1), UnitId(2), UnitId(3)] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                resistance: Element::ALL.map(|e| (e, 0.)).into(),
            },
        );
    }
    for (id, element) in [
        ("shock", Thunder),
        ("bleed", Physical),
        ("wind", Wind),
        ("fire", Fire),
    ] {
        s.mechanics.modifier_definitions.insert(
            id.to_owned(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 3,
                lifetime: Some(Lifetime {
                    event: BattleEvent::NormalTurnStartEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
                properties: vec![PropertyChange {
                    property: Property::Dot(element),
                    value: Expression::Constant { value: 1. },
                }],
            },
        );
    }
    s.allies[0].actions = vec![action(
        "first",
        vec![apply("shock"), apply("wind"), apply("wind")],
    )];
    s.allies[1].actions = vec![action(
        "second",
        vec![apply("shock"), apply("bleed"), apply("fire")],
    )];
    s.allies[2].actions = vec![action(
        "detonate",
        vec![detonate(0.5, Some(Thunder)), detonate(2., None)],
    )];
    s
}
#[test]
fn global_dot_uses_last_source_even_when_already_capped() {
    let mut s = scene();
    s.mechanics
        .modifier_definitions
        .get_mut("wind")
        .unwrap()
        .stack_mode = StackMode::AddGlobal;
    s.allies[0].actions = vec![action("first", vec![apply("wind"); 3])];
    s.allies[1].actions = vec![action("second", vec![apply("wind")])];
    s.allies[2].actions = vec![action("detonate", vec![detonate(1., Some(Wind))])];
    let r = simulate(&s, 3).unwrap();
    let u = state(&r, UnitId(3));
    close(u.hp, 1000. - 3. * 20.);
    let [mark] = u.modifiers.as_slice() else {
        panic!("expected one global DOT")
    };
    assert_eq!(mark.stacks, 3);
    assert_eq!(mark.source, UnitId(1).into());
}

fn pursuit_bonus_scene() -> (Scenario, Effect) {
    use battle_core::modifiers::{HitFilter, HitStat};

    let mut base = scene();
    let bonus = war_buff(&mut base, "pursuit", &[]);
    base.mechanics
        .modifier_definitions
        .get_mut("pursuit")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::HitBonus {
                filter: HitFilter::Attacks {
                    basic: false,
                    skill: false,
                    ultimate: false,
                    insert: true,
                },
                stat: HitStat::Damage,
            },
            value: Expression::Constant { value: 0.5 },
        });

    (base, bonus)
}

fn as_pursuit(hit: Effect) -> Effect {
    Effect::WithAttackTypeAlias {
        original: AttackType::Dot,
        regarded_as: AttackType::Insert,
        effects: vec![hit],
    }
}

#[test]
fn dot_hit_bonus_uses_the_alias_of_the_current_source_and_hit() {
    let (mut base, bonus) = pursuit_bonus_scene();
    for hit in [
        Effect::DotAttack {
            element: Fire,
            ratio: 1.,
            target: Target::AbilityTarget,
        },
        Effect::InstantDot {
            element: Fire,
            ratio: 1.,
            target: Target::AllEnemies,
        },
        Effect::DynamicInstantDot {
            element: Fire,
            ratio: Expression::Constant { value: 1. },
            target: Target::AllEnemies,
        },
        detonate(1., Some(Fire)),
    ] {
        let mut s = base.clone();
        s.max_actions = 1;
        // 显式别名只覆盖第一击。紧接的同类伤害按原类别计算。
        s.allies[0].actions[0].effects =
            vec![bonus.clone(), apply("fire"), as_pursuit(hit.clone()), hit];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(3)).hp, 1000. - 15. - 10.);
    }

    // 同时引爆两名来源的燃烧。两人都带增伤，仅第二位施加者声明了别名。
    base.max_actions = 2;
    base.allies[0].actions[0].effects = vec![bonus.clone(), apply("fire")];
    base.allies[1].actions[0].effects =
        vec![bonus, apply("fire"), as_pursuit(detonate(1., Some(Fire)))];
    let r = simulate(&base, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 1000. - 10. - 30.);
}

#[test]
fn active_dot_preserves_its_attack_type_through_all_hit_callbacks() {
    for (original, expected) in [(AttackType::Dot, 63.), (AttackType::Direct, 0.)] {
        let mut s = scene();
        s.max_actions = 1;
        s.allies[0].actions[0].effects = vec![Effect::WithAttackTypeAlias {
            original,
            regarded_as: AttackType::Insert,
            effects: vec![Effect::DotAttack {
                element: Fire,
                ratio: 1.,
                target: Target::AllEnemies,
            }],
        }];
        for (event, amount) in [
            (BattleEvent::BeforeGroupHit, 1.),
            (BattleEvent::BeforeFirstHit, 2.),
            (BattleEvent::BeforeBeingAttacked, 4.),
            (BattleEvent::BeforeDamage, 8.),
            (BattleEvent::BeforeDotHit, 16.),
            (BattleEvent::DamageResolved, 32.),
        ] {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(3),
                event,
                vec![Effect::Conditional {
                    condition: Condition::IncomingFollowUp,
                    then_effects: vec![Effect::Energy {
                        amount,
                        target: Target::SelfUnit,
                    }],
                    else_effects: vec![],
                }],
            ));
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(3)).energy, expected);
    }
}

#[test]
fn dot_listeners_apply_only_their_own_aliases() {
    for child in [
        Effect::InstantDot {
            element: Fire,
            ratio: 1.,
            target: Target::AllEnemies,
        },
        detonate(1., Some(Fire)),
    ] {
        for explicit in [false, true] {
            let (mut s, bonus) = pursuit_bonus_scene();
            s.max_actions = 1;
            s.allies[0].actions[0].effects = vec![
                bonus,
                apply("fire"),
                as_pursuit(Effect::DotAttack {
                    element: Fire,
                    ratio: 1.,
                    target: Target::AbilityTarget,
                }),
            ];
            let response = if explicit {
                as_pursuit(child.clone())
            } else {
                child.clone()
            };
            s.mechanics.register_trigger(Trigger {
                uses: 1,
                ..Trigger::new(UnitId(0), BattleEvent::BeforeDamage, vec![response])
            });
            let r = simulate(&s, 1).unwrap();
            close(state(&r, UnitId(3)).hp, if explicit { 970. } else { 975. });
        }
    }
}

#[test]
fn dynamic_instant_dot_uses_live_ratio_and_allied_bonus_only() {
    for (owner, expected) in [(UnitId(1), 23.2), (UnitId(3), 20.)] {
        let mut s = scene();
        s.max_actions = 1;
        s.mechanics.modifier_definitions.insert(
            "aura".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::IndependentDotBonus,
                    value: Expression::Constant { value: 0.16 },
                }],
            },
        );
        s.mechanics.triggers.push(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: "aura".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::SelfUnit,
            }],
        ));
        s.mechanics
            .dynamic_values
            .entry(UnitId(0))
            .or_default()
            .insert("ratio".into(), 2.);
        s.allies[0].actions = vec![action(
            "hit",
            vec![
                damage(10., Target::AllEnemies),
                Effect::DynamicInstantDot {
                    element: Physical,
                    ratio: Expression::Variable {
                        key: "ratio".into(),
                    },
                    target: Target::AllEnemies,
                },
            ],
        )];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(3)).hp, 1000. - 10. - expected);
    }
}
#[test]
fn task_formula_dot_refresh_uses_the_new_base_once_per_stack() {
    use battle_core::{dynamic_scope::DynamicScope, variables::VariableId};

    let mut s = scene();
    s.max_actions = 1;
    let scope = DynamicScope::TaskTemplate;
    let id = VariableId::new(0);
    let shock = s.mechanics.modifier_definitions.get_mut("shock").unwrap();
    shock.properties = vec![PropertyChange {
        property: Property::FormulaDot(Thunder),
        value: Expression::ScopedVariable { scope, id },
    }];
    let cast = |value| Effect::WithDynamicScope {
        scope,
        effects: vec![
            Effect::SetScopedDynamicValue {
                scope,
                id,
                value: Expression::Constant { value },
            },
            apply("shock"),
            detonate(1., Some(Thunder)),
        ],
    };
    s.allies[0].stats.attack = 10.;
    s.allies[0].actions = vec![action("shock_twice", vec![cast(7.), cast(13.)])];
    let result = simulate(&s, 1).unwrap();
    close(state(&result, UnitId(3)).hp, 1000. - 7. - 2. * 13.);
}

#[test]
fn stacked_and_independent_dots_use_original_sources_and_live_resistance() {
    let mut s = scene();
    s.mechanics
        .element_profiles
        .get_mut(&UnitId(3))
        .unwrap()
        .resistance
        .insert(Thunder, 0.2);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 1000. - 30. * 0.8 * 2.5 - 60. * 2.);
    assert_eq!(state(&r, UnitId(3)).modifiers.len(), 5);
}
#[cfg(feature = "diagnostics")]
#[test]
fn detonation_keeps_actor_and_does_not_roll_crit() {
    let mut s = scene();
    s.allies[0].stats.crit_rate = 1.;
    let r = battle_core::diagnostics::simulate(&s, 1, true).unwrap();
    let hits: Vec<_> = r.events.iter().filter(|e| e.kind == "damage").collect();
    assert_eq!(hits.len(), 7);
    for (hit, owner) in hits.iter().zip([
        EventId::Unit(UnitId(0)),
        EventId::Unit(UnitId(1)),
        EventId::Unit(UnitId(0)),
        EventId::Unit(UnitId(0)),
        EventId::Unit(UnitId(1)),
        EventId::Unit(UnitId(1)),
        EventId::Unit(UnitId(1)),
    ]) {
        assert_eq!(hit.actor, owner);
        assert_eq!(hit.critical, Some(false));
        assert_eq!(hit.attack_type, Some(AttackType::Dot));
    }
}
#[test]
fn instant_dot_has_no_timer_and_detonations_preserve_both_ticks() {
    let mut s = scene();
    s.max_av = 310.;
    s.ally_skill_points.initial = 3;
    for ally in &mut s.allies {
        ally.actions[0].kind = ActionKind::Skill;
        ally.actions[0].sp_cost = 1;
        ally.actions.push(idle());
    }
    s.allies[2].actions[0].effects.insert(
        0,
        Effect::InstantDot {
            element: Thunder,
            ratio: 2.,
            target: Target::AllEnemies,
        },
    );
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 1000. - 198. - 15. - 180. - 180.);
    assert!(state(&r, UnitId(3)).modifiers.is_empty());
}
#[test]
fn direct_hit_applies_shock_but_each_dot_only_resolves_damage() {
    let instant = Effect::InstantDot {
        element: Thunder,
        ratio: 1.,
        target: Target::AllEnemies,
    };
    for (max_av, extra) in [
        (101., None),
        (75., Some(instant)),
        (75., Some(detonate(1., None))),
    ] {
        let mut s = scene();
        // 只有第一种情况到达敌方回合，三种情况都在施加者第二次行动前结束。
        s.max_av = max_av;
        s.allies[0].stats.speed = 190.;
        let mut effects = vec![damage(5., Target::AllEnemies), apply("shock")];
        effects.extend(extra);
        s.allies[0].actions = vec![action("first", effects)];
        s.allies[1].actions = vec![idle()];
        s.allies[2].actions = vec![idle()];

        // 用伤害量区分直击与持续伤害，避免仅比较命中次数时两者互换。
        let hit_damage = Effect::DynamicEnergy {
            amount: Expression::Event {
                field: EventValue::Damage,
            },
            target: Target::SelfUnit,
        };
        let count = Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        };
        let dot = Effect::Conditional {
            condition: Condition::HitAttackType {
                attack_type: AttackType::Dot,
            },
            then_effects: vec![count.clone()],
            else_effects: vec![],
        };
        for (owner, event, effect) in [
            (UnitId(0), BattleEvent::Hit, hit_damage),
            (UnitId(1), BattleEvent::DamageResolved, count),
            (UnitId(2), BattleEvent::DamageResolved, dot),
        ] {
            s.mechanics.triggers.push(Trigger {
                owner: owner.into(),
                event,
                subject: Some(UnitId(0).into()),
                action: None,
                uses: 0,
                effects: vec![effect],
                expires_on: None,
                duration: 0,
            });
        }
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(3)).hp, 1000. - 5. - 10.);
        close(state(&r, UnitId(0)).energy, 5.);
        close(state(&r, UnitId(1)).energy, 2.);
        close(state(&r, UnitId(2)).energy, 1.);
    }
}

#[test]
fn reviving_cancels_remaining_sources() {
    let mut s = scene();
    s.waves[0][0].initial_hp = 5.;
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.allies[2].actions[0].effects = vec![detonate(1., None)];
    close(state(&simulate(&s, 1).unwrap(), UnitId(3)).hp, 500.);
}
mod formula;
mod removal;

fn break_scene(element: Element) -> Scenario {
    let mut s = scene();

    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 10.);
    s.mechanics.max_toughness.insert(UnitId(1), 20.);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![element]);
    s.max_av = 235.;
    s.ally_skill_points.initial = 1;
    let mut skill = action(
        "ignite",
        vec![
            apply("fire"),
            Effect::ElementalToughness {
                amount: 10.,
                element,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage: BreakDamage {
                    level_multiplier: 100.,
                    stance_unit: 10.,
                    break_effect: 0.,
                },
                target: Target::AllEnemies,
            },
            detonate(2., None),
        ],
    );
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    s.allies[0].actions = vec![skill, idle()];
    s.allies.truncate(1);
    s.waves[0][0].id = UnitId(1);
    let enemy = s.mechanics.element_profiles.remove(&UnitId(3)).unwrap();
    s.mechanics
        .element_profiles
        .retain(|id, _| *id == UnitId(0));
    s.mechanics.element_profiles.insert(UnitId(1), enemy);
    s
}

#[test]
fn mixed_detonation_stops_when_a_skill_dot_ends_the_boss_phase() {
    let mut s = break_scene(Fire);
    s.max_actions = 1;
    s.waves[0][0].initial_hp = 205.;
    s.allies[0].actions[0].effects[2] = detonate(1.25, None);
    s.mechanics.enemy_phases.insert(
        UnitId(1),
        vec![EnemyPhase {
            max_hp: 500.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    let r = simulate(&s, 1).unwrap();
    let boss = state(&r, UnitId(1));
    // 首次击破后余 5 点生命。技能灼烧打空旧血条，击破灼烧留到下次结算。
    assert_eq!(boss.phase, 2);
    close(boss.hp, 500.);
    assert_eq!(boss.modifiers.len(), 2);
}

#[test]
fn break_wind_shear_counts_stacks_added_before_detonation_and_natural_damage() {
    let mut s = break_scene(Wind);
    s.allies[0].actions[0].effects[2] = detonate(1.25, None);
    s.mechanics.register_trigger(Trigger {
        action: Some("break/wind_shear".into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BeforeDamage,
            vec![Effect::AddModifierStacks {
                id: "break/wind_shear".into(),
                amount: 1,
                from_any_source: false,
                target: Target::EventTarget,
            }],
        )
    });
    // 初次击破 150，技能灼烧每跳 10。击破风化引爆时两层，首次自然跳伤时三层。
    for (av, stacks, ticks, hp) in [
        (75., 2, 2, 1000. - 150. - 1.25 * (10. + 200.)),
        (126., 3, 1, 1000. - 150. - 1.25 * (10. + 200.) - 10. - 300.),
    ] {
        s.max_av = av;
        let result = simulate(&s, 1).unwrap();
        let enemy = state(&result, UnitId(1));
        let shear = &enemy.modifiers[1];
        assert_eq!(shear.stacks, stacks);
        assert_eq!(shear.remaining_ticks, Some(ticks));
        close(enemy.hp, hp);
    }
}

#[test]
fn skill_and_break_burn_both_detonate_and_keep_their_natural_ticks() {
    let mut s = break_scene(Fire);
    let r = simulate(&s, 1).unwrap();
    // 只引爆击破灼烧，前置事件导致复活时取消本跳。
    let mut break_only = s.clone();
    break_only.max_av = 75.;
    break_only.allies[0].actions[0].effects.remove(0);
    check_before_dot_revive(break_only, UnitId(1));
    // 技能灼烧和击破灼烧各引爆一次、自然跳两次。通用自然跳伤事件只统计技能。
    for (event, amount) in [
        (BattleEvent::BeforeBurnDamage, 1.),
        (BattleEvent::BeforeDotDamage, 10.),
    ] {
        s.mechanics.triggers.push(Trigger::new(
            UnitId(0),
            event,
            vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
        ));
    }
    let observed = simulate(&s, 1).unwrap();
    close(
        state(&observed, UnitId(0)).energy - state(&r, UnitId(0)).energy,
        26.,
    );
    close(state(&observed, UnitId(1)).hp, state(&r, UnitId(1)).hp);
    // 首次击破 200，立即两倍，之后自然跳两次。
    close(state(&r, UnitId(1)).hp, 1000. - 200. - 4. * 110.);
    assert!(state(&r, UnitId(1)).modifiers.is_empty());

    // 屏障抵挡直接击破伤害。技能和击破灼烧的引爆及自然结算均穿透。
    s.mechanics.modifier_definitions.insert(
        "barrier".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::BlockDamageExcludeDot,
                value: Expression::Constant { value: 1. },
            }],
        },
    );
    s.allies[0].actions[0].effects.insert(0, apply("barrier"));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 1000. - 4. * 110.);
}

#[test]
fn detonating_inside_opening_listener_does_not_expire_unprocessed_dots() {
    let mut s = scene();
    s.max_av = 101.;
    // 将施加者第二次行动排在敌方首次自然回合之后。
    s.allies[0].stats.speed = 190.;
    s.allies[2].actions = vec![idle()];
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(2).into(),
        event: BattleEvent::BeforeDotDamage,
        subject: Some(UnitId(3).into()),
        action: None,
        uses: 1,
        effects: vec![apply("fire"), detonate(2., None)],
        expires_on: None,
        duration: 0,
    });
    let r = simulate(&s, 1).unwrap();
    let target = state(&r, UnitId(3));
    // 新挂的火伤参加本次引爆，首次自然跳伤留给下回合。
    close(target.hp, 1000. - 3. * 90. - 2. * 99.);
    assert_eq!(target.modifiers.len(), 6);
    assert_eq!(
        target
            .modifiers
            .iter()
            .filter(|m| m.remaining_ticks == Some(1))
            .count(),
        5
    );
    assert_eq!(target.modifiers.last().unwrap().remaining_ticks, Some(2));
}

#[cfg(feature = "diagnostics")]
#[test]
fn dot_json_supports_all_elements_by_default_for_detonation() {
    let change: PropertyChange = serde_json::from_str(
        r#"{"property":{"dot":"thunder"},"value":{"op":"constant","value":1.0}}"#,
    )
    .unwrap();
    assert_eq!(change.property, Property::Dot(Thunder));
    let effect: Effect =
        serde_json::from_str(r#"{"type":"detonate","target":"ability_target","ratio":4.0}"#)
            .unwrap();
    assert!(matches!(
        effect,
        Effect::Detonate {
            element: None,
            ratio: 4.,
            ..
        }
    ));
}

#[test]
fn invalid_dot_configuration_fails() {
    for invalid in [
        detonate(-1., None),
        detonate(f64::NAN, None),
        Effect::InstantDot {
            element: Ice,
            ratio: 1.,
            target: Target::AllEnemies,
        },
    ] {
        let mut s = scene();
        s.allies[2].actions[0].effects = vec![invalid];
        assert!(simulate(&s, 1).is_err());
    }
    let mut s = scene();
    s.mechanics
        .modifier_definitions
        .get_mut("wind")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::Dot(Fire),
            value: Expression::Constant { value: 1. },
        });
    assert!(simulate(&s, 1).is_err());
}

#[test]
fn periodic_damage_stops_on_the_old_health_bar_before_the_boss_acts() {
    let mut s = scene();
    s.max_av = 110.;
    s.allies[2].actions = vec![idle()];
    s.waves[0][0].initial_hp = 2.;
    s.mechanics.enemy_phases.insert(
        UnitId(3),
        vec![EnemyPhase {
            max_hp: 500.,
            toughness: None,
            actions: Some(vec![action(
                "retort",
                vec![damage(17., Target::AllEnemies)],
            )]),
            clear_modifiers: true,
        }],
    );
    let r = simulate(&s, 1).unwrap();
    let boss = state(&r, UnitId(3));
    assert_eq!(boss.phase, 2);
    close(boss.hp, 500.);
    assert!(boss.modifiers.is_empty());
    close(state(&r, UnitId(0)).hp, 983.);
}

#[test]
fn independent_base_dots_keep_each_amount_through_detonation_and_expire() {
    let mut s = scene();
    let dot = s.mechanics.modifier_definitions.get_mut("wind").unwrap();
    dot.stack_mode = StackMode::Independent;
    dot.max_stacks = 1;
    dot.lifetime.as_mut().unwrap().ticks = 1;
    dot.properties[0] = PropertyChange {
        property: Property::BaseDamageDot(Imaginary),
        value: Expression::Variable { key: "base".into() },
    };
    let set = |value| Effect::SetDynamicValue {
        key: "base".into(),
        target: Target::SelfUnit,
        value: Expression::Constant { value },
    };
    s.allies[0].stats.damage_bonus = 3.;
    s.mechanics
        .element_profiles
        .get_mut(&UnitId(3))
        .unwrap()
        .resistance
        .insert(Imaginary, 0.8);
    s.allies[0].actions = vec![
        action(
            "apply",
            vec![set(10.), apply("wind"), set(30.), apply("wind"), set(90.)],
        ),
        idle(),
    ];
    s.allies[0].actions[0].kind = ActionKind::Skill;
    s.allies[0].actions[0].sp_cost = 1;
    s.ally_skill_points.initial = 1;
    s.allies[1].actions = vec![action("half", vec![detonate(0.5, Some(Imaginary))])];
    s.allies[2].actions = vec![idle()];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 980.);
    assert_eq!(state(&r, UnitId(3)).modifiers.len(), 2);
    s.max_av = 205.;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 940.);
    assert!(state(&r, UnitId(3)).modifiers.is_empty());
}

fn first_natural_burn(from_break: bool) -> Scenario {
    let mut s = break_scene(Fire);
    // 只施加一种灼烧，去掉主动引爆。首次自然回合分别在 100 和击破推迟后的 125。
    let effects = &mut s.allies[0].actions[0].effects;
    *effects = vec![effects.remove(usize::from(from_break))];
    s.max_av = 130.;
    s
}

#[test]
fn natural_burn_consumes_a_tick_only_after_the_last_damage_preview() {
    for (from_break, id) in [(false, "fire"), (true, "break/burn")] {
        for (event, expected) in [
            (BattleEvent::BeforeDamage, 2),
            (BattleEvent::BeforeDotHit, 2),
            (BattleEvent::DamageResolved, 1),
        ] {
            let mut s = first_natural_burn(from_break);
            s.waves[0][0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
            s.mechanics.register_trigger(Trigger {
                action: Some(id.into()),
                uses: 1,
                ..Trigger::new(
                    UnitId(0),
                    event,
                    vec![Effect::TrueDamage {
                        target: Target::EventTarget,
                        amount: Expression::Constant { value: 1500. },
                    }],
                )
            });
            let result = simulate(&s, 1).unwrap();
            let victim = state(&result, UnitId(1));
            close(victim.hp, 500.);
            assert_eq!(
                victim.modifiers[0].remaining_ticks,
                Some(expected),
                "{id} {event:?}"
            );
        }
    }
}

#[test]
fn replacing_burn_in_the_last_preview_cancels_the_old_hit() {
    for from_break in [false, true] {
        let mut s = first_natural_burn(from_break);
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(
                UnitId(0),
                BattleEvent::BeforeDotHit,
                vec![
                    Effect::RemoveDots {
                        target: Target::EventTarget,
                    },
                    apply("fire"),
                ],
            )
        });
        let result = simulate(&s, 1).unwrap();
        let victim = state(&result, UnitId(1));
        // 击破时已经结算 200 点初始伤害，新挂的技能灼烧保留全部寿命。
        close(victim.hp, if from_break { 800. } else { 1000. });
        assert_eq!(victim.modifiers.len(), 1);
        assert_eq!(victim.modifiers[0].id, "fire");
        assert_eq!(victim.modifiers[0].remaining_ticks, Some(2));
    }
}

#[test]
fn before_dot_revive_cancels_the_pending_hit() {
    let mut s = scene();
    s.allies[2].actions[0].effects = vec![detonate(1., None)];
    check_before_dot_revive(s, UnitId(3));
}

fn check_before_dot_revive(mut s: Scenario, victim: UnitId) {
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(victim.into()),
        uses: 1,
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BeforeDotHit,
            vec![Effect::TrueDamage {
                amount: Expression::Constant { value: 1500. },
                target: Target::EventTarget,
            }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, victim).revivals_left, 0);
    close(state(&r, victim).hp, 500.);
}

#[test]
fn later_dot_callback_cancels_the_prior_lifes_hit_and_share() {
    let mut s = scene();
    s.max_actions = 1;
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action(
        "dot",
        vec![Effect::InstantDot {
            element: Fire,
            ratio: 1.,
            target: Target::AllEnemies,
        }],
    )];
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    war_buff(&mut s, "share", &[]);
    s.mechanics.damage_shares.insert("share".into(), 0.5);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "share".into(),
            target: Target::AllAllies,
            stacks: Expression::Constant { value: 1. },
        }],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        uses: 1,
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BeforeDotHit,
            vec![Effect::ForceDefeatSelf],
        )
    });
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, UnitId(0)).revivals_left, 0);
    close(state(&r, UnitId(0)).hp, 500.);
    close(state(&r, UnitId(1)).hp, 995.);
    // 第三人承受自身的 10 点和第二人的 5 点，第一人旧生命的分摊已取消。
    close(state(&r, UnitId(2)).hp, 985.);
}

#[test]
fn bleed_uses_live_max_hp_on_detonation_and_tick_with_an_optional_attack_cap() {
    for (property, value, per_layer) in [
        (Property::CappedBleed { max_hp_percent: 5 }, 2., 20.),
        (Property::MaxHpBleed, 0.05, 75.),
        (Property::CappedBleed { max_hp_percent: 5 }, 12., 75.),
    ] {
        let mut s = scene();
        s.max_av = 101.;
        s.allies[0].stats.speed = 190.;
        s.allies[0].stats.damage_bonus = 0.2;
        s.mechanics
            .modifier_definitions
            .get_mut("bleed")
            .unwrap()
            .properties[0] = PropertyChange {
            property,
            value: Expression::Constant { value },
        };
        s.mechanics.modifier_definitions.insert(
            "hp".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::MaxHpFlat,
                    value: Expression::Constant { value: 500. },
                }],
            },
        );
        s.allies[0].actions = vec![action(
            "apply",
            vec![apply("bleed"), apply("bleed"), apply("hp")],
        )];
        s.allies[1].actions = vec![action("burst", vec![detonate(0.5, Some(Physical))])];
        s.allies[2].actions = vec![idle()];
        s.max_actions = 1;
        let before = state(&simulate(&s, 1).unwrap(), UnitId(3)).hp;
        for (actions, multiplier) in [(2, 0.5), (4, 1.5)] {
            s.max_actions = actions;
            let r = simulate(&s, 1).unwrap();
            close(
                before - state(&r, UnitId(3)).hp,
                per_layer * 2. * 1.2 * multiplier,
            );
        }
    }
}

fn install_hit_bonus(s: &mut Scenario, condition: Condition) {
    use battle_core::modifiers::{HitFilter, HitStat};
    s.mechanics.modifier_definitions.insert(
        "threshold".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::HitBonus {
                    filter: HitFilter::Any,
                    stat: HitStat::Damage,
                },
                value: Expression::When {
                    condition: Box::new(condition),
                    value: Box::new(Expression::Constant { value: 0.5 }),
                },
            }],
        },
    );
    s.mechanics.triggers.push(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "threshold".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::SelfUnit,
        }],
    ));
}

#[test]
fn matching_two_dots_counts_once_and_detonation_reads_live_target() {
    let mut s = scene();
    s.max_actions = 1;
    install_hit_bonus(
        &mut s,
        Condition::Any {
            conditions: [Thunder, Wind]
                .map(|element| Condition::HasDot {
                    element,
                    target: Target::ContextTarget,
                })
                .to_vec(),
        },
    );
    s.allies[0].actions = vec![action(
        "test",
        vec![
            apply("shock"),
            apply("wind"),
            damage(20., Target::AllEnemies),
            detonate(1., None),
        ],
    )];
    let result = simulate(&s, 7).unwrap();
    close(state(&result, UnitId(3)).hp, 1000. - 30. - 2. * 15.);
}

#[test]
fn threshold_is_rechecked_for_each_hit_and_target() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    install_hit_bonus(
        &mut s,
        Condition::Compare {
            left: Expression::TargetHealth {
                target: Target::ContextTarget,
                field: battle_core::expression::TargetHealthField::Hp,
            },
            comparison: Comparison::Greater,
            right: Expression::Multiply {
                left: Box::new(Expression::TargetHealth {
                    target: Target::ContextTarget,
                    field: battle_core::expression::TargetHealthField::MaxHp,
                }),
                right: Box::new(Expression::Constant { value: 0.5 }),
            },
        },
    );
    s.waves[0][0].initial_hp = 650.;
    s.waves[0][1].initial_hp = 500.;
    s.allies[0].actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            hits: 2,
            can_crit: false,
            target: Target::AllEnemies,
        }],
    )];
    let result = simulate(&s, 7).unwrap();
    close(state(&result, UnitId(1)).hp, 400.);
    close(state(&result, UnitId(2)).hp, 300.);
}

fn total_capped_bleed() -> Scenario {
    let mut s = scene();
    s.max_av = 101.;
    // 让来源第二次行动晚于受击者的自然跳伤。
    s.allies[0].stats.speed = 190.;
    let victim = &mut s.waves[0][0];
    victim.stats.max_hp = 2_000_000.;
    victim.initial_hp = victim.stats.max_hp;
    let bleed = s.mechanics.modifier_definitions.get_mut("bleed").unwrap();
    bleed.max_stacks = 4;
    bleed.properties[0] = PropertyChange {
        property: Property::TotalCappedBleed {
            source_hp_percent: 10_000,
        },
        value: Expression::Constant { value: 0.025 },
    };
    s.mechanics.modifier_definitions.insert(
        "increase".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::MaxHpFlat,
                value: Expression::Constant { value: 500. },
            }],
        },
    );
    s.allies[2].actions = vec![idle()];
    s
}

#[test]
fn bleed_caps_total_before_detonation_and_bonuses_and_keeps_source_hp() {
    for (before, expected) in [(false, 100_000.), (true, 150_000.)] {
        let mut s = total_capped_bleed();
        let increase = Effect::AddModifier {
            id: "increase".into(),
            target: Target::SelfUnit,
            stacks: Expression::Constant { value: 1. },
        };
        let mut effects = vec![apply("bleed"); 4];
        effects.insert(if before { 0 } else { 1 }, increase);
        s.allies[0].actions = vec![action("apply", effects)];
        s.allies[0].stats.damage_bonus = 0.2;
        s.allies[1].actions = vec![action("burst", vec![detonate(1.25, Some(Physical))])];
        for (actions, multiplier) in [(2, 1.25), (4, 2.25)] {
            s.max_actions = actions;
            let r = simulate(&s, 1).unwrap();
            close(
                2_000_000. - state(&r, UnitId(3)).hp,
                expected * multiplier * 1.2,
            );
        }
    }
}

#[test]
fn total_cap_uses_live_target_hp_and_applies_per_source() {
    let mut s = total_capped_bleed();
    s.allies[0].actions = vec![action("first", vec![apply("bleed"); 4])];
    s.allies[1].actions = vec![action("second", vec![apply("bleed"), apply("increase")])];
    s.allies[2].actions = vec![action("burst", vec![detonate(1., None)])];
    s.max_actions = 2;
    let before = state(&simulate(&s, 1).unwrap(), UnitId(3)).hp;
    s.max_actions = 3;
    let result = simulate(&s, 1).unwrap();
    close(before - state(&result, UnitId(3)).hp, 100_000. + 50_012.5);
}

#[test]
fn reentrant_detonation_reads_stacks_after_before_damage_and_keeps_each_source_cap() {
    let mut s = total_capped_bleed();
    s.max_actions = 3;
    s.allies[0].actions = vec![action(
        "first",
        vec![
            apply("bleed"),
            Effect::AddModifier {
                id: "increase".into(),
                target: Target::SelfUnit,
                stacks: Expression::Constant { value: 1. },
            },
        ],
    )];
    s.allies[1].stats.max_hp = 1_500.;
    s.allies[1].actions = vec![action("second", vec![apply("bleed"); 4])];
    s.allies[2].actions = vec![action("burst", vec![detonate(1.25, None)])];
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        uses: 1,
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BeforeDamage,
            vec![apply("bleed"), apply("bleed"), detonate(0.5, None)],
        )
    });
    let r = simulate(&s, 1).unwrap();
    let target = state(&r, UnitId(3));
    // 施加时来源生命上限分别为 1000、1500。内外两次引爆都按 3 层和 4 层截断。
    assert_eq!(target.modifiers.len(), 2);
    assert_eq!(target.modifiers[0].stacks, 3);
    assert_eq!(target.modifiers[1].stacks, 4);
    close(target.hp, 2_000_000. - (100_000. + 150_000.) * (0.5 + 1.25));
}
