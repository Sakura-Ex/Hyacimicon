//! 实时转化按状态所属单位读取，随生命值与场上人数变化。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::{Expression as X, FieldValue, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

fn constant(value: f64) -> X {
    X::Constant { value }
}

#[test]
fn comparison_uses_the_same_strict_boundary_in_formulas_as_in_conditions() {
    for (comparison, expected) in [
        (Comparison::Less, 0.),
        (Comparison::LessEqual, 1.),
        (Comparison::Equal, 1.),
        (Comparison::NotEqual, 0.),
        (Comparison::Greater, 0.),
        (Comparison::GreaterEqual, 1.),
    ] {
        let x = X::Test {
            left: Box::new(constant(0.5)),
            comparison,
            right: Box::new(constant(0.5)),
        };
        close(x.evaluate(&|_| None).unwrap(), expected);
    }
    assert!(X::Field {
        field: FieldValue::EnemyCount
    }
    .evaluate(&|_| None)
    .is_err());
}

#[test]
fn holder_conversions_recheck_each_recipient_and_count_only_living_opponents() {
    let (a, b, c, d) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    let mut s = scenario(
        vec![unit(a, 100.), unit(b, 90.)],
        vec![vec![unit(c, 1.), unit(d, 1.)]],
    );
    s.max_actions = 2;
    s.waves[0][1].initial_hp = 1.;
    s.allies[1].initial_hp = 500.;
    let excess = X::Test {
        left: Box::new(X::TargetHealth {
            target: Target::SelfUnit,
            field: TargetHealthField::Hp,
        }),
        comparison: Comparison::Greater,
        right: Box::new(constant(500.)),
    };
    let rule = ModifierDefinition {
        lifetime: None,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        properties: vec![
            PropertyChange {
                property: Property::HolderConversion(Attribute::DamageBonus),
                value: excess,
            },
            PropertyChange {
                property: Property::conversion(Attribute::DamageBonus),
                value: X::Field {
                    field: FieldValue::EnemyCount,
                },
            },
        ],
    };
    s.mechanics
        .modifier_definitions
        .insert("marker".into(), rule);
    let strike = damage(10., Target::AllEnemies);
    s.allies[0].actions = vec![action(
        "give",
        vec![
            Effect::AddModifier {
                id: "marker".into(),
                stacks: constant(1.),
                target: Target::AllAllies,
            },
            strike.clone(),
        ],
    )];
    s.allies[1].actions = vec![action(
        "hit",
        vec![
            strike.clone(),
            Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.,
                flat: 1.,
                target: Target::SelfUnit,
            },
            strike,
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    // 第一次命中时有两个敌人。换人后只剩一个，生命超过阈值后再加一份。
    close(state(&r, c).hp, 1000. - 40. - 20. - 30.);
}
