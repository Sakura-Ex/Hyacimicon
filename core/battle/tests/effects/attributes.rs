//! 用可手算的效果组合验证属性读写，不依赖具体角色配置。
mod dynamic_speed;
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
    apply_to(s, id, property, value, Target::SelfUnit)
}
fn apply_to(s: &mut Scenario, id: &str, property: Property, value: E, target: Target) -> Effect {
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
        target,
        stacks: num(1.0),
    }
}
fn setup() -> Scenario {
    let mut hero = unit(UnitId(0), 100.0);
    hero.initial_hp = 100.0;
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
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
fn group_buffs_keep_every_target_and_property_across_inline_limits() {
    for size in [8, 9] {
        let allies = (0..size).map(|i| unit(UnitId(i), 100.)).collect();
        let mut s = scenario(allies, vec![vec![unit(UnitId(size), 1.)]]);
        s.max_actions = 1;
        let mut opening = vec![];
        for (name, bonus) in [("speed", 1.), ("both", 2.)] {
            let mut changes = vec![PropertyChange {
                property: Property::Bonus(Speed),
                value: num(bonus),
            }];
            if name == "both" {
                changes.push(PropertyChange {
                    property: Property::DamageReduction,
                    value: num(0.25),
                });
            }
            s.mechanics.modifier_definitions.insert(
                name.into(),
                ModifierDefinition {
                    stack_mode: StackMode::AddBySource,
                    max_stacks: 1,
                    lifetime: None,
                    properties: changes,
                },
            );
            opening.push(Effect::AddModifier {
                id: name.into(),
                target: Target::AllAllies,
                stacks: num(1.),
            });
        }
        s.mechanics
            .register_trigger(Trigger::new(UnitId(0), BattleEvent::BattleStart, opening));
        let result = simulate(&s, 19).unwrap();
        assert_eq!(result.units.len(), size + 1);
        for ally in &result.units[..size] {
            assert_eq!(ally.modifiers.len(), 2);
            close(ally.speed, 103.);
            close(ally.damage_reduction, 0.25);
        }
        assert!(result.units[size].modifiers.is_empty());
    }
}

#[test]
fn a_mixed_status_keeps_live_conversions_in_step_with_stacks_and_removal() {
    let mut s = setup();
    let base = apply(&mut s, "base", Property::Bonus(BreakEffect), num(0.10));
    let mixed = apply(&mut s, "mixed", Property::Bonus(BreakEffect), num(0.15));
    s.mechanics
        .modifier_definitions
        .get_mut("mixed")
        .unwrap()
        .properties
        .extend([
            PropertyChange {
                property: Property::conversion(HealingBonus),
                value: E::attribute(BreakEffect),
            },
            PropertyChange {
                property: Property::DamageBonus,
                value: num(0.2),
            },
        ]);
    let hit = damage(100., Target::AbilityTarget);
    s.allies[0].actions = vec![action(
        "test",
        vec![
            base,
            mixed.clone(),
            hit.clone(),
            heal(),
            mixed,
            hit.clone(),
            heal(),
            Effect::RemoveModifier {
                id: "mixed".into(),
                target: Target::SelfUnit,
                from_any_source: true,
            },
            hit,
            heal(),
        ],
    )];
    let result = simulate(&s, 7).unwrap();
    // 每层治疗加成取当前击破特攻。一层时为 25%，两层时为 2 × 40%，移除后归零。
    close(state(&result, UnitId(0)).hp, 100. + 125. + 180. + 100.);
    close(state(&result, UnitId(1)).hp, 1000. - 120. - 140. - 100.);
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
    close(state(&result, UnitId(0)).hp, 100.0 + 2.0 * 109.4);
    close(state(&result, UnitId(1)).hp, 1000.0 - 142.8 - 118.8);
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
        state(&simulate(&s, 7).unwrap(), UnitId(0)).hp,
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
        state(&simulate(&s, 7).unwrap(), UnitId(1)).hp,
        1000.0 - 154.4 - 164.8,
    );
}

#[test]
fn live_and_snapshot_read_the_applying_unit_at_different_times() {
    let mut s = setup();
    let mut ally = unit(UnitId(1), 90.0);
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
    crate::common::number_enemies(&mut s);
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
        state(&simulate(&s, 7).unwrap(), UnitId(2)).hp,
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
            owner: UnitId(0).into(),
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
            hook(BattleEvent::TurnEnd, Some(UnitId(1).into()), effect),
        ]);
        if prevent {
            s.mechanics.triggers.push(hook(
                BattleEvent::HpLost,
                Some(UnitId(0).into()),
                Effect::RestoreEventHp { fraction: 0.5 },
            ));
        }
        let r = simulate(&s, 42).unwrap();
        let hero = state(&r, UnitId(0));
        close(hero.hp, hp);
        let speed = 100. + hp * 0.1;
        close(hero.speed, speed);
        // 敌方行动前按 110 速走过的距离保留，之后用恢复生命后的速度。
        let at = 10000. / 150.;
        close(r.elapsed_av, at + (10000. - 110. * at) / speed);
    }
}

#[test]
fn hit_attack_bonus_follows_each_target_and_preserves_the_other_snapshot_terms() {
    let mut s = setup();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.mechanics.base_attack.insert(UnitId(0), 8.);
    let live = apply(&mut s, "live", Property::HitAttackAddedRatio, num(0.25));
    let regular = apply(&mut s, "regular", Property::AttackAddedRatio, num(0.5));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BeforeDamage,
        vec![live, regular],
    ));
    s.allies[0].actions = vec![action(
        "area",
        vec![
            Effect::Damage {
                scale: Scale::Attack,
                ratio: 2.,
                flat: 3.,
                hits: 1,
                can_crit: false,
                target: Target::AllEnemies,
            },
            Effect::Heal {
                scale: Scale::Attack,
                ratio: 1.,
                flat: 0.,
                target: Target::SelfUnit,
            },
        ],
    )];
    let result = simulate(&s, 7).unwrap();
    // 每个目标只新增 8 × 0.25 攻击。下一条效果从面板读到两类加成各两层。
    close(state(&result, UnitId(1)).hp, 1000. - 27.);
    close(state(&result, UnitId(2)).hp, 1000. - 31.);
    close(state(&result, UnitId(0)).hp, 100. + 22.);
}

#[test]
fn hit_attack_bonus_removes_the_old_layers_before_evaluating_the_hit() {
    use battle_core::elements::{DamageElement, Element, ElementProfile};
    let hit = |final_formula| Effect::FormulaDamage {
        nonlethal: false,
        scale: Scale::Attack,
        ratio: num(1.5),
        flat: num(2.),
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Direct,
        final_formula,
        can_crit: false,
        target: Target::AllEnemies,
    };
    for effect in [
        hit(FinalFormulaType::ByBaseDamage),
        hit(FinalFormulaType::ByPureDamage),
        hit(FinalFormulaType::Default),
        Effect::DynamicDamage {
            scale: Scale::Attack,
            ratio: num(1.5),
            flat: num(2.),
            hits: 1,
            can_crit: false,
            target: Target::AllEnemies,
        },
    ] {
        let mut s = setup();
        s.mechanics.base_attack.insert(UnitId(0), 8.);
        for id in [UnitId(0), UnitId(1)] {
            s.mechanics.element_profiles.insert(
                id,
                ElementProfile {
                    damage_bonus: [(Element::Ice, 0.)].into(),
                    resistance: [(Element::Ice, 0.)].into(),
                },
            );
        }
        let bonus = apply(&mut s, "status", Property::HitAttackAddedRatio, num(0.25));
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BeforeDamage,
            vec![
                Effect::RevokeModifier {
                    id: "status".into(),
                },
                bonus.clone(),
            ],
        ));
        s.allies[0].actions = vec![action("hit", vec![bonus.clone(), bonus, effect])];
        let result = simulate(&s, 7).unwrap();
        close(state(&result, UnitId(1)).hp, 1000. - 20.);
    }
}

#[test]
fn tracked_peak_retains_an_intra_action_gain_after_removal_and_reregistration() {
    use battle_core::expression::FieldValue;
    let mut s = setup();
    let track = Effect::TrackAttributePeak { stat: Attack };
    let gain = apply(&mut s, "increase", Property::Bonus(Attack), num(7.));
    let remove = Effect::RevokeModifier {
        id: "increase".into(),
    };
    let read = Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: num(0.),
        flat: E::Field {
            field: FieldValue::AttributePeak(Attack),
        },
        hits: 1,
        can_crit: false,
        target: Target::AllEnemies,
    };
    s.allies[0].actions = vec![action("probe", vec![read.clone()])];
    assert!(simulate(&s, 7)
        .unwrap_err()
        .contains("attribute peak not tracked"));
    s.allies[0].actions = vec![action(
        "probe",
        vec![
            track.clone(),
            read.clone(),
            Effect::Repeat {
                count: num(1.),
                effects: vec![gain, remove],
            },
            track,
            read,
        ],
    )];
    let result = simulate(&s, 7).unwrap();
    close(state(&result, UnitId(1)).hp, 1000. - 10. - 17.);
}
