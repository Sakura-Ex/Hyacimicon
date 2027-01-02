//! 变身归队按所有归还值一起计算速度，避免中间上限截断生命。
use super::*;
use battle_core::{
    mechanics::attributes::Attribute,
    modifiers::{Property, PropertyChange},
};

#[test]
fn returned_variables_settle_together_before_form_exit() {
    let owner = UnitId(0);
    let target = Target::SelfUnit;
    let variable = |key: &str| Expression::Variable { key: key.into() };
    let set = |key: &str, value| Effect::SetDynamicValue {
        key: key.into(),
        target,
        value,
    };
    for (returned, limit) in [(0., 1000.), (100., 1500.)] {
        let mut s = single_turn_form();
        s.allies[0].stats.speed = 100.;
        s.max_av = 200.;
        s.mechanics
            .dynamic_values
            .entry(owner)
            .or_default()
            .extend([("first".into(), 100.), ("second".into(), 0.)]);
        let mark = timed_status(&mut s, "pace", StatusKind::Buff, 3, &[], None, target).unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut("cw/status/pace")
            .unwrap()
            .properties = vec![
            PropertyChange {
                property: Property::conversion(Attribute::Speed),
                value: Expression::Add {
                    left: variable("first").into(),
                    right: variable("second").into(),
                },
            },
            PropertyChange {
                property: Property::MaxHpRatioAboveSpeed { threshold: 150 },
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
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::FormExit,
            vec![set("returned", Expression::MaxHp)],
        ));
        let form = s.mechanics.transformations.get_mut(&owner).unwrap();
        form.returned_values = vec!["first".into(), "second".into()];
        form.enter_effects = vec![
            set("first", Expression::Constant { value: 0. }),
            set("second", Expression::Constant { value: returned }),
        ];
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, owner);
        assert_eq!(u.dynamic_values[&"returned".into()], limit);
        assert_eq!((u.speed, u.max_hp, u.hp), (100. + returned, limit, limit));
    }
}
