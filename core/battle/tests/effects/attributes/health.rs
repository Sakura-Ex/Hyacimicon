//! 动态上限、可回复上限和损血记录共用同一个单位实例。
mod settlement;
mod shields;
mod variables;
use super::*;

fn save(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
fn pay(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 0.0,
        target: Target::SelfUnit,
    }
}
fn fill() -> Effect {
    Effect::DynamicHeal {
        amount: E::MaxHp,
        target: Target::SelfUnit,
    }
}

#[test]
fn removing_one_source_refreshes_health_and_speed_before_the_next_effect() {
    let mut s = setup();
    s.max_actions = 2;
    let own = apply(&mut s, "boost", Property::MaxHpFlat, num(100.0));
    s.mechanics
        .modifier_definitions
        .get_mut("boost")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::Bonus(Speed),
            value: num(25.0),
        });
    let mut support = unit(UnitId(1), 200.0);
    support.actions = vec![action(
        "share",
        vec![Effect::AddModifier {
            id: "boost".into(),
            stacks: num(1.0),
            target: Target::AllAllies,
        }],
    )];
    s.allies.push(support);
    crate::common::number_enemies(&mut s);
    let remove = |from_any_source| Effect::RemoveModifier {
        id: "boost".into(),
        from_any_source,
        target: Target::SelfUnit,
    };
    s.allies[0].actions = vec![action(
        "measure",
        vec![
            own,
            save("both_hp", E::MaxHp),
            save("both_speed", E::attribute(Speed)),
            remove(false),
            save("shared_hp", E::MaxHp),
            save("shared_speed", E::attribute(Speed)),
            remove(true),
            save("base_hp", E::MaxHp),
            save("base_speed", E::attribute(Speed)),
        ],
    )];
    let result = simulate(&s, 42).unwrap();
    // 先以 100 速度走 50 AV，剩余 5000 距离以 125 速度走完。
    close(result.elapsed_av, 90.0);
    let values = &state(&result, UnitId(0)).dynamic_values;
    close(values[&"both_hp".into()], 1200.0);
    close(values[&"both_speed".into()], 150.0);
    close(values[&"shared_hp".into()], 1100.0);
    close(values[&"shared_speed".into()], 125.0);
    close(values[&"base_hp".into()], 1000.0);
    close(values[&"base_speed".into()], 100.0);
    close(state(&result, UnitId(1)).max_hp, 1100.0);
}

#[test]
fn stacked_limits_refresh_on_removal_and_expiry_without_fabricating_loss() {
    let mut s = setup();
    let bonus = apply(&mut s, "flat", Property::MaxHpFlat, num(100.0));
    let ratio = apply(&mut s, "ratio", Property::MaxHpRatio, num(0.5));
    let cap = apply(&mut s, "cap", Property::RecoverableHpReduction, num(0.3));
    s.mechanics
        .modifier_definitions
        .get_mut("ratio")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::ActionEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.allies[0].actions = vec![action(
        "change",
        vec![
            bonus.clone(),
            bonus,
            ratio,
            cap,
            fill(),
            save("max", E::MaxHp),
            save("cap", E::RecoverableHpCap),
            pay(0.1),
            save("paid", E::AccumulatedHpLoss),
            Effect::RemoveModifier {
                id: "flat".into(),
                from_any_source: true,
                target: Target::SelfUnit,
            },
            save("removed", E::MaxHp),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, UnitId(0));
    close(b.dynamic_values[&"max".into()], 1700.0);
    close(b.dynamic_values[&"cap".into()], 1400.0);
    close(b.dynamic_values[&"paid".into()], 170.0);
    close(b.dynamic_values[&"removed".into()], 1500.0);
    close(b.max_hp, 1000.0);
    close(b.recoverable_hp_cap, 700.0);
    close(b.hp, 700.0);
    close(b.accumulated_hp_loss, 170.0);
}

fn speed_threshold(s: &mut Scenario, target: Target) -> Effect {
    apply_to(
        s,
        "fast",
        Property::MaxHpRatioAboveSpeed { threshold: 150 },
        num(0.5),
        target,
    )
}

#[test]
fn timer_and_point_capacity_settle_before_the_following_effect() {
    use battle_core::expression::FieldValue;
    for observe in [false, true] {
        let mut s = setup();
        let actor = UnitId(0);
        let timer = |remaining| Effect::SetTimer {
            key: "timer".into(),
            speed: 100.,
            remaining_av: num(remaining),
        };
        let cap = |amount| Effect::SkillPointCapacity {
            group: 1,
            amount: num(amount),
        };
        let speed = apply(
            &mut s,
            "pace",
            Property::conversion(Speed),
            E::Add {
                left: Box::new(E::Variable {
                    key: "timer".into(),
                }),
                right: Box::new(times(
                    E::Field {
                        field: FieldValue::SkillPointCap,
                    },
                    10.,
                )),
            },
        );
        let threshold = speed_threshold(&mut s, Target::SelfUnit);
        if observe {
            for effect in [timer(100.), cap(1.)] {
                s.mechanics.register_trigger(Trigger::new(
                    actor,
                    effect.on_end(),
                    vec![Effect::Energy {
                        amount: 0.,
                        target: Target::SelfUnit,
                    }],
                ));
            }
        }
        s.mechanics.register_trigger(Trigger::new(
            actor,
            BattleEvent::DynamicValueChanged,
            vec![Effect::Energy {
                amount: 10.,
                target: Target::SelfUnit,
            }],
        ));
        s.allies[0].actions = vec![action(
            "measure",
            vec![
                save("timer", num(0.)),
                speed,
                threshold,
                timer(100.),
                save("set", E::MaxHp),
                timer(0.),
                save("cancel", E::MaxHp),
                cap(1.),
                save("raised", E::MaxHp),
                cap(0.),
                save("lowered", E::MaxHp),
            ],
        )];
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, actor);
        let read = |key: &str| u.dynamic_values[&key.into()];
        assert_eq!((read("set"), read("cancel")), (1500., 1000.));
        assert_eq!((read("raised"), read("lowered")), (1500., 1000.));
        assert_eq!((u.speed, u.max_hp, u.energy), (150., 1000., 0.));
    }
}

#[test]
fn timer_rate_and_simultaneous_ticks_preserve_the_final_panel() {
    let mut s = setup();
    let actor = UnitId(0);
    let timer = |key: &str, remaining| Effect::SetTimer {
        key: key.into(),
        speed: 100.,
        remaining_av: num(remaining),
    };
    let read = |key: &str| E::Variable { key: key.into() };
    // 两条计时槽之差恒为 60。单独先扣第一条会造成虚假的门槛跌落和截血。
    let speed = apply(
        &mut s,
        "pace",
        Property::conversion(Speed),
        E::Subtract {
            left: Box::new(read("a")),
            right: Box::new(read("b")),
        },
    );
    let threshold = speed_threshold(&mut s, Target::SelfUnit);
    s.mechanics.register_trigger(Trigger::new(
        actor,
        BattleEvent::BattleStart,
        vec![
            timer("a", 40.),
            timer("b", 20.),
            speed,
            threshold,
            save("slow", E::MaxHp),
            Effect::SetTimerSpeed {
                key: "a".into(),
                speed: num(50.),
            },
            save("fast", E::MaxHp),
            fill(),
        ],
    ));
    s.mechanics.register_trigger(Trigger::new(
        actor,
        BattleEvent::TimerExpired,
        vec![
            save("at_expiry", E::MaxHp),
            save(
                "kept",
                E::TargetHealth {
                    target: Target::SelfUnit,
                    field: battle_core::expression::TargetHealthField::Hp,
                },
            ),
        ],
    ));
    let r = simulate(&s, 1).unwrap();
    let values = &state(&r, actor).dynamic_values;
    assert_eq!(values[&"slow".into()], 1000.);
    assert_eq!(values[&"fast".into()], 1500.);
    assert_eq!(values[&"at_expiry".into()], 1500.);
    assert_eq!(values[&"kept".into()], 1500.);
}

fn bonus_with_refund(s: &mut Scenario, target: Target) -> Effect {
    let bonus = apply_to(s, "hp", Property::MaxHpFlat, num(500.), target);
    s.mechanics
        .modifier_definitions
        .get_mut("hp")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::LimitedHealingOnHit {
                hits: 1,
                full_hp_energy: 5,
            },
            value: num(1.),
        });
    bonus
}

#[test]
fn simultaneous_expiry_uses_the_final_speed_for_health_and_refunds() {
    let hero = UnitId(0);
    for extra in [false, true] {
        for reverse in [false, true] {
            let mut s = setup();
            s.allies[0].stats.speed = 200.;
            if extra {
                s.mechanics.turn_ticks_on_actor.insert(hero);
            }
            let slow = apply(&mut s, "slow", Property::Bonus(Speed), num(-100.));
            let hp = bonus_with_refund(&mut s, Target::SelfUnit);
            for id in ["slow", "hp"] {
                let event = if extra && id == "hp" {
                    BattleEvent::TurnEnd
                } else {
                    BattleEvent::ActionEnd
                };
                s.mechanics
                    .modifier_definitions
                    .get_mut(id)
                    .unwrap()
                    .lifetime = Some(Lifetime {
                    event,
                    unit: TickUnit::Owner,
                    ticks: 1,
                });
            }
            let mut effects = vec![slow, hp];
            if reverse {
                effects.reverse();
            }
            effects.extend([
                speed_threshold(&mut s, Target::SelfUnit),
                fill(),
                save("before", E::MaxHp),
            ]);
            s.allies[0].actions = vec![action("expire", effects)];
            let r = simulate(&s, 1).unwrap();
            let u = state(&r, hero);
            // 失去固定 500 点的同时重新达到速度门槛。两项上限互相抵消。
            close(u.dynamic_values[&"before".into()], 1500.);
            assert_eq!(u.modifiers.len(), 1);
            assert_eq!(
                (u.speed, u.max_hp, u.hp, u.energy),
                (200., 1500., 1500., 5.)
            );
        }
    }
}

#[test]
fn extension_updates_live_speed_before_refresh_and_keeps_a_nested_write() {
    let mut s = setup();
    let target = Target::SelfUnit;
    let haste = ModifierVariable {
        id: "pace".into(),
        key: "haste".into(),
        source: target,
        holder: target,
    };
    s.mechanics.modifier_definitions.insert(
        haste.id.clone(),
        ModifierDefinition {
            stack_mode: StackMode::ExtendBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                unit: TickUnit::Owner,
                event: BattleEvent::TurnEnd,
                ticks: 3,
            }),
            properties: vec![PropertyChange {
                property: Property::conversion(Speed),
                value: haste.read(),
            }],
        },
    );
    let set = |value| Effect::ApplyModifier {
        id: haste.id.clone(),
        target,
        stacks: num(1.),
        options: Box::new(ModifierOptions {
            variables: vec![(haste.key.clone(), num(value))],
            ..Default::default()
        }),
    };
    let threshold = speed_threshold(&mut s, target);
    // 首次施加为 3，首次续期为 4。达到动作上限时尚未推进回合结束时钟。
    for (nested, ticks) in [
        (set(50.), 5),
        (haste.set(num(50.)), 4),
        (haste.set_if_defined(num(50.)), 4),
    ] {
        let mut s = s.clone();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            ModifierKey::new("pace").on_refresh(),
            vec![save("refreshed", E::MaxHp), fill(), nested],
        ));
        s.allies[0].actions = vec![action(
            "extend",
            vec![threshold.clone(), set(0.), set(100.)],
        )];
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, UnitId(0));
        // 三种嵌套写入都使速度从 200 降到 150。只有续期额外加一次寿命。
        assert_eq!(u.dynamic_values[&"refreshed".into()], 1500.);
        assert_eq!((u.speed, u.max_hp, u.hp), (150., 1000., 1000.));
        let pace = u.modifiers.iter().find(|m| m.id == "pace").unwrap();
        assert_eq!(pace.remaining_ticks, Some(ticks));
    }
}

#[test]
fn expiry_refund_updates_speed_and_health_before_the_first_notification() {
    let target = Target::SelfUnit;
    for event in [
        None,
        Some(BattleEvent::EnergyChanged),
        Some(BattleEvent::EnergyGained),
        Some(BattleEvent::ModifierRemoved),
    ] {
        let mut s = setup();
        let speed = apply(
            &mut s,
            "pace",
            Property::conversion(Speed),
            times(E::TargetEnergy { target }, 20.),
        );
        let threshold = speed_threshold(&mut s, target);
        let bonus = bonus_with_refund(&mut s, target);
        let mark = s.mechanics.modifier_definitions.get_mut("hp").unwrap();
        mark.lifetime = Some(Lifetime {
            unit: TickUnit::Owner,
            event: BattleEvent::ActionEnd,
            ticks: 1,
        });
        if let Some(event) = event {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(0),
                event,
                vec![save("limit", E::MaxHp)],
            ));
        }
        s.allies[0].actions = vec![action("expire", vec![speed, threshold, bonus, fill()])];
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, UnitId(0));
        // 先按到期上限 1000 截断并取得回能资格。回能生效后上限提高，生命保持 1000。
        assert_eq!(
            (u.energy, u.speed, u.max_hp, u.hp),
            (5., 200., 1500., 1000.),
            "{event:?}"
        );
        if event.is_some() {
            assert_eq!(u.dynamic_values[&"limit".into()], 1500., "{event:?}");
        }
    }
}

#[test]
fn paying_energy_updates_live_speed_before_the_action_opens() {
    let actor = UnitId(0);
    for event in [
        None,
        Some(BattleEvent::ActionStart),
        Some(BattleEvent::EnergySpent),
    ] {
        let mut s = setup();
        let target = Target::SelfUnit;
        s.allies[0].initial_energy = 5.;
        let speed = apply(
            &mut s,
            "pace",
            Property::conversion(Speed),
            times(E::TargetEnergy { target }, 20.),
        );
        let threshold = speed_threshold(&mut s, target);
        s.mechanics.register_trigger(Trigger::new(
            actor,
            BattleEvent::BattleStart,
            vec![speed, threshold, fill(), save("before", E::MaxHp)],
        ));
        if let Some(event) = event {
            s.mechanics
                .register_trigger(Trigger::new(actor, event, vec![save("paid", E::MaxHp)]));
        }
        let mut cast = action("spend", vec![save("during", E::MaxHp)]);
        cast.energy_cost = 5.;
        s.allies[0].actions = vec![cast];
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, actor);
        assert_eq!(u.dynamic_values[&"before".into()], 1500.);
        if event.is_some() {
            assert_eq!(u.dynamic_values[&"paid".into()], 1000., "{event:?}");
        }
        assert_eq!(u.dynamic_values[&"during".into()], 1000., "{event:?}");
        assert_eq!(
            (u.energy, u.speed, u.hp, u.max_hp),
            (0., 100., 1000., 1000.)
        );
    }
}

#[test]
fn team_health_conversion_uses_the_unconverted_sum_once_before_the_multiplier() {
    let hero = UnitId(0);
    let mut s = setup();
    let boost = apply(&mut s, "boost", Property::MaxHpMultiplier, num(0.5));
    let team = apply(&mut s, "team", Property::TeamMaxHpConversion, num(0.2));
    let wound = apply(&mut s, "wound", Property::RecoverableHpReduction, num(0.1));
    s.allies[0].actions = vec![action(
        "convert",
        vec![
            boost,
            team,
            fill(),
            save("start", E::MaxHp),
            wound,
            save("end", E::MaxHp),
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, hero);
    // 未转化上限 1500，转化 300，最终上限 (1000 + 300) × 1.5。
    close(u.dynamic_values[&"start".into()], 1950.);
    close(u.dynamic_values[&"end".into()], 1950.);
    assert_eq!((u.max_hp, u.hp), (1950., 1850.));
}

fn live_speed_expiry(
    reverse: bool,
    hp_offset: f64,
    speed_offset: f64,
    temporary_speed: f64,
) -> Scenario {
    let mut s = setup();
    s.allies[0].stats.speed = 200.;
    s.waves[0][0].stats.speed = 100.;
    let target = Target::AllEnemies;
    let penalty = apply(&mut s, "penalty", Property::MaxHpFlat, num(-500.));
    let buff = bonus_with_refund(&mut s, target);
    if temporary_speed != 0. {
        s.mechanics
            .modifier_definitions
            .get_mut("hp")
            .unwrap()
            .properties
            .push(PropertyChange {
                property: Property::Bonus(Speed),
                value: num(temporary_speed),
            });
    }
    let clock = Lifetime {
        event: BattleEvent::ActionEnd,
        unit: TickUnit::Source,
        ticks: 1,
    };
    for id in ["penalty", "hp"] {
        s.mechanics
            .modifier_definitions
            .get_mut(id)
            .unwrap()
            .lifetime = Some(clock.clone());
    }
    let mut effects = vec![penalty, buff];
    if reverse {
        effects.reverse();
    }
    effects.extend([
        apply_to(
            &mut s,
            "speed",
            Property::conversion(Speed),
            times(E::MaxHp, 0.1),
            target,
        ),
        speed_threshold(&mut s, target),
    ]);
    for (id, property, offset) in [
        ("hp_offset", Property::MaxHpFlat, hp_offset),
        ("speed_offset", Property::Bonus(Speed), speed_offset),
    ] {
        if offset != 0. {
            effects.push(apply_to(&mut s, id, property, num(offset), target));
        }
    }
    effects.push(Effect::SetHpFraction {
        target,
        fraction: 1.,
    });
    s.allies[0].actions = vec![action("expire", effects)];
    s
}

#[test]
fn source_and_recipient_expire_before_a_live_speed_conversion_caps_health() {
    // 来源上限从 500 回到 1000，持有者的实时速度加成从 50 升到 100。
    // 后两组分别需要这次加成补齐速度、跨过生命门槛，才能消除临时的零值。
    for (hp_offset, speed_offset, temporary_speed, speed, hp) in [
        (0., 0., 0., 200., 1500.),
        (0., -150., 50., 50., 1000.),
        (-1000., 0., 0., 200., 500.),
    ] {
        for reverse in [false, true] {
            let s = live_speed_expiry(reverse, hp_offset, speed_offset, temporary_speed);
            let r = simulate(&s, 1).unwrap();
            let u = state(&r, UnitId(1));
            close(state(&r, UnitId(0)).max_hp, 1000.);
            assert_eq!((u.speed, u.max_hp, u.hp, u.energy), (speed, hp, hp, 5.));
        }
    }
}

#[test]
fn live_speed_expiry_rejects_zero_final_speed_or_health_limit() {
    let slow = live_speed_expiry(false, 0., -200., 100.);
    let error = simulate(&slow, 1).unwrap_err();
    assert!(error.contains("requires positive speed"), "{error}");

    // 速度恰为 150，未超过门槛。失去 500 点临时上限后，最终上限为零。
    let frail = live_speed_expiry(false, -1000., -50., 0.);
    let error = simulate(&frail, 1).unwrap_err();
    assert!(error.contains("nonpositive modified max HP"), "{error}");
}

#[test]
fn cyclic_speed_and_health_thresholds_report_the_dependency() {
    let mut s = setup();
    let speed = apply(
        &mut s,
        "speed",
        Property::conversion(Speed),
        times(E::MaxHp, 0.1),
    );
    let cap = apply(
        &mut s,
        "cap",
        Property::MaxHpRatioAboveSpeed { threshold: 175 },
        num(-0.5),
    );
    // 满上限时速度 200，降至一半后速度 150，门槛条件反复切换。
    s.allies[0].actions = vec![action("cycle", vec![speed, cap])];
    let error = simulate(&s, 1).unwrap_err();
    assert!(
        error.contains("cyclic conversion between speed and max HP"),
        "{error}"
    );
}

#[test]
fn delay_uses_the_same_final_health_as_simultaneous_expiry() {
    let hero = UnitId(0);
    for reverse in [false, true] {
        for observe in [false, true] {
            let mut s = setup();
            s.allies[0].stats.speed = 200.;
            let slow = apply(&mut s, "slow", Property::Bonus(Speed), num(-100.));
            let hp = bonus_with_refund(&mut s, Target::SelfUnit);
            for id in ["slow", "hp"] {
                s.mechanics
                    .modifier_definitions
                    .get_mut(id)
                    .unwrap()
                    .properties
                    .push(PropertyChange {
                        property: Property::RemoveOnDelay,
                        value: num(1.),
                    });
            }
            let mut effects = vec![slow, hp];
            if reverse {
                effects.reverse();
            }
            effects.extend([
                speed_threshold(&mut s, Target::SelfUnit),
                fill(),
                Effect::SetActionDistance {
                    target: Target::SelfUnit,
                    fraction: num(1.5),
                },
            ]);
            s.mechanics
                .register_trigger(Trigger::new(hero, BattleEvent::BattleStart, effects));
            if observe {
                s.mechanics.register_trigger(Trigger::new(
                    hero,
                    BattleEvent::ModifierRemoved,
                    vec![Effect::Energy {
                        target: Target::AllEnemies,
                        amount: 1.,
                    }],
                ));
            }
            let r = simulate(&s, 1).unwrap();
            close(state(&r, UnitId(1)).energy, if observe { 2. } else { 0. });
            let u = state(&r, hero);
            assert_eq!(
                (u.speed, u.max_hp, u.hp, u.energy),
                (200., 1500., 1500., 5.)
            );
            close(r.elapsed_av, 75.);
        }
    }
}

#[test]
fn group_replacement_uses_the_new_speed_before_capping_the_recipient() {
    let mut s = setup();
    s.allies[0].stats.speed = 200.;
    let slow = apply(&mut s, "slow", Property::Bonus(Speed), num(-100.));
    let old = bonus_with_refund(&mut s, Target::SelfUnit);
    let new = apply(&mut s, "new", Property::Bonus(Speed), num(100.));
    for id in ["hp", "new"] {
        s.mechanics
            .modifier_definitions
            .get_mut(id)
            .unwrap()
            .stack_mode = StackMode::ReplaceGroup(1);
    }
    let fast = speed_threshold(&mut s, Target::SelfUnit);
    s.allies[0].actions = vec![action("switch", vec![slow, fast, old, fill(), new])];
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(0));
    assert_eq!(
        (u.speed, u.max_hp, u.hp, u.energy),
        (200., 1500., 1500., 5.)
    );
}

fn capped_health() -> Scenario {
    let mut s = setup();
    s.allies[0].initial_hp = 1000.0;
    let wound = apply(&mut s, "wound", Property::MaxHpRatio, num(-0.6));
    let cap = apply(&mut s, "cap", Property::RecoverableHpReduction, num(0.3));
    s.allies[0].actions = vec![action(
        "change",
        vec![wound, cap, pay(0.1), fill(), pay(1.0)],
    )];
    s
}

#[test]
fn revival_respects_cap_while_costs_use_maximum() {
    let mut s = capped_health();
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 0.0,
    });
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, UnitId(0));
    close(b.max_hp, 400.0);
    close(b.recoverable_hp_cap, 100.0);
    close(b.hp, 100.0);
    close(b.accumulated_hp_loss, 140.);
}

#[test]
fn cumulative_loss_is_available_before_rescue_and_resets_explicitly() {
    let mut s = setup();
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        subject: Some(UnitId(0).into()),
        action: None,
        event: BattleEvent::HpLost,
        effects: vec![Effect::Conditional {
            condition: Condition::Compare {
                left: E::AccumulatedHpLoss,
                comparison: Comparison::Equal,
                right: num(100.0),
            },
            then_effects: vec![
                Effect::RestoreEventHp { fraction: 1.0 },
                save("during", E::AccumulatedHpLoss),
            ],
            else_effects: vec![],
        }],
        uses: 1,
        expires_on: None,
        duration: 0,
    });
    s.allies[0].actions = vec![action(
        "cost",
        vec![
            pay(1.0),
            pay(0.8),
            fill(),
            pay(0.6),
            save("sum", E::AccumulatedHpLoss),
            save(
                "limited",
                E::Minimum {
                    left: Box::new(E::AccumulatedHpLoss),
                    right: Box::new(times(E::MaxHp, 0.9)),
                },
            ),
            Effect::ResetHpLoss {
                target: Target::SelfUnit,
            },
            pay(0.1),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, UnitId(0));
    close(b.dynamic_values[&"during".into()], 100.0);
    close(b.dynamic_values[&"sum".into()], 1500.0);
    close(b.dynamic_values[&"limited".into()], 900.0);
    close(b.accumulated_hp_loss, 100.0);
    close(b.hp, 300.0);
}

#[test]
fn permanent_wound_uses_only_damage_that_passes_the_shield() {
    let mut s = setup();
    s.max_actions = 2;
    s.add_permanent_wound().unwrap();
    s.allies[0].actions = vec![action(
        "shield",
        vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 60.0,
            max_total: 60.0,
            duration_turns: 2,
            target: Target::SelfUnit,
        }],
    )];
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 80.0;
    enemy.actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.0,
            flat: 100.0,
            hits: 1,
            can_crit: false,
            target: Target::AllEnemies,
        }],
    )];
    let result = simulate(&s, 42).unwrap();
    let hero = state(&result, UnitId(0));
    close(hero.hp, 60.0);
    close(hero.accumulated_hp_loss, 40.0);
    close(hero.max_hp, 1000.0);
    close(hero.recoverable_hp_cap, 992.0);
}

#[test]
fn permanent_wound_counts_actual_loss_independently_of_reset_and_reaches_recorded_cap() {
    let mut s = setup();
    s.allies[0].stats.max_hp = 25299.0;
    s.allies[0].initial_hp = 25299.0;
    s.add_permanent_wound().unwrap();
    let lock = apply(&mut s, "lock", Property::RecoverableHpReduction, num(0.3));
    let mut effects = vec![
        pay(0.5),
        fill(),
        save("first", E::RecoverableHpCap),
        Effect::ResetHpLoss {
            target: Target::SelfUnit,
        },
        pay(0.5),
        fill(),
        save("second", E::RecoverableHpCap),
    ];
    for _ in 0..14 {
        effects.extend([pay(0.25), fill()]);
    }
    effects.extend([save("capped", E::RecoverableHpCap), lock, fill()]);
    s.allies[0].actions = vec![action("lose", effects)];
    let result = simulate(&s, 42).unwrap();
    let b = state(&result, UnitId(0));
    close(b.dynamic_values[&"first".into()], 25299.0 * 0.9);
    close(b.dynamic_values[&"second".into()], 25299.0 * 0.8);
    close(b.dynamic_values[&"capped".into()], 10119.6);
    close(b.max_hp, 25299.0);
    close(b.hp, 2529.9);
    close(b.recoverable_hp_cap, 2529.9);
}

#[test]
fn recorded_limits_leave_ten_percent_recoverable_and_scale_hits_from_panel_hp() {
    let mut s = setup();
    s.allies[0].stats.max_hp = 25299.0;
    s.allies[0].initial_hp = 25299.0;
    let wound = apply(&mut s, "wound", Property::RecoverableHpReduction, num(0.6));
    let lock = apply(&mut s, "lock", Property::RecoverableHpReduction, num(0.3));
    s.allies[0].actions = vec![action(
        "hit",
        vec![
            wound,
            lock,
            fill(),
            Effect::Damage {
                scale: Scale::MaxHp,
                ratio: 0.02,
                flat: 0.0,
                hits: 1,
                can_crit: false,
                target: Target::AllEnemies,
            },
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, UnitId(0));
    close(b.max_hp, 25299.0);
    close(b.recoverable_hp_cap, 2529.9);
    close(b.hp, 2529.9);
    close(b.accumulated_hp_loss, 0.0);
    close(state(&r, UnitId(1)).accumulated_hp_loss, 505.98);
}

#[test]
fn expiring_lock_lifts_the_ceiling_without_healing() {
    let mut s = setup();
    let lock = apply(&mut s, "lock", Property::RecoverableHpReduction, num(1.0));
    s.mechanics
        .modifier_definitions
        .get_mut("lock")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::ActionEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.allies[0].actions = vec![action("lock", vec![lock, fill()])];
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, UnitId(0));
    close(b.recoverable_hp_cap, 1000.0);
    close(b.hp, 1.0);
    close(b.accumulated_hp_loss, 0.0);
}

#[test]
fn invalid_maximum_and_negative_lock_are_rejected() {
    for (property, value) in [
        (Property::MaxHpRatio, -1.0),
        (Property::RecoverableHpReduction, -0.2),
    ] {
        let mut s = setup();
        let effect = apply(&mut s, "invalid", property, num(value));
        s.allies[0].actions = vec![action("change", vec![effect])];
        assert!(simulate(&s, 42).is_err());
    }
}
