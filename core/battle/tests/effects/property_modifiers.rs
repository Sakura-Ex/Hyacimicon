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
            UnitId(0),
            Property::DamageBonus,
            "combined damage bonus must be >= -1",
        ),
        (
            UnitId(0),
            Property::CritDamage,
            "combined critical damage must be >= 0",
        ),
        (
            UnitId(1),
            Property::Vulnerability,
            "combined vulnerability must be >= -1",
        ),
    ] {
        let mut hero = unit(UnitId(0), 100.0);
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
        let mut input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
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
fn mount(owner: UnitId, effects: Vec<Effect>) -> Trigger {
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
fn incoming_crit_restriction_applies_per_recipient_until_removed() {
    let mut hero = unit(UnitId(0), 200.);
    hero.stats.crit_rate = 1.;
    let hit = Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 10.,
        hits: 1,
        can_crit: true,
        target: Target::AllEnemies,
    };
    hero.actions = vec![action("hits", vec![hit.clone(), Effect::AttackFinish, hit])];
    let holder = UnitId(1);
    let mut s = scenario(
        vec![hero],
        vec![vec![unit(holder, 10.), unit(UnitId(2), 10.)]],
    );
    s.max_actions = 1;
    let mut guard = definition(StackMode::ReplaceGlobal, None, 1.);
    guard.properties[0].property = Property::Restrict(Permission::ReceiveCritical);
    s.mechanics
        .modifier_definitions
        .insert("guard".into(), guard);
    let mut start = Trigger::new(
        holder,
        BattleEvent::BeforeBeingAttacked,
        vec![add("guard", Target::SelfUnit)],
    );
    start.uses = 1;
    s.mechanics.register_trigger(start);
    s.mechanics.register_trigger(Trigger::new(
        holder,
        BattleEvent::AfterBeingAttacked,
        vec![Effect::RemoveModifier {
            id: "guard".into(),
            from_any_source: true,
            target: Target::SelfUnit,
        }],
    ));
    let r = simulate(&s, 2, true).unwrap();
    let critical = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.critical)
        .collect::<Vec<_>>();
    assert_eq!(critical, [Some(false), Some(true), Some(true), Some(true)]);
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        lucky_hit_rate: 1.,
        ..Default::default()
    });
    let war = simulate(&s, 2, true).unwrap();
    assert_eq!(
        war.events.iter().filter(|e| e.kind == "lucky_hit").count(),
        4
    );
}

#[test]
fn defense_ratio_uses_base_defense_and_expires_on_owner_clock() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.stats.level = 80;
    hero.stats.defense_ignore = 0.2;
    hero.actions = vec![action("strike", vec![damage(100.0, Target::AbilityTarget)])];
    let mut enemy = unit(UnitId(1), 120.0);
    enemy.stats.defense = 1500.0;
    let mut input = scenario(vec![hero], vec![vec![enemy]]);
    input.max_actions = 8;
    input.mechanics.base_defense.insert(UnitId(1), 1000.0);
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
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::TurnEnd,
        subject: Some(EventId::Unit(UnitId(0))),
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
    assert!(state(&result, UnitId(1)).modifiers.is_empty());

    input.mechanics.base_defense.clear();
    assert_eq!(
        simulate(&input, 4, false).unwrap_err(),
        "missing base defense for unit 1"
    );
    input.mechanics.base_defense.insert(UnitId(1), f64::NAN);
    assert_eq!(
        simulate(&input, 4, false).unwrap_err(),
        "base defense for unit 1 must be finite and non-negative"
    );
    input.mechanics.base_defense.insert(UnitId(1), 4000.0);
    assert_eq!(
        simulate(&input, 4, false).unwrap_err(),
        "modified defense for unit 1 must be non-negative"
    );
}

#[test]
fn defense_scaled_shields_use_the_same_active_defense() {
    let mut hero = unit(UnitId(0), 100.0);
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
    let mut input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    input.max_actions = 1;
    input.mechanics.base_defense.insert(UnitId(0), 400.0);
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
        UnitId(1),
        vec![add("defense_down", Target::AllEnemies)],
    ));

    let result = simulate(&input, 4, false).unwrap();
    close(state(&result, UnitId(0)).shield, 225.0);
}

#[test]
fn sourced_property_values_apply_once_and_owner_expiry_restores_base() {
    let mut a = unit(UnitId(0), 100.0);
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
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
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
        .push(mount(UnitId(0), vec![add("buff", Target::SelfUnit)]));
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
    assert!(state(&r, UnitId(0)).modifiers.is_empty());
}

#[test]
fn stacking_sources_are_separate_and_explicit_removal_is_source_scoped() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "remove",
        vec![Effect::RemoveModifier {
            id: "buff".into(),
            from_any_source: false,
            target: Target::AllAllies,
        }],
    )];
    let mut s = scenario(
        vec![a, unit(UnitId(1), 1.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    s.mechanics
        .modifier_definitions
        .insert("buff".into(), definition(StackMode::AddBySource, None, 0.3));
    s.mechanics.triggers = vec![
        mount(
            UnitId(0),
            vec![
                add("buff", Target::AllAllies),
                add("buff", Target::AllAllies),
                add("buff", Target::AllAllies),
            ],
        ),
        mount(UnitId(1), vec![add("buff", Target::AllAllies)]),
    ];
    s.max_actions = 1;
    let r = simulate(&s, 4, true).unwrap();
    for id in [UnitId(0), UnitId(1)] {
        let mods = &state(&r, id).modifiers;
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].source, EventId::Unit(UnitId(1)));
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
        vec![unit(UnitId(0), 100.0), unit(UnitId(1), 1.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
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
        .push(mount(UnitId(0), vec![add("buff", Target::AllAllies)]));
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(1)),
        event: BattleEvent::TurnEnd,
        subject: Some(EventId::Unit(UnitId(0))),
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
    assert!(state(&r, UnitId(1)).modifiers.is_empty());
}

#[test]
fn a_hit_listener_property_change_affects_the_next_hit_in_the_same_action() {
    let mut a = unit(UnitId(0), 100.0);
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
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.mechanics.modifier_definitions.insert(
        "buff".into(),
        definition(StackMode::ReplaceBySource, None, 0.3),
    );
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::Hit,
        subject: Some(EventId::Unit(UnitId(0))),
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
    let mut hero = unit(UnitId(0), 100.0);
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
    let mut enemy = unit(UnitId(1), 1.0);
    enemy.stats.vulnerability = 0.125;
    enemy.stats.defense = 420.0;
    enemy.stats.toughness_broken = false;
    enemy.initial_hp = 990.0;
    let mut other = unit(UnitId(2), 1.0);
    other.stats.vulnerability = 0.125;
    let mut s = scenario(vec![hero], vec![vec![enemy, other]]);
    s.max_actions = 1;
    s.mechanics.base_defense.insert(UnitId(1), 420.0);
    s.mechanics.toughness.insert(UnitId(1), 10.0);
    s.mechanics.max_toughness.insert(UnitId(1), 10.0);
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
    for id in [UnitId(0), UnitId(1), UnitId(2)] {
        s.mechanics
            .element_profiles
            .insert(id, element_panel.clone());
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
        mount(UnitId(0), vec![add(mark, Target::SelfUnit)]),
        mount(
            UnitId(1),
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
        (EventId::Unit(UnitId(1)), 53.4375),
        (EventId::Unit(UnitId(2)), 112.5),
        (EventId::Unit(UnitId(1)), 56.25),
        (EventId::Unit(UnitId(2)), 112.5),
        (EventId::Unit(UnitId(1)), 19.6875),
        (EventId::Unit(UnitId(1)), 65.625),
        (EventId::Unit(UnitId(2)), 112.5),
        (EventId::Unit(UnitId(1)), 59.375),
        (EventId::Unit(UnitId(2)), 112.5),
    ]
    .into_iter()
    .zip(hits.iter())
    {
        assert_eq!(hit.target.clone(), Some(target));
        close(hit.amount.unwrap(), amount);
    }
    assert_eq!(hits.len(), 9);
    assert_eq!(hits[4].kind, "break_damage");
    let active: Vec<_> = state(&result, UnitId(1))
        .modifiers
        .iter()
        .filter(|modifier| modifier.id == mark)
        .collect();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].source, EventId::Unit(UnitId(1)));
    assert_eq!(active[0].stacks, 1);
}
