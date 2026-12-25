use crate::common;
use battle_core::{
    diagnostics::simulate,
    elements::{DamageElement, Element, ElementProfile},
    expression::Expression,
    model::*,
    modifiers::*,
};
use common::*;

fn num(value: f64) -> Expression {
    Expression::Constant { value }
}

/// 合法初始面板也可能被动态状态推到非法乘区，执行时应返回错误。
#[test]
fn negative_runtime_property_totals_cannot_create_shields_or_healing() {
    for (owner, property, expected) in [
        (
            "hero",
            Property::DamageBonus,
            "combined damage bonus must be >= -1",
        ),
        (
            "hero",
            Property::CritDamage,
            "combined critical damage must be >= 0",
        ),
        (
            "enemy",
            Property::Vulnerability,
            "combined vulnerability must be >= -1",
        ),
    ] {
        let mut hero = unit("hero", 100.0);
        hero.stats.crit_rate = 1.0;
        hero.actions = vec![action(
            "strike",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 10.0,
                hits: 1,
                can_crit: true,
                target: Target::AbilityTarget,
            }],
        )];
        let mut input = scenario(vec![hero], vec![vec![unit("enemy", 1.0)]]);
        input.mechanics.modifier_definitions.insert(
            "negative".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property,
                    value: num(-3.0),
                }],
            },
        );
        input
            .mechanics
            .triggers
            .push(mount(owner, vec![add("negative", Target::SelfUnit)]));
        assert_eq!(simulate(&input, 7, false).unwrap_err(), expected);
    }
}
fn add(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: num(1.0),
        target,
    }
}
fn definition(mode: StackMode, lifetime: Option<Lifetime>, value: f64) -> ModifierDefinition {
    ModifierDefinition {
        stack_mode: mode,
        max_stacks: 2,
        lifetime,
        properties: vec![PropertyChange {
            property: Property::DamageBonus,
            value: num(value),
        }],
    }
}
fn mount(owner: &str, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects,
        expires_on: None,
        duration: 0,
    }
}

#[test]
fn defense_ratio_uses_base_defense_and_expires_on_owner_clock() {
    let mut hero = unit("hero", 100.0);
    hero.stats.level = 80;
    hero.stats.defense_ignore = 0.2;
    hero.actions = vec![action("strike", vec![damage(100.0, Target::AbilityTarget)])];
    let mut enemy = unit("enemy", 120.0);
    enemy.stats.defense = 1500.0;
    let mut input = scenario(vec![hero], vec![vec![enemy]]);
    input.max_actions = 8;
    input.mechanics.base_defense.insert("enemy".into(), 1000.0);
    input.mechanics.modifier_definitions.insert(
        "defense_down".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::DefenseAddedRatio,
                value: num(-0.5),
            }],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: "hero".into(),
        event: BattleEvent::TurnEnd,
        subject: Some("hero".into()),
        action: None,
        uses: 1,
        effects: vec![add("defense_down", Target::AllEnemies)],
        expires_on: None,
        duration: 0,
    });

    let result = simulate(&input, 4, true).unwrap();
    let hits: Vec<_> = result
        .events
        .iter()
        .filter(|event| event.kind == "damage")
        .map(|event| event.amount.unwrap())
        .collect();
    assert_eq!(hits.len(), 4);
    let assembled_hit = 100.0 * 1000.0 / (1000.0 + 1500.0 * 0.8);
    close(hits[0], assembled_hit);
    close(hits[1], 100.0 * 1000.0 / (1000.0 + 1000.0 * 0.8));
    close(hits[2], assembled_hit);
    close(hits[3], assembled_hit);
    assert!(state(&result, "enemy").modifiers.is_empty());

    input.mechanics.base_defense.clear();
    assert_eq!(
        simulate(&input, 4, false).unwrap_err(),
        "missing base defense for unit enemy"
    );
    input
        .mechanics
        .base_defense
        .insert("enemy".into(), f64::NAN);
    assert_eq!(
        simulate(&input, 4, false).unwrap_err(),
        "base defense for unit enemy must be finite and non-negative"
    );
    input.mechanics.base_defense.insert("enemy".into(), 4000.0);
    assert_eq!(
        simulate(&input, 4, false).unwrap_err(),
        "modified defense for unit enemy must be non-negative"
    );
}

#[test]
fn defense_scaled_shields_use_the_same_active_defense() {
    let mut hero = unit("hero", 100.0);
    hero.stats.defense = 600.0;
    hero.actions = vec![action(
        "shield",
        vec![Effect::Shield {
            scale: Scale::Defense,
            ratio: 0.5,
            flat: 25.0,
            max_total: 1000.0,
            duration_turns: 2,
            target: Target::SelfUnit,
        }],
    )];
    let mut input = scenario(vec![hero], vec![vec![unit("enemy", 1.0)]]);
    input.max_actions = 1;
    input.mechanics.base_defense.insert("hero".into(), 400.0);
    input.mechanics.modifier_definitions.insert(
        "defense_down".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DefenseAddedRatio,
                value: num(-0.5),
            }],
        },
    );
    input.mechanics.triggers.push(mount(
        "enemy",
        vec![add("defense_down", Target::AllEnemies)],
    ));

    let result = simulate(&input, 4, false).unwrap();
    close(state(&result, "hero").shield, 225.0);
}

#[test]
fn sourced_property_values_apply_once_and_owner_expiry_restores_base() {
    let mut a = unit("a", 100.0);
    a.stats.crit_rate = 1.0;
    a.actions = vec![action(
        "strike",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 100.0,
            hits: 1,
            can_crit: true,
            target: Target::AbilityTarget,
        }],
    )];
    let mut s = scenario(vec![a], vec![vec![unit("e", 1.0)]]);
    let lifetime = Some(Lifetime {
        event: BattleEvent::TurnEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.mechanics.modifier_definitions.insert(
        "buff".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime,
            properties: vec![
                PropertyChange {
                    property: Property::CritDamage,
                    value: num(0.6),
                },
                PropertyChange {
                    property: Property::DamageBonus,
                    value: num(0.3),
                },
            ],
        },
    );
    s.mechanics
        .triggers
        .push(mount("a", vec![add("buff", Target::SelfUnit)]));
    s.max_actions = 2;
    let r = simulate(&s, 4, true).unwrap();
    let hits: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.amount.unwrap())
        .collect();
    close(hits[0], 100.0 * 1.3 * 2.6);
    close(hits[1], 100.0 * 2.0);
    assert!(state(&r, "a").modifiers.is_empty());
}

#[test]
fn stacking_sources_are_separate_and_explicit_removal_is_source_scoped() {
    let mut a = unit("a", 100.0);
    a.actions = vec![action(
        "remove",
        vec![Effect::RemoveModifier {
            id: "buff".into(),
            from_any_source: false,
            target: Target::AllAllies,
        }],
    )];
    let mut s = scenario(vec![a, unit("b", 1.0)], vec![vec![unit("e", 1.0)]]);
    s.mechanics
        .modifier_definitions
        .insert("buff".into(), definition(StackMode::AddBySource, None, 0.3));
    s.mechanics.triggers = vec![
        mount(
            "a",
            vec![
                add("buff", Target::AllAllies),
                add("buff", Target::AllAllies),
                add("buff", Target::AllAllies),
            ],
        ),
        mount("b", vec![add("buff", Target::AllAllies)]),
    ];
    s.max_actions = 1;
    let r = simulate(&s, 4, true).unwrap();
    for id in ["a", "b"] {
        let mods = &state(&r, id).modifiers;
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].source, "b");
        assert_eq!(mods[0].stacks, 1);
    }
    assert_eq!(
        r.events
            .iter()
            .filter(|e| e.kind == "modifier_applied" && e.amount == Some(2.0))
            .count(),
        4
    );
}

#[test]
fn source_clock_expiry_happens_before_turn_end_listener_damage() {
    let mut s = scenario(
        vec![unit("a", 100.0), unit("b", 1.0)],
        vec![vec![unit("e", 1.0)]],
    );
    s.mechanics.modifier_definitions.insert(
        "buff".into(),
        definition(
            StackMode::ReplaceBySource,
            Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Source,
                ticks: 1,
            }),
            1.0,
        ),
    );
    s.mechanics
        .triggers
        .push(mount("a", vec![add("buff", Target::AllAllies)]));
    s.mechanics.triggers.push(Trigger {
        owner: "b".into(),
        event: BattleEvent::TurnEnd,
        subject: Some("a".into()),
        action: None,
        uses: 1,
        effects: vec![damage(100.0, Target::EnemyLowestHp)],
        expires_on: None,
        duration: 0,
    });
    // The action-limit checkpoint is before TurnEnd; allow that turn to finish.
    s.max_actions = 2;
    let r = simulate(&s, 4, true).unwrap();
    close(
        r.events
            .iter()
            .find(|e| e.kind == "damage")
            .unwrap()
            .amount
            .unwrap(),
        100.0,
    );
    assert!(state(&r, "b").modifiers.is_empty());
}

#[test]
fn a_hit_listener_property_change_affects_the_next_hit_in_the_same_action() {
    let mut a = unit("a", 100.0);
    a.actions = vec![action(
        "multi",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 100.0,
            hits: 2,
            can_crit: false,
            target: Target::AbilityTarget,
        }],
    )];
    let mut s = scenario(vec![a], vec![vec![unit("e", 1.0)]]);
    s.mechanics.modifier_definitions.insert(
        "buff".into(),
        definition(StackMode::ReplaceBySource, None, 0.3),
    );
    s.mechanics.triggers.push(Trigger {
        owner: "a".into(),
        event: BattleEvent::Hit,
        subject: Some("a".into()),
        action: None,
        uses: 1,
        effects: vec![add("buff", Target::SelfUnit)],
        expires_on: None,
        duration: 0,
    });
    s.max_actions = 1;
    let r = simulate(&s, 4, true).unwrap();
    let hits: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.amount.unwrap())
        .collect();
    assert_eq!(hits, vec![100.0, 130.0]);
}

#[test]
fn vulnerability_uses_only_the_target_panel_and_active_modifier_sources() {
    let mark = "vulnerability";
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action(
        "strike",
        vec![
            damage(100.0, Target::AllEnemies),
            add(mark, Target::AbilityTarget),
            Effect::ElementalDamage {
                scale: Scale::Attack,
                ratio: num(0.0),
                flat: num(100.0),
                element: DamageElement::Fixed {
                    element: Element::Fire,
                },
                attack_type: AttackType::Direct,
                can_crit: false,
                target: Target::AllEnemies,
            },
            add(mark, Target::AbilityTarget),
            add(mark, Target::AbilityTarget),
            Effect::ImaginaryToughness {
                amount: 10.0,
                break_damage: ImaginaryBreakDamage {
                    level_multiplier: 80.0,
                    break_effect: 0.0,
                    stance_unit: 10.0,
                },
                target: Target::AbilityTarget,
            },
            damage(100.0, Target::AllEnemies),
            Effect::RemoveModifier {
                id: mark.into(),
                from_any_source: false,
                target: Target::AbilityTarget,
            },
            damage(100.0, Target::AllEnemies),
        ],
    )];
    let mut enemy = unit("enemy", 1.0);
    enemy.stats.vulnerability = 0.125;
    enemy.stats.defense = 420.0;
    enemy.stats.toughness_broken = false;
    enemy.initial_hp = 990.0;
    let mut other = unit("other", 1.0);
    other.stats.vulnerability = 0.125;
    let mut s = scenario(vec![hero], vec![vec![enemy, other]]);
    s.max_actions = 1;
    s.mechanics.base_defense.insert("enemy".into(), 420.0);
    s.mechanics.toughness.insert("enemy".into(), 10.0);
    s.mechanics.max_toughness.insert("enemy".into(), 10.0);
    let element_panel = ElementProfile {
        damage_bonus: Element::ALL
            .into_iter()
            .map(|element| (element, 0.0))
            .collect(),
        resistance: Element::ALL
            .into_iter()
            .map(|element| (element, 0.0))
            .collect(),
    };
    for id in ["hero", "enemy", "other"] {
        s.mechanics
            .element_profiles
            .insert(id.into(), element_panel.clone());
    }
    s.mechanics.modifier_definitions.insert(
        mark.into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 2,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::Vulnerability,
                value: num(0.0625),
            }],
        },
    );
    s.mechanics.modifier_definitions.insert(
        "defense".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DefenseAddedRatio,
                value: num(-0.5),
            }],
        },
    );
    s.mechanics.triggers = vec![
        mount("hero", vec![add(mark, Target::SelfUnit)]),
        mount(
            "enemy",
            vec![
                add(mark, Target::SelfUnit),
                add("defense", Target::SelfUnit),
            ],
        ),
    ];

    let result = simulate(&s, 4, true).unwrap();
    let hits: Vec<_> = result
        .events
        .iter()
        .filter(|event| matches!(event.kind.as_str(), "damage" | "break_damage"))
        .collect();
    for ((target, amount), hit) in [
        ("enemy", 53.4375),
        ("other", 112.5),
        ("enemy", 56.25),
        ("other", 112.5),
        ("enemy", 19.6875),
        ("enemy", 65.625),
        ("other", 112.5),
        ("enemy", 59.375),
        ("other", 112.5),
    ]
    .into_iter()
    .zip(hits.iter())
    {
        assert_eq!(hit.target.as_deref(), Some(target));
        close(hit.amount.unwrap(), amount);
    }
    assert_eq!(hits.len(), 9);
    assert_eq!(hits[4].kind, "break_damage");
    let active: Vec<_> = state(&result, "enemy")
        .modifiers
        .iter()
        .filter(|modifier| modifier.id == mark)
        .collect();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].source, "enemy");
    assert_eq!(active[0].stacks, 1);
}

#[cfg(feature = "diagnostics")]
#[test]
fn new_runtime_properties_and_condition_round_trip_json() {
    for property in [
        Property::BasicDamageBonus,
        Property::UltimateOrInsertDefenseIgnore,
    ] {
        let json = serde_json::to_string(&property).unwrap();
        let back: Property = serde_json::from_str(&json).unwrap();
        assert_eq!(back, property);
    }
    let cond = Condition::SingleAllyTarget;
    let json = serde_json::to_string(&cond).unwrap();
    let back: Condition = serde_json::from_str(&json).unwrap();
    assert!(matches!(back, Condition::SingleAllyTarget));
}
