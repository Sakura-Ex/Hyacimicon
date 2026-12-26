use super::*;
use battle_core::elements::{
    DamageElement,
    Element::{self, Fire, Ice},
    ElementProfile,
};
use InheritanceMode::{Dynamic, Snapshot};
use InheritedStat::{DamageBonus, ElementDamageBonus, ElementResistance, Resistance};

fn with_panels() -> Scenario {
    let mut s = scene();
    for id in [UnitId(0), UnitId(2), UnitId(1)] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                resistance: Element::ALL.map(|e| (e, 0.)).into(),
            },
        );
    }
    s
}

fn hit(element: Element) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        element: DamageElement::Fixed { element },
        attack_type: AttackType::Direct,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

fn burn() -> Effect {
    Effect::InstantDot {
        element: Fire,
        ratio: 1.,
        target: Target::AllEnemies,
    }
}

#[test]
fn fire_bonus_applies_to_hits_and_dots_alongside_general_bonus() {
    let mut s = with_panels();
    s.allies[0].stats.damage_bonus = 0.2;
    let panels = &mut s.mechanics.element_profiles;
    let owner = panels.get_mut(&UnitId(0)).unwrap();
    owner.damage_bonus.insert(Fire, 0.6);
    owner.damage_bonus.insert(Ice, 0.8);
    panels
        .get_mut(&UnitId(2))
        .unwrap()
        .damage_bonus
        .insert(Fire, 0.1);
    s.mechanics.memosprites[0].unit.actions[0].effects = vec![hit(Fire), burn(), hit(Ice)];
    for mode in [Snapshot, Dynamic] {
        s.mechanics.memosprite_inheritance.insert(
            UnitId(2),
            vec![
                inheritance(DamageBonus, Dynamic),
                inheritance(ElementDamageBonus(Fire), mode),
            ],
        );
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 1000. - 2. * 15. - 11.);
    }
}

#[test]
fn elemental_resistance_applies_to_break_direct_and_periodic_damage() {
    let mut s = with_panels();
    s.max_av = 130.;
    s.allies[0].stats.resistance = 0.2;
    let panels = &mut s.mechanics.element_profiles;
    panels
        .get_mut(&UnitId(0))
        .unwrap()
        .resistance
        .insert(Fire, 0.4);
    panels
        .get_mut(&UnitId(2))
        .unwrap()
        .resistance
        .insert(Fire, 0.1);
    s.mechanics.memosprite_inheritance.insert(
        UnitId(2),
        vec![
            inheritance(Resistance, Snapshot),
            inheritance(ElementResistance(Fire), Dynamic),
        ],
    );
    s.mechanics.toughness.insert(UnitId(2), 10.);
    s.mechanics.max_toughness.insert(UnitId(2), 20.);
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.stats.toughness_broken = false;
    sprite.stats.resistance = 0.5;
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 80.;
    enemy.actions[0].effects = vec![
        Effect::ElementalToughness {
            amount: 10.,
            element: Fire,
            ignore_weakness: 1.,
            efficiency: 0.,
            super_break: None,
            break_damage: BreakDamage {
                level_multiplier: 10.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target: Target::AllEnemies,
        },
        hit(Fire),
        burn(),
        hit(Ice),
    ];
    let r = simulate(&s, 42).unwrap();
    // 火抗 0.1 + 0.4 × 0.5 + 0.2 × 0.5，冰抗只继承通用部分。
    close(
        state(&r, UnitId(2)).hp,
        100. - (20. + 10. + 10.) * 0.6 - 10. * 0.9,
    );
}

#[test]
fn missing_element_inputs_fail_before_summoning() {
    for id in [UnitId(0), UnitId(2)] {
        let mut s = with_panels();
        s.max_av = 1.;
        s.mechanics.memosprite_inheritance.insert(
            UnitId(2),
            vec![inheritance(ElementDamageBonus(Fire), Snapshot)],
        );
        s.mechanics
            .element_profiles
            .get_mut(&id)
            .unwrap()
            .damage_bonus
            .remove(&Fire);
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains(&id.to_string()) && error.contains("Fire"),
            "{error}"
        );
        s.mechanics.element_profiles.remove(&id);
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains(&id.to_string()) && error.contains("element profile"),
            "{error}"
        );
    }
}
