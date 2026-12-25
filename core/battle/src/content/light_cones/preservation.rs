//! 存护命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{add_mod, num, on_self, remove_mod, LightConeInstall, LightConeRegistration};
use crate::content::assembly::CharacterPath;
use crate::model::{
    ActionKind, BattleEvent, Condition, Effect, Scale, StatusKind, StatusRule, Target,
    TargetSelection, TargetSide,
};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

pub(super) const ENTRIES: &[LightConeRegistration] = &[LightConeRegistration {
    id: LightConeId::PERMANSOR_TERRAE_SIGNATURE,
    path: CharacterPath::Preservation,
    install: permansor_terrae_signature,
}];

/// 23051 丹恒·腾荒专武（4.7 `Equip/Equip36.json` `Ability23051`）。
///
/// 静态排除项：`AttackAddedRatio`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 S1/S5 终结技全队增伤、带召唤物额外增伤及双段治疗。
fn permansor_terrae_signature(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let base_dmg = ctx.pick([0.24, 0.30, 0.36, 0.42, 0.48]);
    let summon_bonus = ctx.pick([0.12, 0.15, 0.18, 0.21, 0.24]);
    let team_heal = ctx.pick([0.10, 0.125, 0.15, 0.175, 0.20]);
    let extra_heal = ctx.pick([0.10, 0.125, 0.15, 0.175, 0.20]);
    let lifetime = Some(Lifetime {
        event: BattleEvent::TurnEnd,
        unit: TickUnit::Owner,
        ticks: 3,
    });
    let buff = Some(StatusRule {
        kind: StatusKind::Buff,
        dispellable: true,
        chance: None,
    });
    let dmg = ctx.register_modifier(
        "dmg",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: lifetime.clone(),
            properties: vec![
                PropertyChange {
                    property: Property::DamageBonus,
                    value: num(base_dmg),
                },
                PropertyChange {
                    property: Property::ExcludeFromInheritance,
                    value: num(1.0),
                },
            ],
        },
        buff,
    )?;
    let summon_dmg = ctx.register_modifier(
        "summon_dmg",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime,
            properties: vec![
                PropertyChange {
                    property: Property::DamageBonus,
                    value: num(summon_bonus),
                },
                PropertyChange {
                    property: Property::ExcludeFromInheritance,
                    value: num(1.0),
                },
            ],
        },
        buff,
    )?;
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::BeforeSkillUse,
        vec![Effect::Conditional {
            condition: Condition::ActionKind {
                kind: ActionKind::Ultimate,
            },
            then_effects: vec![
                Effect::WithTargets {
                    selection: TargetSelection::new(TargetSide::Friendly),
                    effects: vec![
                        add_mod(&dmg, Target::ContextTarget),
                        Effect::Conditional {
                            condition: Condition::HasSummon {
                                target: Target::ContextTarget,
                            },
                            then_effects: vec![add_mod(&summon_dmg, Target::ContextTarget)],
                            else_effects: vec![remove_mod(&summon_dmg, Target::ContextTarget)],
                        },
                    ],
                },
                Effect::Heal {
                    scale: Scale::Attack,
                    ratio: team_heal,
                    flat: 0.0,
                    target: Target::AllAllies,
                },
                Effect::Heal {
                    scale: Scale::Attack,
                    ratio: extra_heal,
                    flat: 0.0,
                    target: Target::AllyLowestHp,
                },
            ],
            else_effects: vec![],
        }],
    ));
    Ok(())
}
