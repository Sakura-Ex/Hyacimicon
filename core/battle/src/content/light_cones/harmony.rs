//! 同谐命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{
    add_mod, has_mod, num, on_event, on_self, revoke_mod, LightConeInstall, LightConeRegistration,
};
use crate::content::assembly::CharacterPath;
use crate::expression::Expression;
use crate::model::{
    ActionKind, BattleEvent, Comparison, Condition, Effect, StatusKind, StatusRule, Target,
};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

const SUNDAY_BASE_ID: u32 = 1313;

pub(super) const ENTRIES: &[LightConeRegistration] = &[
    LightConeRegistration {
        id: LightConeId::A_GROUNDED_ASCENT,
        path: CharacterPath::Harmony,
        install: a_grounded_ascent,
    },
    LightConeRegistration {
        id: LightConeId::IF_TIME_WERE_A_FLOWER,
        path: CharacterPath::Harmony,
        install: if_time_were_a_flower,
    },
    LightConeRegistration {
        id: LightConeId::DANCE_DANCE_DANCE,
        path: CharacterPath::Harmony,
        install: dance_dance_dance,
    },
];

/// 23034 回到大地的飞行（4.7 `Equip/EquipmemtAbility.json` `Ability23034`）。
///
/// 静态排除项：无。
/// 能量回复使用 `RegenerateEnergy`（对应 `ModifySPNew.AddValue`，受充能效率缩放）。
/// 星期日（`base_id == 1313`）同步为目标的忆灵叠加圣咏。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖单体友方战技（含星期日同步衣匠与 3 层上限、不双算继承）、每 2 次回点及群体/扩散反例。
fn a_grounded_ascent(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let energy = ctx.pick([6.0, 6.5, 7.0, 7.5, 8.0]);
    let hymn_dmg = ctx.pick([0.15, 0.1725, 0.195, 0.2175, 0.24]);
    let hymn = ctx.register_modifier(
        "hymn",
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 3,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties: vec![
                PropertyChange {
                    property: Property::DamageBonus,
                    value: num(hymn_dmg),
                },
                PropertyChange {
                    property: Property::ExcludeFromInheritance,
                    value: num(1.0),
                },
            ],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
    let sp_count = ctx.set_value("sp_count", 0.0);
    let mut then_effects = vec![
        Effect::RegenerateEnergy {
            amount: num(energy),
            target: Target::SelfUnit,
        },
        add_mod(&hymn, Target::AbilityTarget),
    ];
    if ctx.reg().base_id == SUNDAY_BASE_ID {
        then_effects.push(add_mod(&hymn, Target::AbilityTargetMemosprite));
    }
    then_effects.push(Effect::SetDynamicValue {
        key: sp_count.clone(),
        value: Expression::Add {
            left: Box::new(Expression::VariableOrDefault {
                key: sp_count.clone(),
                default: 0.0,
            }),
            right: Box::new(num(1.0)),
        },
        target: Target::SelfUnit,
    });
    then_effects.push(Effect::Conditional {
        condition: Condition::Compare {
            left: Expression::VariableOrDefault {
                key: sp_count.clone(),
                default: 0.0,
            },
            comparison: Comparison::GreaterEqual,
            right: num(2.0),
        },
        then_effects: vec![
            Effect::SkillPoints { amount: num(1.0) },
            Effect::SetDynamicValue {
                key: sp_count,
                value: num(0.0),
                target: Target::SelfUnit,
            },
        ],
        else_effects: vec![],
    });
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::ActionEnd,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::Any {
                        conditions: vec![
                            Condition::ActionKind {
                                kind: ActionKind::Skill,
                            },
                            Condition::ActionKind {
                                kind: ActionKind::Ultimate,
                            },
                        ],
                    },
                    Condition::SingleAllyTarget,
                ],
            },
            then_effects,
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 23038 如果时间是一朵花（4.7 `Equip/Equip31.json` `Ability23038`）。
///
/// 静态排除项：`CriticalDamageBase`（由 `core/account` 处理）。
/// 优先级：`OnEnterBattle = -80`（`EnterBattle::CharacterBuff`）。
/// 能量回复使用 `RegenerateEnergy`（对应 `ModifySPNew.AddValue`，受充能效率缩放）。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 S1/S5 开场 21 回能、追击 12 回能、全队暴伤光环（含衣匠同步）、阵亡双撤销及自身复活无割裂残留。
fn if_time_were_a_flower(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let team_cd = ctx.pick([0.48, 0.60, 0.72, 0.84, 0.96]);
    let buff = Some(StatusRule {
        kind: StatusKind::Buff,
        dispellable: false,
        chance: None,
    });
    let presage = ctx.register_modifier(
        "presage",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![],
        },
        buff,
    )?;
    let presage_team = ctx.register_modifier(
        "presage_team",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![
                PropertyChange {
                    property: Property::CritDamage,
                    value: num(team_cd),
                },
                PropertyChange {
                    property: Property::ExcludeFromInheritance,
                    value: num(1.0),
                },
            ],
        },
        buff,
    )?;
    ctx.add_opening(vec![
        Effect::RegenerateEnergy {
            amount: num(21.0),
            target: Target::SelfUnit,
        },
        add_mod(&presage, Target::SelfUnit),
        add_mod(&presage_team, Target::TeamAuraRecipients),
    ]);
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::AttackCompleted,
        vec![Effect::Conditional {
            condition: Condition::AttackIncludesFollowUp,
            then_effects: vec![
                Effect::RegenerateEnergy {
                    amount: num(12.0),
                    target: Target::SelfUnit,
                },
                add_mod(&presage, Target::SelfUnit),
                add_mod(&presage_team, Target::TeamAuraRecipients),
            ],
            else_effects: vec![],
        }],
    ));
    for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
        ctx.add_trigger(on_event(
            &owner,
            event,
            None,
            vec![Effect::Conditional {
                condition: has_mod(&presage, Target::SelfUnit),
                then_effects: vec![add_mod(&presage_team, Target::TeamAuraRecipients)],
                else_effects: vec![],
            }],
        ));
    }
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::TurnEnd,
        vec![Effect::Conditional {
            condition: Condition::Not {
                condition: Box::new(has_mod(&presage, Target::SelfUnit)),
            },
            then_effects: vec![revoke_mod(&presage_team)],
            else_effects: vec![],
        }],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::Death,
        vec![revoke_mod(&presage), revoke_mod(&presage_team)],
    ));
    Ok(())
}

/// 21018 舞！舞！舞！（4.7 `Equip/EquipmemtAbility.json` `Ability21018`）。
///
/// 静态排除项：无。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 S1（16%）与 S5（24%）终结技全队行动提前。
fn dance_dance_dance(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let advance = ctx.pick([0.16, 0.18, 0.20, 0.22, 0.24]);
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::ActionEnd,
        vec![Effect::Conditional {
            condition: Condition::ActionKind {
                kind: ActionKind::Ultimate,
            },
            then_effects: vec![Effect::Advance {
                fraction: advance,
                target: Target::AllAllies,
            }],
            else_effects: vec![],
        }],
    ));
    Ok(())
}
