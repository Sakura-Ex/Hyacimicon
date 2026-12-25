//! 智识命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{add_mod, num, on_self, remove_mod, LightConeInstall, LightConeRegistration};
use crate::content::assembly::CharacterPath;
use crate::expression::Expression;
use crate::mechanics::attributes::{Attribute, Read};
use crate::model::{ActionKind, BattleEvent, Condition, Effect, StatusKind, StatusRule, Target};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

pub(super) const ENTRIES: &[LightConeRegistration] = &[LightConeRegistration {
    id: LightConeId::YET_HOPE_IS_PRICELESS,
    path: CharacterPath::Erudition,
    install: yet_hope_is_priceless,
}];

/// 23028 偏偏希望无价（4.7 `Equip/EquipmemtAbility.json` `Ability23028`）。
///
/// 静态排除项：`CriticalChanceBase`（由 `core/account` 处理）。
/// 优先级：`OnEnterBattle = -80`（`EnterBattle::CharacterBuff`）。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖 S1/S5 暴伤分档（120%/139%/140%/160%/200%/240%）、`Ultimate`/`UltimateAsFollowUp` 单次无视防御、`Skill` 排除、嵌套 `AttackInstance` 与 2 回合过期后普攻刷新。
fn yet_hope_is_priceless(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let fua_per_stack = ctx.pick([0.12, 0.14, 0.16, 0.18, 0.20]);
    let def_ignore_val = ctx.pick([0.20, 0.24, 0.28, 0.32, 0.36]);
    // 增加 1e-9 容差，避免 1.40/1.60/1.80/2.00 等精确边界因浮点误差少算一层。
    let steps = Expression::Minimum {
        left: Box::new(num(4.0)),
        right: Box::new(Expression::Maximum {
            left: Box::new(num(0.0)),
            right: Box::new(Expression::Floor {
                value: Box::new(Expression::Divide {
                    left: Box::new(Expression::Add {
                        left: Box::new(Expression::Subtract {
                            left: Box::new(Expression::Attribute {
                                stat: Attribute::CritDamage,
                                read: Read::Total,
                            }),
                            right: Box::new(num(1.2)),
                        }),
                        right: Box::new(num(1e-9)),
                    }),
                    right: Box::new(num(0.2)),
                }),
            }),
        }),
    };
    let fua_expr = Expression::Multiply {
        left: Box::new(num(fua_per_stack)),
        right: Box::new(steps),
    };
    let fua_dmg = ctx.register_modifier(
        "fua_dmg",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::InsertDamageBonus,
                value: fua_expr,
            }],
        },
        None,
    )?;
    let def_ignore = ctx.register_modifier(
        "def_ignore",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::UltimateOrInsertDefenseIgnore,
                value: num(def_ignore_val),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
    let fua_depth = ctx.set_value("fua_depth", 0.0);
    ctx.add_opening(vec![add_mod(&def_ignore, Target::SelfUnit)]);
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::AttackStart,
        vec![
            Effect::SetDynamicValue {
                key: fua_depth.clone(),
                value: Expression::Add {
                    left: Box::new(Expression::VariableOrDefault {
                        key: fua_depth.clone(),
                        default: 0.0,
                    }),
                    right: Box::new(num(1.0)),
                },
                target: Target::SelfUnit,
            },
            add_mod(&fua_dmg, Target::SelfUnit),
        ],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::AttackCompleted,
        vec![
            Effect::SetDynamicValue {
                key: fua_depth.clone(),
                value: Expression::Maximum {
                    left: Box::new(num(0.0)),
                    right: Box::new(Expression::Subtract {
                        left: Box::new(Expression::VariableOrDefault {
                            key: fua_depth.clone(),
                            default: 0.0,
                        }),
                        right: Box::new(num(1.0)),
                    }),
                },
                target: Target::SelfUnit,
            },
            Effect::Conditional {
                condition: crate::model::Condition::Compare {
                    left: Expression::VariableOrDefault {
                        key: fua_depth,
                        default: 0.0,
                    },
                    comparison: crate::model::Comparison::LessEqual,
                    right: num(0.0),
                },
                then_effects: vec![remove_mod(&fua_dmg, Target::SelfUnit)],
                else_effects: vec![],
            },
        ],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::ActionEnd,
        vec![Effect::Conditional {
            condition: Condition::ActionKind {
                kind: ActionKind::Basic,
            },
            then_effects: vec![add_mod(&def_ignore, Target::SelfUnit)],
            else_effects: vec![],
        }],
    ));
    Ok(())
}
