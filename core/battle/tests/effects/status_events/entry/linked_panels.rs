//! 原件、独立副本和共享镜像换源时的速度、生命与回调顺序。
use super::*;
use battle_core::{
    mechanics::attributes::{Attribute, Read},
    modifiers::PropertyChange,
};

const SHARED: UnitId = UnitId(3);
const TUNING: &str = "cw/status/tuning";

fn mixed_speed_links(copy_first: bool, penalty: f64) -> Scenario {
    let mut s = shared_control_scene();
    s.allies[0].stats.attack = 20.;
    s.waves[0][0].stats.attack = 30.;
    let mark = s.mechanics.modifier_definitions.get_mut(CONTROL).unwrap();
    mark.stack_mode = StackMode::ReplaceGlobal;
    mark.properties = vec![
        PropertyChange {
            property: Property::Bonus(Attribute::Speed),
            value: Expression::attribute(Attribute::Attack),
        },
        PropertyChange {
            property: Property::MaxHpFlat,
            value: Expression::Constant { value: 200. },
        },
    ];
    s.mechanics.memosprite_status_links[0].mode = StatusLinkMode::Copy;
    let order = if copy_first {
        [SPRITE, SHARED]
    } else {
        [SHARED, SPRITE]
    };
    let opening = &mut s.mechanics.triggers[0].effects;
    *opening = vec![own_control(1.)];
    opening.extend(order.map(|id| Effect::SummonMemosprite { id }));

    let tune = timed_status(
        &mut s,
        "tuning",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let tuning = s.mechanics.modifier_definitions.get_mut(TUNING).unwrap();
    tuning.properties = [
        (Property::Bonus(Attribute::Speed), penalty),
        (Property::conversion(Attribute::Speed), 3.),
        (Property::MaxHpRatioAboveSpeed { threshold: 20 }, 0.5),
    ]
    .map(|(property, value)| PropertyChange {
        property,
        value: Expression::Constant { value },
    })
    .into();
    s.mechanics.register_trigger(Trigger {
        subject: Some(SHARED.into()),
        ..Trigger::new(
            SHARED,
            BattleEvent::MemospriteEnter,
            vec![
                tune,
                Effect::SetHpFraction {
                    target: Target::SelfUnit,
                    fraction: 1.,
                },
            ],
        )
    });
    s
}

fn on_copy_replaced(s: &mut Scenario, actor: UnitId, effects: Vec<Effect>) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        uses: 1,
        ..Trigger::new(actor, ModifierKey::new(CONTROL).on_remove(), effects)
    });
}

fn read_panel(key: &str, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target: Target::AllAllies,
        value,
    }
}

fn assert_control_source(result: &BattleResult, holder: UnitId, source: UnitId) {
    let sources: Vec<_> = state(result, holder)
        .modifiers
        .iter()
        .filter(|m| m.id == CONTROL)
        .map(|m| &m.source)
        .collect();
    assert_eq!(sources, [&EventId::Unit(source)]);
}

fn observe_and_fill(mut effects: Vec<Effect>) -> Vec<Effect> {
    let target = Target::SelfUnit;
    let stat = Attribute::Speed;
    effects.extend([
        read_panel("basic", Expression::attribute(stat)),
        read_panel(
            "total",
            Expression::Attribute {
                stat,
                read: Read::Total,
            },
        ),
        read_panel(
            "target_basic",
            Expression::TargetAttribute {
                target,
                stat,
                read: Read::Basic,
            },
        ),
        read_panel(
            "target_total",
            Expression::TargetAttribute {
                target,
                stat,
                read: Read::Total,
            },
        ),
        read_panel("limit", Expression::MaxHp),
        Effect::SetHpFraction {
            target,
            fraction: 1.,
        },
    ]);
    effects
}

fn assert_observed_panel(r: &BattleResult, basic: f64, total: f64, limit: f64) {
    let v = &state(r, SHARED).dynamic_values;
    assert_eq!(
        (v[&"basic".into()], v[&"total".into()], v[&"limit".into()]),
        (basic, total, limit)
    );
    assert_eq!(
        (v[&"target_basic".into()], v[&"target_total".into()]),
        (basic, total)
    );
}

fn boost_speed(s: &mut Scenario) -> Effect {
    let boost = timed_status(
        s,
        "boost",
        StatusKind::Buff,
        2,
        &[Property::Bonus(Attribute::Speed)],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let def = s
        .mechanics
        .modifier_definitions
        .get_mut("cw/status/boost")
        .unwrap();
    def.properties[0].value = Expression::Constant { value: 10. };
    boost
}

#[test]
fn a_later_copy_keeps_its_own_speed_and_health_until_replaced() {
    for direct in [false, true] {
        let mut s = mixed_speed_links(true, -15.);
        s.mechanics.memosprite_status_links[1].mode = StatusLinkMode::Copy;
        let boost = if direct {
            Effect::Speed {
                target: Target::SelfUnit,
                value: 20.,
            }
        } else {
            boost_speed(&mut s)
        };
        on_copy_replaced(&mut s, SHARED, observe_and_fill(vec![boost]));

        let r = simulate(&s, 1).unwrap();
        // 回调时仍有旧副本的 20 点加成，接收后改用新副本的 30 点。
        assert_observed_panel(&r, 25., 28., 1700.);
        let unit = state(&r, SHARED);
        assert_eq!((unit.speed, unit.hp, unit.max_hp), (38., 1700., 1700.));
        assert_control_source(&r, SHARED, ENEMY);
    }
}

#[test]
fn energy_gained_by_a_later_copy_updates_its_limit_before_the_first_listener() {
    let mut s = mixed_speed_links(true, -15.);
    s.mechanics.memosprite_status_links[1].mode = StatusLinkMode::Copy;
    let target = Target::SelfUnit;
    let tuning = s.mechanics.modifier_definitions.get_mut(TUNING).unwrap();
    tuning.properties[1].value = Expression::TargetEnergy { target };
    on_copy_replaced(
        &mut s,
        SHARED,
        vec![Effect::Energy {
            target,
            amount: 10.,
        }],
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(SHARED.into()),
        ..Trigger::new(SHARED, BattleEvent::EnergyChanged, observe_and_fill(vec![]))
    });

    let r = simulate(&s, 1).unwrap();
    assert_observed_panel(&r, 15., 25., 1700.);
    let unit = state(&r, SHARED);
    assert_eq!(
        (unit.energy, unit.speed, unit.hp, unit.max_hp),
        (10., 35., 1700., 1700.)
    );
}

#[test]
fn a_first_time_shared_recipient_can_cross_a_health_threshold_before_receiving() {
    let mut s = mixed_speed_links(true, 5.);
    // 第一只保留旧副本。第二只入场时主人已经撤销了原件。
    s.mechanics.triggers[0].effects.insert(
        2,
        Effect::RemoveModifier {
            id: CONTROL.into(),
            target: Target::SelfUnit,
            from_any_source: true,
        },
    );
    let boost = boost_speed(&mut s);
    on_copy_replaced(&mut s, SHARED, observe_and_fill(vec![boost]));

    let r = simulate(&s, 1).unwrap();
    assert_observed_panel(&r, 25., 28., 1500.);
    let unit = state(&r, SHARED);
    assert_eq!((unit.speed, unit.hp, unit.max_hp), (58., 1500., 1700.));
    assert_control_source(&r, SHARED, ENEMY);
}

#[test]
fn a_nested_copy_transfer_releases_an_unrelated_withdrawn_mirror() {
    const SECOND: &str = "cw/status/second";
    let mut s = mixed_speed_links(true, -5.);
    let second = timed_status(
        &mut s,
        "second",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut(SECOND)
        .unwrap()
        .stack_mode = StackMode::ReplaceGlobal;
    for id in [SPRITE, SHARED] {
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: id,
                modifier: SECOND.into(),
                direction: StatusLinkDirection::OwnerToSprite,
                mode: StatusLinkMode::Copy,
            });
    }
    s.mechanics.triggers[0].effects.insert(
        0,
        Effect::AddModifier {
            id: SECOND.into(),
            target: Target::SelfUnit,
            stacks: Expression::Constant { value: 1. },
        },
    );

    // 外层控制等待投射，内层只换独立副本。内层撤销外层原件时应立即结清共享面板。
    on_copy_replaced(&mut s, ENEMY, vec![second]);
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        ..Trigger::new(
            OWNER,
            ModifierKey::new(SECOND).on_remove(),
            vec![
                Effect::RemoveModifier {
                    id: CONTROL.into(),
                    target: Target::SelfUnit,
                    from_any_source: true,
                },
                read_panel("basic", Expression::attribute(Attribute::Speed)),
                read_panel("limit", Expression::MaxHp),
            ],
        )
    });
    let r = simulate(&s, 1).unwrap();
    let unit = state(&r, SHARED);
    assert_eq!(unit.dynamic_values[&"basic".into()], 5.);
    assert_eq!(unit.dynamic_values[&"limit".into()], 1000.);
    assert_eq!((unit.speed, unit.hp, unit.max_hp), (8., 1000., 1000.));
    assert!(unit.modifiers.iter().all(|m| m.id != CONTROL));
    assert!(unit
        .modifiers
        .iter()
        .any(|m| m.id == SECOND && m.source == ENEMY.into()));
}

fn set_own_speed(value: f64) -> Effect {
    Effect::Speed {
        target: Target::SelfUnit,
        value,
    }
}

#[test]
fn direct_speed_writes_reach_the_axis_after_the_shared_mirror_is_decided() {
    use battle_core::expression::FieldValue;
    for immune in [false, true] {
        let mut s = mixed_speed_links(true, -15.);
        let stat = Attribute::Speed;
        let mut effects = vec![
            Effect::TrackAttributePeak { stat },
            set_own_speed(80.),
            set_own_speed(40.),
            Effect::SetDynamicValue {
                key: "peak".into(),
                target: Target::SelfUnit,
                value: Expression::Field {
                    field: FieldValue::AttributePeak(stat),
                },
            },
        ];
        if immune {
            effects.push(
                timed_status(
                    &mut s,
                    "immunity",
                    StatusKind::Buff,
                    2,
                    &[Property::Immunity(StatusKind::Control)],
                    None,
                    Target::SelfUnit,
                )
                .unwrap(),
            );
        }
        on_copy_replaced(&mut s, SHARED, observe_and_fill(effects));
        after_enemy_control(
            &mut s,
            vec![read_panel("final_basic", Expression::attribute(stat))],
        );

        let r = simulate(&s, 1).unwrap();
        assert_observed_panel(&r, 15., 18., 1200.);
        let unit = state(&r, SHARED);
        assert_eq!(unit.dynamic_values[&"peak".into()], 18.);
        let basic = unit.dynamic_values[&"final_basic".into()];
        let panel = (basic, unit.speed, unit.hp, unit.max_hp);
        if immune {
            assert_eq!(panel, (25., 28., 1200., 1500.));
            assert!(unit.modifiers.iter().all(|m| m.id != CONTROL));
        } else {
            assert_eq!(panel, (55., 58., 1200., 1700.));
            assert_control_source(&r, SHARED, ENEMY);
        }
    }
}

#[test]
fn recalling_a_mirror_applies_its_deferred_speed_only_to_the_retired_instance() {
    let mut s = mixed_speed_links(true, -15.);
    // 仅共享生命加成。直接改速前没有需要更新的速度属性。
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .properties
        .remove(0);
    s.mechanics
        .modifier_definitions
        .get_mut(TUNING)
        .unwrap()
        .properties
        .clear();
    on_copy_replaced(&mut s, SHARED, observe_and_fill(vec![set_own_speed(40.)]));
    on_copy_replaced(
        &mut s,
        OWNER,
        vec![
            Effect::DismissMemosprite { id: SHARED },
            Effect::SummonMemosprite { id: SHARED },
        ],
    );
    let r = simulate(&s, 1).unwrap();
    assert_observed_panel(&r, 10., 10., 1200.);
    let old = state(&r, SHARED);
    assert_eq!((old.speed, old.hp, old.max_hp), (40., 0., 1000.));
    let new = state(&r, UnitId(4));
    assert_eq!((new.speed, new.hp, new.max_hp), (10., 1200., 1200.));
    assert_control_source(&r, UnitId(4), ENEMY);
}

#[test]
fn reverse_link_during_a_speed_write_keeps_local_and_incoming_modifiers_separate() {
    let mut s = mixed_speed_links(true, -15.);
    s.mechanics.memosprites[1].unit.stats.attack = 12.;
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: SHARED,
            modifier: CONTROL.into(),
            direction: StatusLinkDirection::SpriteToOwner,
            mode: StatusLinkMode::Shared,
        });
    on_copy_replaced(
        &mut s,
        SHARED,
        observe_and_fill(vec![set_own_speed(40.), own_control(1.)]),
    );
    let r = simulate(&s, 1).unwrap();
    assert_observed_panel(&r, 15., 18., 1200.);
    // 反向传递给主人 12 点速度。第一只副本只取得敌人给的 30 点。
    assert_eq!(state(&r, OWNER).speed, 52.);
    assert_eq!(state(&r, SPRITE).speed, 40.);
    let mirror = state(&r, SHARED);
    assert_eq!(
        (mirror.speed, mirror.hp, mirror.max_hp),
        (70., 1200., 1900.)
    );
}

#[test]
fn mixed_links_publish_only_settled_speed_and_health_in_either_order() {
    for copy_first in [true, false] {
        for observe in [false, true] {
            let mut s = mixed_speed_links(copy_first, -15.);
            if observe {
                on_copy_replaced(
                    &mut s,
                    OWNER,
                    vec![
                        read_panel("basic", Expression::attribute(Attribute::Speed)),
                        read_panel(
                            "total",
                            Expression::Attribute {
                                stat: Attribute::Speed,
                                read: Read::Total,
                            },
                        ),
                        read_panel("limit", Expression::MaxHp),
                    ],
                );
            }
            let r = simulate(&s, 1).unwrap();
            let mirror = state(&r, SHARED);
            // 撤旧件后暂为 10 - 15 + 3，换源完成后为 10 - 15 + 3 + 30。
            assert_eq!(
                (mirror.speed, mirror.hp, mirror.max_hp),
                (28., 1200., 1700.)
            );
            for id in [OWNER, SPRITE, SHARED] {
                assert_control_source(&r, id, ENEMY);
            }
            if observe {
                let values = &mirror.dynamic_values;
                let during = (
                    values[&"basic".into()],
                    values[&"total".into()],
                    values[&"limit".into()],
                );
                assert_eq!(
                    during,
                    if copy_first {
                        (15., 18., 1200.)
                    } else {
                        (25., 28., 1700.)
                    }
                );
            }
        }
    }
}

#[test]
fn pending_mirror_keeps_the_speed_inherited_before_the_owner_replacement() {
    let mut s = mixed_speed_links(true, -15.);
    s.mechanics.memosprite_inheritance.insert(
        SHARED,
        vec![MemospriteInheritance {
            stat: InheritedStat::Speed,
            mode: InheritanceMode::Dynamic,
            ratio: 0.5,
        }],
    );
    on_copy_replaced(
        &mut s,
        OWNER,
        vec![read_panel("basic", Expression::attribute(Attribute::Speed))],
    );
    let r = simulate(&s, 1).unwrap();
    let mirror = state(&r, SHARED);
    // 主人从 30 加速到 40。回调时仍用旧镜像和原继承值，接收后两项一起更新。
    assert_eq!(mirror.dynamic_values[&"basic".into()], 30.);
    assert_eq!(mirror.speed, 48.);
}

#[test]
fn nested_global_refresh_releases_the_panel_of_an_accepted_mirror() {
    let mut s = global_control_scene(OWNER);
    s.mechanics
        .modifier_definitions
        .get_mut(CONTROL)
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::Bonus(Attribute::Attack),
            value: Expression::Constant { value: 1. },
        });
    let recast = s.waves[0][0].actions[0].effects.clone();
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        uses: 1,
        ..Trigger::new(ENEMY, ModifierKey::new(GUARD).on_remove(), recast)
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        uses: 1,
        ..Trigger::new(
            SHARED,
            ModifierKey::new(GUARD).on_remove(),
            vec![
                read_panel("attack", Expression::attribute(Attribute::Attack)),
                read_panel("limit", Expression::MaxHp),
                Effect::SetHpFraction {
                    target: Target::SelfUnit,
                    fraction: 1.,
                },
            ],
        )
    });
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, SHARED);
    assert_control_source(&r, SHARED, ENEMY);
    assert_eq!(u.dynamic_values[&"attack".into()], 12.);
    assert_eq!(
        (u.dynamic_values[&"limit".into()], u.hp, u.max_hp),
        (1002., 1002., 1002.)
    );
}

#[test]
fn reentrant_receipt_switches_basic_and_total_speed_at_the_same_time_as_hp() {
    for reenter in [false, true] {
        let mut s = global_control_scene(OWNER);
        let base = s
            .mechanics
            .memosprites
            .iter()
            .find(|m| m.unit.id == SHARED)
            .unwrap()
            .unit
            .stats
            .speed;
        s.mechanics
            .modifier_definitions
            .get_mut(CONTROL)
            .unwrap()
            .properties
            .push(PropertyChange {
                property: Property::Bonus(Attribute::Speed),
                value: Expression::Constant { value: 1. },
            });
        if reenter {
            let recast = s.waves[0][0].actions[0].effects.clone();
            s.mechanics.register_trigger(Trigger {
                subject: Some(SPRITE.into()),
                uses: 1,
                ..Trigger::new(ENEMY, ModifierKey::new(GUARD).on_remove(), recast)
            });
        }
        s.mechanics.register_trigger(Trigger {
            subject: Some(SPRITE.into()),
            uses: 1,
            ..Trigger::new(
                SHARED,
                ModifierKey::new(GUARD).on_remove(),
                observe_and_fill(vec![]),
            )
        });
        let r = simulate(&s, 1).unwrap();
        let stacks = if reenter { 2. } else { 1. };
        assert_observed_panel(&r, base + stacks, base + stacks, 1000. + stacks);
        let u = state(&r, SHARED);
        assert_eq!(
            (u.speed, u.max_hp, u.hp),
            (base + 2., 1002., 1000. + stacks)
        );
        assert_control_source(&r, SHARED, ENEMY);
    }
}

#[test]
fn reapplying_the_original_from_a_copy_callback_supersedes_the_outer_transfer() {
    let mut s = mixed_speed_links(true, -15.);
    on_copy_replaced(&mut s, OWNER, vec![own_control(1.)]);
    let r = simulate(&s, 1).unwrap();
    let mirror = state(&r, SHARED);
    assert_eq!(
        (mirror.speed, mirror.hp, mirror.max_hp),
        (18., 1200., 1200.)
    );
    for id in [OWNER, SPRITE, SHARED] {
        assert_control_source(&r, id, OWNER);
    }
}

#[test]
fn withdrawing_the_original_in_a_copy_callback_settles_the_pending_mirror() {
    let mut s = mixed_speed_links(true, -5.);
    let tuning = s.mechanics.modifier_definitions.get_mut(TUNING).unwrap();
    // 撤销后速度变化不跨门槛，生命变化完全来自共享的 200 点固定加成。
    tuning.properties.pop();
    on_copy_replaced(
        &mut s,
        OWNER,
        vec![
            Effect::RemoveModifier {
                id: CONTROL.into(),
                target: Target::SelfUnit,
                from_any_source: true,
            },
            read_panel("limit", Expression::MaxHp),
            read_panel("speed", Expression::attribute(Attribute::Speed)),
        ],
    );
    let r = simulate(&s, 1).unwrap();
    let mirror = state(&r, SHARED);
    assert_eq!(mirror.dynamic_values[&"limit".into()], 1000.);
    assert_eq!(mirror.dynamic_values[&"speed".into()], 5.);
    assert_eq!((mirror.speed, mirror.hp, mirror.max_hp), (8., 1000., 1000.));
    assert!(mirror.modifiers.iter().all(|m| m.id != CONTROL));
    assert_control_source(&r, SPRITE, ENEMY);
}

#[test]
fn recalling_a_pending_recipient_settles_its_old_panel_before_resummoning() {
    let mut s = mixed_speed_links(true, -5.);
    on_copy_replaced(
        &mut s,
        OWNER,
        vec![
            Effect::DismissMemosprite { id: SHARED },
            Effect::SummonMemosprite { id: SHARED },
        ],
    );
    let r = simulate(&s, 1).unwrap();
    let retired = state(&r, SHARED);
    assert_eq!((retired.speed, retired.hp, retired.max_hp), (8., 0., 1000.));
    assert!(retired.modifiers.iter().all(|m| m.id != CONTROL));

    let fresh = state(&r, UnitId(4));
    assert_eq!((fresh.speed, fresh.hp, fresh.max_hp), (38., 1700., 1700.));
    assert_control_source(&r, UnitId(4), ENEMY);
}

#[test]
fn rejection_during_copy_replacement_validates_the_speed_without_a_mirror() {
    for penalty in [-5., -15.] {
        let mut s = mixed_speed_links(true, penalty);
        // 去掉实时转化，拒收后仍须用撤镜留下的更新标记重新计算静态速度。
        let tuning = s.mechanics.modifier_definitions.get_mut(TUNING).unwrap();
        tuning.properties.remove(1);
        let immunity = timed_status(
            &mut s,
            "immunity",
            StatusKind::Buff,
            2,
            &[Property::Immunity(StatusKind::Control)],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        on_copy_replaced(&mut s, SHARED, vec![immunity]);
        let result = simulate(&s, 1);
        if penalty == -15. {
            assert_eq!(result.unwrap_err(), "invalid modified speed for UnitId(3)");
        } else {
            let r = result.unwrap();
            let mirror = state(&r, SHARED);
            assert!(mirror.modifiers.iter().all(|m| m.id != CONTROL));
            assert_eq!((mirror.speed, mirror.hp, mirror.max_hp), (5., 1000., 1000.));
        }
    }
}

#[test]
fn mixed_links_validate_the_final_health_limit_and_conversion_cycle() {
    for copy_first in [false, true] {
        let mut s = mixed_speed_links(copy_first, -15.);
        let tuning = s.mechanics.modifier_definitions.get_mut(TUNING).unwrap();
        tuning.properties[2].value = Expression::Constant { value: -1.25 };
        let error = simulate(&s, 1).unwrap_err();
        assert!(error.contains("nonpositive modified max HP"), "{error}");

        let tuning = s.mechanics.modifier_definitions.get_mut(TUNING).unwrap();
        tuning.properties[1].value = Expression::Multiply {
            left: Box::new(Expression::MaxHp),
            right: Box::new(Expression::Constant { value: 0.01 }),
        };
        // 换源后 1200 上限对应速度 37，触发扣减后 700 上限对应速度 32。
        tuning.properties[2] = PropertyChange {
            property: Property::MaxHpRatioAboveSpeed { threshold: 35 },
            value: Expression::Constant { value: -0.5 },
        };
        assert_eq!(
            simulate(&s, 1).unwrap_err(),
            "cyclic conversion between speed and max HP"
        );
    }
}
