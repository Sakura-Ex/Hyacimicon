//! 用可手算的效果组合验证属性读写，不依赖具体角色配置。
mod health;
use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression as E,
    mechanics::attributes::{Attribute::*, Layer, Read},
    model::*,
    modifiers::*,
};

fn num(value: f64) -> E {
    E::Constant { value }
}
fn times(left: E, ratio: f64) -> E {
    E::Multiply {
        left: Box::new(left),
        right: Box::new(num(ratio)),
    }
}
fn apply(s: &mut Scenario, id: &str, property: Property, value: E) -> Effect {
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 2,
            lifetime: None,
            properties: vec![PropertyChange { property, value }],
        },
    );
    Effect::AddModifier {
        id: id.into(),
        target: Target::SelfUnit,
        stacks: num(1.0),
    }
}
fn setup() -> Scenario {
    let mut hero = unit("hero", 100.0);
    hero.initial_hp = 100.0;
    let mut s = scenario(vec![hero], vec![vec![unit("enemy", 1.0)]]);
    s.max_actions = 1;
    s
}
fn heal() -> Effect {
    Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.0,
        flat: 100.0,
        target: Target::SelfUnit,
    }
}

#[test]
fn shared_break_effect_counts_for_total_damage_but_not_basic_healing() {
    let mut s = setup();
    let shared = apply(
        &mut s,
        "shared",
        Property::conversion(BreakEffect),
        num(0.24),
    );
    let dmg = apply(
        &mut s,
        "dmg",
        Property::Conversion {
            target: DamageBonus,
            layer: Layer::Basic,
        },
        E::Attribute {
            stat: BreakEffect,
            read: Read::Total,
        },
    );
    let healing = apply(
        &mut s,
        "healing",
        Property::conversion(HealingBonus),
        times(E::attribute(BreakEffect), 0.5),
    );
    let ordinary = apply(&mut s, "ordinary", Property::Bonus(BreakEffect), num(0.188));
    let hit = damage(100.0, Target::AbilityTarget);
    s.allies[0].actions = vec![action(
        "test",
        vec![
            dmg,
            healing,
            ordinary,
            shared,
            hit.clone(),
            heal(),
            Effect::RemoveModifier {
                id: "shared".into(),
                target: Target::SelfUnit,
                from_any_source: true,
            },
            hit,
            heal(),
        ],
    )];
    let result = simulate(&s, 7).unwrap();
    close(state(&result, "hero").hp, 100.0 + 2.0 * 109.4);
    close(state(&result, "enemy").hp, 1000.0 - 142.8 - 118.8);
}

#[test]
fn healing_ignores_shared_break_but_tracks_ordinary_break_until_expiry() {
    let mut s = setup();
    s.allies[0].stats.max_hp = 1500.0;
    s.allies[0].stats.healing_bonus = 0.3455;
    let base = apply(&mut s, "base", Property::Bonus(BreakEffect), num(1.005));
    let share = apply(
        &mut s,
        "share",
        Property::conversion(BreakEffect),
        num(0.24),
    );
    let passive = apply(
        &mut s,
        "passive",
        Property::conversion(HealingBonus),
        times(E::attribute(BreakEffect), 0.5),
    );
    s.mechanics
        .modifier_definitions
        .get_mut("base")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::NormalTurnStartEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.allies[0].actions = vec![action(
        "test",
        vec![heal(), base, passive, heal(), share, heal()],
    )];
    s.max_actions = 2;
    // 第二轮开头只剩额外区；重施时限制被动为一层。
    s.mechanics
        .modifier_definitions
        .get_mut("passive")
        .unwrap()
        .max_stacks = 1;
    close(
        state(&simulate(&s, 7).unwrap(), "hero").hp,
        100.0 + 2.0 * 134.55 + 4.0 * 184.8,
    );
}

#[test]
fn attack_conversion_excludes_the_whole_extra_buff_and_counts_basic_snapshot() {
    let mut s = setup();
    s.allies[0].stats.attack = 2488.0;
    s.allies[0].stats.max_hp = 4205.0;
    let steps = E::Floor {
        value: Box::new(E::Divide {
            left: Box::new(E::Subtract {
                left: Box::new(E::attribute(Attack)),
                right: Box::new(num(1800.0)),
            }),
            right: Box::new(num(10.0)),
        }),
    };
    let core = apply(
        &mut s,
        "core",
        Property::conversion(BreakEffect),
        times(steps, 0.008),
    );
    let report = apply(
        &mut s,
        "report",
        Property::conversion(DamageBonus),
        E::Attribute {
            stat: BreakEffect,
            read: Read::Total,
        },
    );
    let extra = apply(
        &mut s,
        "extra",
        Property::conversion(Attack),
        E::Add {
            left: Box::new(times(E::attribute(Attack), 0.228)),
            right: Box::new(num(200.0)),
        },
    );
    let flat = apply(
        &mut s,
        "flat",
        Property::Snapshot {
            target: Attack,
            layer: Layer::Basic,
        },
        times(E::MaxHp, 0.03),
    );
    let hit = damage(100.0, Target::AbilityTarget);
    s.allies[0].actions = vec![action(
        "test",
        vec![core, report, extra, hit.clone(), flat, hit],
    )];
    close(
        state(&simulate(&s, 7).unwrap(), "enemy").hp,
        1000.0 - 154.4 - 164.8,
    );
}

#[test]
fn live_and_snapshot_read_the_applying_unit_at_different_times() {
    let mut s = setup();
    let mut ally = unit("ally", 90.0);
    ally.stats.attack = 20.0;
    ally.actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.0,
            flat: 0.0,
            hits: 1,
            can_crit: false,
            target: Target::AbilityTarget,
        }],
    )];
    s.allies.push(ally);
    s.max_actions = 2;
    let mut live = apply(
        &mut s,
        "live",
        Property::conversion(Attack),
        E::attribute(Attack),
    );
    let mut snap = apply(
        &mut s,
        "snap",
        Property::snapshot(Attack),
        E::attribute(Attack),
    );
    for effect in [&mut live, &mut snap] {
        if let Effect::AddModifier { target, .. } = effect {
            *target = Target::AllAllies;
        }
    }
    let bonus = apply(&mut s, "bonus", Property::Bonus(Attack), num(5.0));
    s.allies[0].actions = vec![action("give", vec![live, snap, bonus.clone(), bonus])];
    close(
        state(&simulate(&s, 7).unwrap(), "enemy").hp,
        1000.0 - (20.0 + 10.0 + 20.0),
    );
}

#[test]
fn total_read_back_into_same_attribute_rejects_cycle() {
    let mut s = setup();
    let cycle = apply(
        &mut s,
        "loop",
        Property::conversion(DamageBonus),
        E::Attribute {
            stat: DamageBonus,
            read: Read::Total,
        },
    );
    s.allies[0].actions = vec![action(
        "test",
        vec![cycle, damage(100.0, Target::AbilityTarget)],
    )];
    assert!(simulate(&s, 7).unwrap_err().contains("cyclic attribute"));
}

#[test]
fn live_speed_uses_restored_hp_without_resetting_distance() {
    use battle_core::expression::TargetHealthField;
    let cost = Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 1. },
        minimum_hp: 0.,
        target: Target::SelfUnit,
    };
    let cases = [
        (cost.clone(), true, false, 500.),
        (cost, false, true, 500.),
        (heal(), false, false, 200.),
        (
            Effect::SetHpFraction {
                fraction: 0.5,
                target: Target::SelfUnit,
            },
            false,
            false,
            500.,
        ),
    ];
    for (effect, revive, prevent, hp) in cases {
        let mut s = setup();
        s.max_actions = 2;
        s.waves[0][0].stats.speed = 150.;
        if revive {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
        }
        let haste = apply(
            &mut s,
            "health_speed",
            Property::conversion(Speed),
            times(
                E::TargetHealth {
                    target: Target::SelfUnit,
                    field: TargetHealthField::Hp,
                },
                0.1,
            ),
        );
        let hook = |event, subject, effect| Trigger {
            owner: "hero".into(),
            event,
            subject,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![effect],
        };
        s.mechanics.triggers.extend([
            hook(BattleEvent::BattleStart, None, haste),
            hook(BattleEvent::TurnEnd, Some("enemy".into()), effect),
        ]);
        if prevent {
            s.mechanics.triggers.push(hook(
                BattleEvent::HpLost,
                Some("hero".into()),
                Effect::RestoreEventHp { fraction: 0.5 },
            ));
        }
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, "hero");
        close(hero.hp, hp);
        let speed = 100. + hp * 0.1;
        close(hero.speed, speed);
        // 敌方行动前按 110 速走过的距离保留，之后用恢复生命后的速度。
        let at = 10000. / 150.;
        close(r.elapsed_av, at + (10000. - 110. * at) / speed);
    }
}

#[test]
fn basic_damage_bonus_and_scoped_defense_ignore_apply_only_to_matching_hits() {
    use battle_core::elements::{DamageElement, Element, ElementProfile};

    let hit = |attack_type: AttackType| Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: num(1.0),
        flat: num(0.0),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type,
        can_crit: false,
        target: Target::AbilityTarget,
    };
    let dmg = |bonus: f64, ignore: f64| {
        100.0 * (1.0 + bonus) * (1000.0 / (1000.0 + 1000.0 * (1.0 - ignore)))
    };
    let setup_scene =
        |mut hero: Unit, enemy: Unit, max_actions: u32, extra_props: Vec<PropertyChange>| {
            hero.stats.level = 80;
            hero.stats.attack = 100.0;
            hero.stats.crit_rate = 0.0;
            hero.initial_energy = 100.0;
            hero.max_energy = 100.0;
            let mut s = scenario(vec![hero], vec![vec![enemy]]);
            s.max_actions = max_actions;
            s.mechanics.element_profiles.insert(
                "hero".into(),
                ElementProfile {
                    damage_bonus: [(Element::Physical, 0.0)].into_iter().collect(),
                    resistance: Default::default(),
                },
            );
            s.mechanics.element_profiles.insert(
                "enemy".into(),
                ElementProfile {
                    damage_bonus: Default::default(),
                    resistance: [(Element::Physical, 0.0)].into_iter().collect(),
                },
            );
            let mut props = vec![
                PropertyChange {
                    property: Property::BasicDamageBonus,
                    value: num(0.5),
                },
                PropertyChange {
                    property: Property::UltimateOrInsertDefenseIgnore,
                    value: num(0.25),
                },
            ];
            props.extend(extra_props);
            s.mechanics.modifier_definitions.insert(
                "scoped".into(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties: props,
                },
            );
            s.mechanics.triggers.push(Trigger {
                owner: "hero".into(),
                event: BattleEvent::BattleStart,
                subject: None,
                action: None,
                uses: 1,
                expires_on: None,
                duration: 0,
                effects: vec![Effect::AddModifier {
                    id: "scoped".into(),
                    target: Target::SelfUnit,
                    stacks: num(1.0),
                }],
            });
            s
        };
    let make_enemy = || {
        let mut enemy = unit("enemy", 10.0);
        enemy.stats.max_hp = 10_000.0;
        enemy.initial_hp = 10_000.0;
        enemy.stats.defense = 1000.0;
        enemy.stats.resistance = 0.0;
        enemy
    };

    for (action_id, kind, attack_type, extra_props, expected_loss) in [
        (
            "ult",
            ActionKind::Ultimate,
            AttackType::Ultimate,
            vec![],
            dmg(0.0, 0.25),
        ),
        (
            "ult_as_fua",
            ActionKind::Ultimate,
            AttackType::Ultimate,
            vec![PropertyChange {
                property: Property::UltimateAsFollowUp,
                value: num(1.0),
            }],
            dmg(0.0, 0.25),
        ),
        (
            "basic",
            ActionKind::Basic,
            AttackType::Direct,
            vec![],
            dmg(0.5, 0.0),
        ),
        (
            "fua",
            ActionKind::FollowUp,
            AttackType::Insert,
            vec![],
            dmg(0.0, 0.25),
        ),
        (
            "skill",
            ActionKind::Skill,
            AttackType::Direct,
            vec![],
            dmg(0.0, 0.0),
        ),
    ] {
        let mut hero = unit("hero", 100.0);
        hero.actions = if kind == ActionKind::FollowUp {
            vec![
                Action {
                    id: "trigger".into(),
                    kind: ActionKind::Skill,
                    sp_cost: 0,
                    sp_gain: 0,
                    energy_cost: 0.0,
                    energy_gain: 0.0,
                    effects: vec![Effect::Request {
                        kind: RequestKind::FollowUp,
                        action: Some("fua".into()),
                        target: Target::SelfUnit,
                    }],
                },
                Action {
                    id: action_id.into(),
                    kind,
                    sp_cost: 0,
                    sp_gain: 0,
                    energy_cost: 0.0,
                    energy_gain: 0.0,
                    effects: vec![hit(attack_type)],
                },
            ]
        } else {
            vec![Action {
                id: action_id.into(),
                kind,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: if kind == ActionKind::Ultimate {
                    100.0
                } else {
                    0.0
                },
                energy_gain: 0.0,
                effects: vec![hit(attack_type)],
            }]
        };
        let s = setup_scene(
            hero,
            make_enemy(),
            if kind == ActionKind::FollowUp { 2 } else { 1 },
            extra_props,
        );
        let r = simulate(&s, 11).unwrap();
        let loss = 10_000.0 - state(&r, "enemy").hp;
        close(loss, expected_loss);
    }

    // AdditionalDamage during a Basic action must NOT receive BasicDamageBonus.
    let mut hero_add = unit("hero", 100.0);
    hero_add.actions = vec![Action {
        id: "basic_with_add".into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.0,
        energy_gain: 0.0,
        effects: vec![
            hit(AttackType::Direct),
            Effect::AdditionalDamage {
                from_context: false,
                scale: Scale::Attack,
                ratio: num(1.0),
                flat: num(0.0),
                element: DamageElement::Fixed {
                    element: Element::Physical,
                },
                attack_type: AttackType::Pursued,
                can_crit: false,
                target: Target::AbilityTarget,
                counts_as_hit: false,
            },
        ],
    }];
    let r_add = simulate(&setup_scene(hero_add, make_enemy(), 1, vec![]), 11).unwrap();
    close(
        10_000.0 - state(&r_add, "enemy").hp,
        dmg(0.5, 0.0) + dmg(0.0, 0.0),
    );

    // LinkedAttackInstance direct hit during a Basic action DOES receive BasicDamageBonus
    // when the linked partner holds the modifier.
    let mut hero_link = unit("hero", 100.0);
    hero_link.actions = vec![Action {
        id: "basic_linked".into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.0,
        energy_gain: 0.0,
        effects: vec![
            Effect::SummonMemosprite {
                id: "hero/pet".into(),
            },
            Effect::AttackInstance {
                effects: vec![hit(AttackType::Direct)],
            },
            Effect::LinkedAttackInstance {
                memosprite: "hero/pet".into(),
                effects: vec![hit(AttackType::Direct)],
            },
        ],
    }];
    let mut s_link = setup_scene(hero_link, make_enemy(), 1, vec![]);
    let mut pet = unit("hero/pet", 50.0);
    pet.stats.level = 80;
    pet.stats.attack = 100.0;
    pet.stats.crit_rate = 0.0;
    pet.actions = vec![idle()];
    s_link.mechanics.memosprites.push(Memosprite {
        owner: "hero".into(),
        unit: pet,
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s_link.mechanics.element_profiles.insert(
        "hero/pet".into(),
        ElementProfile {
            damage_bonus: [(Element::Physical, 0.0)].into_iter().collect(),
            resistance: Default::default(),
        },
    );
    s_link.mechanics.triggers.push(Trigger {
        owner: "hero".into(),
        event: BattleEvent::MemospriteEnter,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::AddModifier {
            id: "scoped".into(),
            target: Target::EventTarget,
            stacks: num(1.0),
        }],
    });
    let r_link = simulate(&s_link, 11).unwrap();
    close(
        10_000.0 - state(&r_link, "enemy").hp,
        dmg(0.5, 0.0) + dmg(0.5, 0.0),
    );
}

#[test]
fn single_ally_target_condition_distinguishes_single_from_aoe_splash_and_enemy() {
    let mut hero = unit("hero", 100.0);
    let skill = |id: &str, effects: Vec<Effect>| Action {
        id: id.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.0,
        energy_gain: 0.0,
        effects,
    };
    hero.actions = vec![
        skill(
            "single",
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.0,
                flat: 1.0,
                target: Target::AbilityTarget,
            }],
        ),
        skill(
            "aoe",
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.0,
                flat: 1.0,
                target: Target::AllAllies,
            }],
        ),
        skill(
            "splash",
            vec![
                Effect::Heal {
                    scale: Scale::MaxHp,
                    ratio: 0.0,
                    flat: 1.0,
                    target: Target::AbilityTarget,
                },
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::AbilitySplash,
                        ..TargetSelection::new(TargetSide::Friendly)
                    },
                    effects: vec![Effect::Heal {
                        scale: Scale::MaxHp,
                        ratio: 0.0,
                        flat: 1.0,
                        target: Target::ContextTarget,
                    }],
                },
            ],
        ),
        skill(
            "row_unselectable",
            vec![Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::RowIncludingUnselectable(BattleRow::Front),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Heal {
                    scale: Scale::MaxHp,
                    ratio: 0.0,
                    flat: 1.0,
                    target: Target::ContextTarget,
                }],
            }],
        ),
        skill(
            "chance_all",
            vec![Effect::Chance {
                chance: Chance::Base(1.0),
                target: Target::AllAllies,
                effects: vec![Effect::Heal {
                    scale: Scale::MaxHp,
                    ratio: 0.0,
                    flat: 1.0,
                    target: Target::ContextTarget,
                }],
            }],
        ),
        skill(
            "segment_aoe",
            vec![Effect::AttackSegment {
                effects: vec![Effect::Heal {
                    scale: Scale::MaxHp,
                    ratio: 0.0,
                    flat: 1.0,
                    target: Target::AllAllies,
                }],
            }],
        ),
        skill("attack", vec![damage(1.0, Target::AbilityTarget)]),
    ];

    let ally = unit("ally", 1.0);
    let mut s = scenario(vec![hero, ally], vec![vec![unit("enemy", 1.0)]]);
    s.max_actions = 1;
    s.mechanics.triggers.push(Trigger {
        owner: "hero".into(),
        event: BattleEvent::ActionEnd,
        subject: Some("hero".into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Conditional {
            condition: Condition::SingleAllyTarget,
            then_effects: vec![Effect::SetDynamicValue {
                key: "single_hits".into(),
                value: num(1.0),
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        }],
    });

    for (action_id, expected) in [
        ("single", 1.0),
        ("aoe", 0.0),
        ("splash", 0.0),
        ("row_unselectable", 0.0),
        ("chance_all", 0.0),
        ("segment_aoe", 0.0),
        ("attack", 0.0),
    ] {
        let mut case = s.clone();
        case.allies[0].actions.retain(|a| a.id == action_id);
        if action_id != "attack" {
            case.mechanics
                .ally_target_actions
                .insert("hero".into(), [action_id.into()].into_iter().collect());
        }
        let r = simulate(&case, 5).unwrap();
        let actual = state(&r, "hero")
            .dynamic_values
            .get("single_hits")
            .copied()
            .unwrap_or(0.0);
        assert_eq!(actual, expected, "action {action_id}");
    }
}
