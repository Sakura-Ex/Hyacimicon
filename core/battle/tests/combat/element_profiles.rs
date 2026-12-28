use crate::common::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    engine::simulate,
    expression::Expression,
    model::*,
};

#[test]
fn enemy_opener_uses_each_explicit_or_prepared_ally_resistance() {
    let mut enemy = unit(UnitId(2), 200.);
    enemy.actions = vec![action(
        "ice",
        vec![Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 0. },
            flat: Expression::Constant { value: 40. },
            element: DamageElement::Fixed {
                element: Element::Ice,
            },
            attack_type: AttackType::Insert,
            can_crit: false,
            target: Target::AllEnemies,
        }],
    )];
    let mut first = unit(UnitId(0), 100.);
    first.stats.resistance = 0.25;
    let mut second = unit(UnitId(1), 100.);
    second.stats.resistance = 0.1;
    let mut s = scenario(vec![first, second], vec![vec![enemy]]);
    s.max_actions = 1;
    let panel = |element, bonus| ElementProfile {
        damage_bonus: [(element, bonus)].into(),
        resistance: Default::default(),
    };
    s.mechanics
        .element_profiles
        .insert(UnitId(2), panel(Element::Ice, 0.5));
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("missing defense element panel"), "{error}");

    let mut partial = panel(Element::Fire, 0.4);
    partial.resistance.insert(Element::Wind, 0.2);
    s.mechanics.element_profiles.insert(UnitId(0), partial);
    let mut custom = panel(Element::Ice, 0.1);
    custom.resistance.insert(Element::Ice, 0.5);
    s.mechanics.element_profiles.insert(UnitId(1), custom);
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("missing element resistance"), "{error}");

    for ally in &s.allies {
        s.mechanics
            .fill_missing_element_resistances(ally.id, ally.stats.resistance);
    }
    let profiles = &s.mechanics.element_profiles;
    let hero = &profiles[&UnitId(0)];
    assert_eq!(hero.resistance.len(), Element::ALL.len());
    close(hero.resistance[&Element::Wind], 0.2);
    close(hero.damage_bonus[&Element::Fire], 0.4);
    assert_eq!(hero.damage_bonus.len(), 1);
    assert!(profiles[&UnitId(2)].resistance.is_empty());

    let result = simulate(&s, 42).unwrap();
    // 冰伤 40 × 1.5，分别读取首位的基础抗性和第二位已有的冰抗。
    close(state(&result, UnitId(0)).hp, 955.);
    close(state(&result, UnitId(1)).hp, 970.);
}
