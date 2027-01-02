//! 同一元素与攻击分类下分别核对三种公式，羁绊沿用固定基础量。
use crate::common::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    engine::simulate,
    expression::Expression::Constant,
    model::*,
};
fn loss(effect: Effect) -> f64 {
    let mut hero = unit(UnitId(0), 200.);
    hero.stats.damage_bonus = 0.5;
    hero.stats.max_hp = 2000.;
    hero.stats.crit_rate = 1.;
    hero.actions = vec![action("test", vec![effect])];
    let mut enemy = unit(UnitId(1), 10.);
    enemy.stats.vulnerability = 0.25;
    enemy.stats.damage_reduction = 0.5;
    let mut s = scenario(vec![hero], vec![vec![enemy]]);
    s.max_actions = 1;
    for id in [UnitId(0), UnitId(1)] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Imaginary, 0.)].into(),
                resistance: [(Element::Imaginary, 0.2)].into(),
            },
        );
    }
    let r = simulate(&s, 0).unwrap();
    1000. - state(&r, UnitId(1)).hp
}
#[test]
fn formulas_separate_source_bonuses_and_target_mitigation() {
    let element = Element::Imaginary;
    let target = Target::AllEnemies;
    let hit = |final_formula| Effect::FormulaDamage {
        nonlethal: false,
        scale: Scale::MaxHp,
        ratio: Constant { value: 0.1 },
        flat: Constant { value: 0. },
        element: DamageElement::Fixed { element },
        attack_type: AttackType::Pursued,
        final_formula,
        can_crit: true,
        target,
    };
    close(loss(hit(FinalFormulaType::Default)), 300.);
    close(loss(hit(FinalFormulaType::ByPureDamage)), 100.);
    close(loss(hit(FinalFormulaType::ByBaseDamage)), 200.);
    close(
        loss(Effect::TraitDamage {
            element,
            amount: 200.,
            target,
        }),
        200.,
    );
}
