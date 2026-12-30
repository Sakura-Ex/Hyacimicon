//! 助战次数和使用标记共同决定扣费后的面板。
use super::*;

#[test]
fn assist_payment_settles_all_markers_before_the_action_opens() {
    use battle_core::{
        mechanics::attributes::Attribute,
        modifiers::{Property, PropertyChange},
    };
    let owner = UnitId(1);
    let target = Target::SelfUnit;
    let variable = |key: &str| Expression::Variable { key: key.into() };
    // 本人标记和搭档下标从 (1, 0) 切换到 (0, 1)。逐字段刷新会误截刚补满的生命。
    for (pace, final_speed, limit) in [
        (variable("charges"), 1., 1000.),
        (
            Expression::Add {
                left: variable("self").into(),
                right: variable("partner").into(),
            },
            2.,
            1500.,
        ),
    ] {
        let mut s = assist_scene();
        s.mechanics.triggers.clear();
        s.mechanics
            .assist_skills
            .get_mut(&owner)
            .unwrap()
            .user_energy = 0.;
        s.mechanics.dynamic_values.insert(
            owner,
            [
                ("self".into(), 1.),
                ("partner".into(), 0.),
                ("charges".into(), 1.),
            ]
            .into(),
        );
        let mark = timed_status(&mut s, "pace", StatusKind::Buff, 2, &[], None, target).unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut("cw/status/pace")
            .unwrap()
            .properties = vec![
            PropertyChange {
                property: Property::conversion(Attribute::Speed),
                value: pace,
            },
            PropertyChange {
                property: Property::MaxHpRatioAboveSpeed { threshold: 1 },
                value: Expression::Constant { value: 0.5 },
            },
        ];
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![
                mark,
                Effect::SetHpFraction {
                    target,
                    fraction: 1.,
                },
            ],
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(owner.into()),
            ..Trigger::new(
                owner,
                BattleEvent::ActionStart,
                vec![write("limit", Expression::MaxHp)],
            )
        });
        for listen in [false, true] {
            if listen {
                s.mechanics
                    .register_trigger(Trigger::on_dynamic_value_change(
                        owner,
                        "self",
                        vec![write("first", Expression::MaxHp)],
                    ));
            }
            let r = simulate(&s, 42).unwrap();
            let u = state(&r, owner);
            assert_eq!(u.dynamic_values[&"charges".into()], 0.);
            if listen {
                assert_eq!(u.dynamic_values[&"first".into()], limit);
            }
            assert_eq!(u.dynamic_values[&"limit".into()], limit);
            assert_eq!((u.speed, u.max_hp, u.hp), (final_speed, limit, limit));
        }
    }
}
