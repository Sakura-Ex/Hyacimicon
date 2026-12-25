//! 记忆命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{add_mod, num, on_event, LightConeInstall, LightConeRegistration};
use crate::content::assembly::CharacterPath;
use crate::expression::Expression;
use crate::model::{
    BattleEvent, Comparison, Condition, Effect, MemospriteStatusLink, StatusKind,
    StatusLinkDirection, StatusLinkMode, StatusRule, Target,
};
use crate::modifiers::{ModifierDefinition, Property, PropertyChange, StackMode};

pub(super) const ENTRIES: &[LightConeRegistration] = &[LightConeRegistration {
    id: LightConeId::TIME_WOVEN_INTO_GOLD,
    path: CharacterPath::Remembrance,
    install: time_woven_into_gold,
}];

/// 23036 将光阴织成金（4.7 `Equip/Equip30.json` `Ability23036`）。
///
/// 静态排除项：`BaseSpeed`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖阿格莱雅与衣匠共享叠层、满 6 层普攻增伤（不含附加伤害与衣匠战技）及暴伤不双算。
fn time_woven_into_gold(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let basic_per_stack = ctx.pick([0.09, 0.105, 0.12, 0.135, 0.15]);
    let cd_per_stack = ctx.pick([0.09, 0.105, 0.12, 0.135, 0.15]);
    let buff = Some(StatusRule {
        kind: StatusKind::Buff,
        dispellable: true,
        chance: None,
    });
    let brocade = ctx.register_modifier(
        "brocade",
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 6,
            lifetime: None,
            properties: vec![
                PropertyChange {
                    property: Property::CritDamage,
                    value: num(cd_per_stack),
                },
                PropertyChange {
                    property: Property::ExcludeFromInheritance,
                    value: num(1.0),
                },
            ],
        },
        buff,
    )?;
    let basic_dmg = ctx.register_modifier(
        "basic_dmg",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::BasicDamageBonus,
                value: num(6.0 * basic_per_stack),
            }],
        },
        buff,
    )?;
    let sprites = ctx.setup().owned_memosprites();
    for sprite_id in &sprites {
        for modifier in [&brocade, &basic_dmg] {
            ctx.setup_mut()
                .link_memosprite_status(MemospriteStatusLink {
                    memosprite: sprite_id.clone(),
                    modifier: modifier.clone(),
                    direction: StatusLinkDirection::OwnerToSprite,
                    mode: StatusLinkMode::Shared,
                });
        }
    }
    let gain = vec![
        add_mod(&brocade, Target::SelfUnit),
        Effect::Conditional {
            condition: Condition::Compare {
                left: Expression::ModifierStacks {
                    id: brocade.clone(),
                    target: Target::SelfUnit,
                },
                comparison: Comparison::GreaterEqual,
                right: num(6.0),
            },
            then_effects: vec![add_mod(&basic_dmg, Target::SelfUnit)],
            else_effects: vec![],
        },
    ];
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_event(
        &owner,
        BattleEvent::AttackCompleted,
        Some(&owner),
        gain.clone(),
    ));
    for sprite_id in sprites {
        ctx.add_trigger(on_event(
            &owner,
            BattleEvent::AttackCompleted,
            Some(&sprite_id),
            gain.clone(),
        ));
    }
    Ok(())
}
