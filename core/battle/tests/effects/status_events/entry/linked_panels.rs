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
