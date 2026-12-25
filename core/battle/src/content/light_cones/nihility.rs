//! 虚无命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{add_mod, has_mod, num, on_self, LightConeInstall, LightConeRegistration};
use crate::content::assembly::CharacterPath;
use crate::elements::Element;
use crate::expression::Expression;
use crate::mechanics::attributes::{Attribute, Read};
use crate::model::{
    BattleEvent, Chance, Comparison, Condition, Effect, StatusKind, StatusRule, Target,
};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

pub(super) const ENTRIES: &[LightConeRegistration] = &[
    LightConeRegistration {
        id: LightConeId::PATIENCE_IS_ALL_YOU_NEED,
        path: CharacterPath::Nihility,
        install: patience_is_all_you_need,
    },
    LightConeRegistration {
        id: LightConeId::LIES_DANCE_ON_THE_BREEZE,
        path: CharacterPath::Nihility,
        install: lies_dance_on_the_breeze,
    },
];

/// 23006 只需等待（4.7 `Equip/EquipmemtAbility.json` `Ability23006`）。
///
/// 静态排除项：`AllDamageTypeAddedRatio`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 S1/S5 3 层加速、游丝雷属性 DoT、1 回合过期与重复命中不覆盖。
fn patience_is_all_you_need(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let dot_ratio = ctx.pick([0.60, 0.70, 0.80, 0.90, 1.00]);
    let spd_ratio = ctx.pick([0.048, 0.056, 0.064, 0.072, 0.080]);
    let base_speed = ctx.setup().unit().stats.speed;
    if base_speed > 0.0 {
        ctx.setup_mut().ensure_base_speed(base_speed);
    }
    let speed = ctx.register_modifier(
        "speed",
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 3,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::SpeedAddedRatio,
                value: num(spd_ratio),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
    let erode = ctx.register_modifier(
        "erode",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
            properties: vec![PropertyChange {
                property: Property::Dot(Element::Thunder),
                value: num(dot_ratio),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: Some(Chance::Base(1.0)),
        }),
    )?;
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::AttackCompleted,
        vec![add_mod(&speed, Target::SelfUnit)],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::Hit,
        vec![Effect::Conditional {
            condition: Condition::Not {
                condition: Box::new(has_mod(&erode, Target::EventTarget)),
            },
            then_effects: vec![add_mod(&erode, Target::EventTarget)],
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 23043 谎言在风中飘扬（4.7 `Equip/Equip33.json` `Ability23043`）。
///
/// 静态排除项：`SpeedAddedRatio`（由 `core/account` 处理）。
/// 使用 `StackMode::ReplaceGlobal` 共享全局 ID，通过读取各自佩戴者的动态变量支持同队不同叠影相互替换。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 170 速度阈值与双虚无 S1/S5 互斥替换。
fn lies_dance_on_the_breeze(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let baffle_val = ctx.pick([0.16, 0.18, 0.20, 0.22, 0.24]);
    let theft_val = ctx.pick([0.08, 0.09, 0.10, 0.11, 0.12]);
    let baffle_key = ctx.set_value("baffle", baffle_val);
    let theft_key = ctx.set_value("theft", theft_val);
    let debuff = Some(StatusRule {
        kind: StatusKind::Debuff,
        dispellable: true,
        chance: Some(Chance::Base(1.2)),
    });
    let lifetime = Some(Lifetime {
        event: BattleEvent::TurnEnd,
        unit: TickUnit::Owner,
        ticks: 2,
    });
    let baffle = ctx.register_global_modifier(
        "baffle",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: lifetime.clone(),
            properties: vec![PropertyChange {
                property: Property::DefenseReductionTaken,
                value: Expression::Variable { key: baffle_key },
            }],
        },
        debuff,
    )?;
    let theft = ctx.register_global_modifier(
        "theft",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime,
            properties: vec![PropertyChange {
                property: Property::DefenseReductionTaken,
                value: Expression::Variable { key: theft_key },
            }],
        },
        debuff,
    )?;
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::AttackCompleted,
        vec![
            add_mod(&baffle, Target::AllEnemies),
            Effect::Conditional {
                condition: Condition::Compare {
                    left: Expression::Attribute {
                        stat: Attribute::Speed,
                        read: Read::Total,
                    },
                    comparison: Comparison::GreaterEqual,
                    right: num(170.0),
                },
                then_effects: vec![add_mod(&theft, Target::AllEnemies)],
                else_effects: vec![],
            },
        ],
    ));
    Ok(())
}
