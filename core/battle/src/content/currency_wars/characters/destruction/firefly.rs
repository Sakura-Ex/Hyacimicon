//! 货币战争 S2 前台流萤（131002）。4.8.0 正式服 TurnBasedGameData@1d1c113d0。
//! 星级取自 GridFightRoleStar 和 GridFightFrontSkill 13100298、13100299 各档。
//! Avatar_GridFight_S2_Sam_00_Ability 的 Skill11、Skill21 与 Skill32 共用速度档位。

use crate::{
    content::characters::{
        attack_damage,
        destruction::firefly::{self, Rules, FIRE_WEAKNESS},
        n,
    },
    content::prelude::*,
    dynamic_scope::DynamicScope,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AllEnemies, ContextTarget, SelfUnit};

/// 超新星过载独立于本体行迹的转化来源，随此次攻击结束撤销。
const OVERLOAD: ModifierKey = ModifierKey::new("firefly.supernova_overload");
/// 本次施放的总攻击力倍率，两段和所有目标共用。
const RATIO: VariableKey = VariableKey::new(10, "firefly.overload_ratio");
/// 本次施放对每名敌人的基础削韧量，含速度加成，尚未计入击破效率。
const STANCE: VariableKey = VariableKey::new(11, "firefly.overload_stance");

/// 按完全燃烧生效后的实时速度计算，每满一档增加一点显示削韧。
fn extra_stance(step: f64) -> Expr {
    Expr::Floor {
        value: Expr::Divide {
            left: Expr::Attribute {
                stat: Attribute::Speed,
                read: Read::Total,
            }
            .into(),
            right: n(step).into(),
        }
        .into(),
    }
}

/// 按本段占比分配施放时记录的倍率和削韧，每个目标各吃完整一份。
fn segment(weight: f64, profile: Option<BreakDamage>) -> Effect {
    let portion = |key: VariableKey| Expr::Multiply {
        left: Expr::ScopedVariable {
            scope: DynamicScope::Ability,
            key: key.into(),
        }
        .into(),
        right: n(weight).into(),
    };
    let mut effects = vec![attack_damage(
        Element::Fire,
        ContextTarget,
        AttackType::Ultimate,
        portion(RATIO),
    )];
    if let Some(break_damage) = profile {
        effects.push(Effect::DynamicElementalToughness {
            amount: portion(STANCE),
            hits: 1,
            element: Element::Fire,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target: ContextTarget,
        });
    }
    Effect::AttackSegment {
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::All,
            effects,
        }],
    }
}

/// Skill32 先给全体植入两回合火弱点，再自疗并记录击破特攻与速度。
/// 两段共用一次攻击，收尾时按各目标可转化的削韧量分别结算一次超击破。
fn ultimate(input: &CharacterBuild, stance: Expr) -> Vec<Effect> {
    let record = |key: VariableKey, value| Effect::SetScopedDynamicValue {
        scope: DynamicScope::Ability,
        key: key.into(),
        value,
    };
    let ratio = Expr::Add {
        left: n(3.).into(),
        right: Expr::Multiply {
            left: n(0.3).into(),
            right: firefly::break_effect(input).into(),
        }
        .into(),
    };
    vec![
        Effect::AddModifier {
            id: FIRE_WEAKNESS.into(),
            stacks: n(1.),
            target: AllEnemies,
        },
        Effect::Heal {
            scale: Scale::MaxHp,
            ratio: 0.5,
            flat: 0.,
            target: SelfUnit,
        },
        Effect::AddModifier {
            id: OVERLOAD.into(),
            stacks: n(1.),
            target: SelfUnit,
        },
        Effect::WithDynamicScope {
            scope: DynamicScope::Ability,
            effects: vec![
                record(RATIO, ratio),
                record(
                    STANCE,
                    Expr::Add {
                        left: n(30.).into(),
                        right: stance.into(),
                    },
                ),
                Effect::AttackInstance {
                    effects: vec![
                        segment(0.4, input.break_damage),
                        segment(0.6, input.break_damage),
                    ],
                },
            ],
        },
        Effect::RevokeModifier {
            id: OVERLOAD.into(),
        },
    ]
}

/// 安装前台星级面板与超新星过载。向死而生的常驻完全燃烧和强化技能
/// 由本体按玩法参数组装，自动战斗沿用 Skill32 的伤害兼增益优先级。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let (power, step, conversion) = match input.stars {
        1 => (125., 35., 0.8),
        2 => (200., 30., 1.),
        3 => (275., 25., 1.2),
        4 => (350., 20., 1.4),
        _ => return Err("Firefly requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), None, 0.25, 0.)?;
    scene
        .register_modifier(
            OVERLOAD.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::SkillSuperBreak,
                    value: n(conversion),
                }],
            },
            None,
        )
        .map_err(|id| format!("conflicting Firefly modifier {id:?}"))?;
    let stance = extra_stance(step);
    let rules = Rules {
        ultimate: ultimate(input, stance.clone()),
        stance,
    };
    firefly::install_with(scene, input, Some(&rules))?;
    // 首波 BattleCry_Phase02 在常驻完全燃烧生效后，先拉条再回复一整条能量。
    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![
            Effect::Advance {
                fraction: 1.,
                target: SelfUnit,
            },
            Effect::DynamicEnergy {
                amount: Expr::TargetMaxEnergy { target: SelfUnit },
                target: SelfUnit,
            },
        ],
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAndBuff);
    Ok(())
}
