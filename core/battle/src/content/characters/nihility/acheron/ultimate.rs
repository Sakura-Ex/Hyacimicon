//! 4.8.0 @1d1c113d0 Avatar_Acheron_00_Ability Skill31–34、Acheron_TiggerFlower。
//! AvatarSkillConfig 130803/04、130814–17，AvatarSkillTreeConfig 1308103。
use super::{
    resources::{self, read, select, set, sync, when_positive, ACTIVE, KNOT},
    ULTIMATE,
};
use crate::{
    content::characters::{
        attack_damage, n, skill_growth_steps as growth,
        support::{grant, revoke},
    },
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;
use Target::{AllEnemies, ContextTarget, SelfUnit};

const RES: ModifierKey = ModifierKey::new("acheron.all_res_down");
const HEART: ModifierKey = ModifierKey::new("acheron.thunder_core");
pub(super) const REMOVED: VariableKey = VariableKey::new(5, "acheron.removed_knots");

pub(crate) fn modifiers(input: &CharacterBuild) -> BTreeMap<ModifierKey, ModifierDefinition> {
    let talent = growth(input.levels.talent + 2 * u8::from(input.eidolons >= 5));
    let mut definitions = BTreeMap::from([(
        RES,
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            lifetime: None,
            max_stacks: 1,
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::Resistance),
                value: n(-0.1 - 0.01 * talent),
            }],
        },
    )]);
    if input.traces.b3 {
        definitions.insert(
            HEART,
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                max_stacks: 3,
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

/// 构造共用一次残梦支付的三斩与收尾。每一斩开始时重新确定可选敌人。
pub(crate) fn action(input: &CharacterBuild, on_damage: &[Effect], abyss: f64) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 3);
    let rate = (0.72 + 0.048 * growth(level)) * abyss;
    let hit = |ratio: Expr, stance: f64| {
        let mut effects = vec![attack_damage(
            Element::Thunder,
            ContextTarget,
            AttackType::Ultimate,
            ratio,
        )];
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
    let mut effects = vec![ACTIVE.set(n(1.)), grant(RES, AllEnemies)];
    for fractions in [&[0.5, 0.5][..], &[0.3, 0.3, 0.4], &[1.]] {
        // 先保留本斩引爆量，致死时余下的集真赤才能转移给下一目标。
        let mut slash = vec![REMOVED.set(Expr::Minimum {
            left: read(ContextTarget, KNOT.name()).into(),
            right: n(3.).into(),
        })];
        if input.traces.b3 {
            slash.push(when_positive(
                REMOVED.read_or(0.),
                vec![grant(HEART, SelfUnit)],
            ));
        }
        slash.push(set(
            ContextTarget,
            KNOT.name(),
            Expr::Maximum {
                left: n(0.).into(),
                right: Expr::Subtract {
                    left: read(SelfUnit, KNOT.name()).into(),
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
                right: REMOVED.read_or(0.).into(),
            }
            .into(),
        };
        slash.push(when_positive(
            REMOVED.read_or(0.),
            vec![area(hit(ratio, 5.))],
        ));
        effects.push(select(true, slash));
    }
    // 4.8.0 Avatar_Acheron_00_Ability 的 AllEnemyWithUnSelectable 包含切阶段中的敌人。
    // 同步清理下次选人用的层数与状态，避免旧标记和四相断我的返还叠加。
    effects.push(set(Target::EnemyField, KNOT.name(), n(0.)));
    effects.push(revoke(KNOT));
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
    effects.push(revoke(RES));
    effects.extend(resources::finish());
    super::action(ULTIMATE, ActionKind::Ultimate, effects)
}
