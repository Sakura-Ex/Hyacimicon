//! 4.7 dfdfe3337 Avatar_Acheron_00_Ability Skill31–34、Acheron_TiggerFlower。
//! AvatarSkillConfig 130803/04、130814–17，AvatarSkillTreeConfig 1308103。
use super::{
    resources::{self, n, read, select, set, sync, when_positive, ACTIVE, KNOT},
    ACHERON_ULTIMATE,
};
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;
use Target::{AllEnemies, ContextTarget, SelfUnit};

const RES: &str = "acheron.all_res_down";
const HEART: &str = "acheron.thunder_core";
const REMOVED: &str = "acheron.removed_knots";

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}

pub(crate) fn modifiers(input: &CharacterBuild) -> BTreeMap<String, ModifierDefinition> {
    let talent = growth(input.levels.talent + 2 * u8::from(input.eidolons >= 5));
    let mut definitions = BTreeMap::from([(
        RES.into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            lifetime: None,
            max_stacks: 1,
            burn_ratio: None,
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::Resistance),
                value: n(-0.1 - 0.01 * talent),
            }],
        },
    )]);
    if input.traces.b3 {
        definitions.insert(
            HEART.into(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                max_stacks: 3,
                burn_ratio: None,
                properties: vec![PropertyChange {
                    property: Property::DamageBonus,
                    value: n(0.3),
                }],
            },
        );
    }
    definitions
}

fn area(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects,
    }
}

fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: AllEnemies,
    }
}

pub(crate) fn action(input: &CharacterBuild, on_damage: &[Effect], abyss: f64) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 3);
    let rate = (0.72 + 0.048 * growth(level)) * abyss;
    let hit = |ratio: Expr, stance: f64| {
        let mut effects = vec![Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio,
            flat: n(0.),
            element: DamageElement::Fixed {
                element: Element::Thunder,
            },
            attack_type: AttackType::Ultimate,
            can_crit: true,
            target: ContextTarget,
        }];
        if let Some(break_damage) = input.break_damage.filter(|_| stance > 0.) {
            effects.push(Effect::ElementalToughness {
                amount: stance,
                element: Element::Thunder,
                ignore_weakness: 1.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target: ContextTarget,
            });
        }
        effects.extend_from_slice(on_damage);
        effects
    };
    let mut effects = vec![
        set(SelfUnit, ACTIVE, n(1.)),
        Effect::AddModifier {
            id: RES.into(),
            stacks: n(1.),
            target: AllEnemies,
        },
    ];
    for fractions in [&[0.5, 0.5][..], &[0.3, 0.3, 0.4], &[1.]] {
        // 先保留本斩引爆量，致死时余下的集真赤才能转移给下一目标。
        let mut slash = vec![set(
            SelfUnit,
            REMOVED,
            Expr::Minimum {
                left: read(ContextTarget, KNOT).into(),
                right: n(3.).into(),
            },
        )];
        if input.traces.b3 {
            slash.push(when_positive(
                read(SelfUnit, REMOVED),
                vec![Effect::AddModifier {
                    id: HEART.into(),
                    stacks: n(1.),
                    target: SelfUnit,
                }],
            ));
        }
        slash.push(set(
            ContextTarget,
            KNOT,
            Expr::Maximum {
                left: n(0.).into(),
                right: Expr::Subtract {
                    left: read(SelfUnit, KNOT).into(),
                    right: n(3.).into(),
                }
                .into(),
            },
        ));
        slash.push(sync(ContextTarget));
        for &part in fractions {
            slash.extend(hit(n(rate * 0.2 * part), 5. * part));
        }
        let ratio = Expr::Multiply {
            left: n(rate / 8.).into(),
            right: Expr::Add {
                left: n(1.).into(),
                right: read(SelfUnit, REMOVED).into(),
            }
            .into(),
        };
        slash.push(when_positive(
            read(SelfUnit, REMOVED),
            vec![area(hit(ratio, 5.))],
        ));
        effects.push(select(true, slash));
    }
    effects.push(set(AllEnemies, KNOT, n(0.)));
    effects.push(remove(KNOT));
    // 三斩结束后自动返渡。中途退场仍需清理集真赤与减抗。
    let mut finisher = Vec::new();
    for part in [0.1, 0.9] {
        finisher.push(area(hit(n(rate * part), 5. * part)));
    }
    if input.traces.b3 {
        finisher.push(Effect::DynamicBounce {
            hits: n(6.),
            selection: BounceSelection::Random,
            repeat_factor: 1.,
            effects: hit(n(0.25 * abyss), 0.),
        });
    }
    effects.push(when_positive(
        Expr::TargetHealth {
            target: SelfUnit,
            field: TargetHealthField::Hp,
        },
        finisher,
    ));
    effects.push(remove(RES));
    effects.extend(resources::finish());
    Action {
        id: ACHERON_ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}
