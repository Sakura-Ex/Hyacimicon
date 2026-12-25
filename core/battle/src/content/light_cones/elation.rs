//! 欢愉命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{
    add_mod, has_mod, num, on_event, on_self, revoke_mod, LightConeInstall, LightConeRegistration,
};
use crate::content::assembly::CharacterPath;
use crate::mechanics::attributes::Attribute;
use crate::model::{
    priority, ActionKind, BattleEvent, Condition, Effect, StatusKind, StatusRule, Target, Trigger,
};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

const AHA_BASE_ID: u32 = 1511;

pub(super) const ENTRIES: &[LightConeRegistration] = &[
    LightConeRegistration {
        id: LightConeId::ELATION_HERTA_SHOP,
        path: CharacterPath::Elation,
        install: elation_herta_shop,
    },
    LightConeRegistration {
        id: LightConeId::ELATION_EVENT,
        path: CharacterPath::Elation,
        install: elation_event,
    },
    LightConeRegistration {
        id: LightConeId::YAO_GUANG_SIGNATURE,
        path: CharacterPath::Elation,
        install: yao_guang_signature,
    },
];

/// 24006 黑塔商店欢愉五星（4.7 `Equip/Equip41.json` `Ability24006`）。
///
/// 静态排除项：`AttackAddedRatio`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 S1/S5 单体友方战技/终结技欢愉度增益、2 回合过期与群体反例。
fn elation_herta_shop(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let elation_val = ctx.pick([0.12, 0.15, 0.18, 0.21, 0.24]);
    let elation = ctx.register_modifier(
        "elation",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::Elation),
                value: num(elation_val),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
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
            then_effects: vec![add_mod(&elation, Target::AbilityTarget)],
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 22009 欢愉活动四星（4.7 `Equip/Equip47.json` `Ability22009`）。
///
/// 静态排除项：无。
/// 优先级：`OnEnterBattle = -80`（`EnterBattle::CharacterBuff`）。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 S1/S5 按队内欢愉人数与阿哈在场计算的暴伤加成、阵亡撤销与自身复活重挂。
fn elation_event(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let per_elation = ctx.pick([0.06, 0.07, 0.08, 0.09, 0.10]);
    let aha_bonus = ctx.pick([0.12, 0.14, 0.16, 0.18, 0.20]);
    let elation_count = ctx
        .team()
        .paths
        .values()
        .filter(|&&p| p == CharacterPath::Elation)
        .count() as f64;
    let has_aha = ctx.team().base_ids().values().any(|&id| id == AHA_BASE_ID);
    let total_cd = elation_count * per_elation + if has_aha { aha_bonus } else { 0.0 };
    let cd = ctx.register_modifier(
        "cd",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::CritDamage,
                value: num(total_cd),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: false,
            chance: None,
        }),
    )?;
    if total_cd > 0.0 {
        ctx.add_opening(vec![add_mod(&cd, Target::SelfUnit)]);
    }
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(&owner, BattleEvent::Death, vec![revoke_mod(&cd)]));
    if total_cd > 0.0 {
        ctx.add_trigger(on_self(
            &owner,
            BattleEvent::Revive,
            vec![add_mod(&cd, Target::SelfUnit)],
        ));
    }
    Ok(())
}

/// 23054 爻光专武（4.7 `Equip/Equip40.json` `Ability23054`）。
///
/// 静态排除项：`SpeedAddedRatio`（由 `core/account` 处理）。
/// 优先级：`OnEnterBattle = -80`（`EnterBattle::CharacterBuff`），后续波次亦沿用 `-80`。
/// 能量回复使用 `DynamicEnergy`（对应 `ModifySPNew.FixedAddValue`，不受充能效率缩放）。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖 S1/S5 开场与第二波固定 15 回能、充能效率增益、全队双暴光环（含衣匠不双算与真实终结技刷新）、阵亡双撤销及自身复活无割裂残留。
fn yao_guang_signature(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let team_cr = ctx.pick([0.10, 0.11, 0.12, 0.13, 0.14]);
    let team_cd = ctx.pick([0.30, 0.375, 0.45, 0.525, 0.60]);
    let err_bonus = ctx.pick([0.12, 0.14, 0.16, 0.18, 0.20]);
    let buff = Some(StatusRule {
        kind: StatusKind::Buff,
        dispellable: false,
        chance: None,
    });
    let aura = ctx.register_modifier(
        "aura",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::EnergyRegenRate),
                value: num(err_bonus),
            }],
        },
        buff,
    )?;
    let team_crit = ctx.register_modifier(
        "team_crit",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![
                PropertyChange {
                    property: Property::Bonus(Attribute::CritRate),
                    value: num(team_cr),
                },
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
        add_mod(&aura, Target::SelfUnit),
        add_mod(&team_crit, Target::TeamAuraRecipients),
        Effect::DynamicEnergy {
            amount: num(15.0),
            target: Target::SelfUnit,
        },
    ]);
    let owner = ctx.owner().to_owned();
    ctx.add_trigger_at(
        priority::EnterBattle::CharacterBuff as i32,
        Trigger {
            owner: owner.clone(),
            event: BattleEvent::WaveStart,
            subject: None,
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Conditional {
                condition: Condition::AfterFirstWave,
                then_effects: vec![Effect::DynamicEnergy {
                    amount: num(15.0),
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        },
    );
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::BeforeSkillUse,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::ActionKind {
                        kind: ActionKind::Ultimate,
                    },
                    Condition::Any {
                        conditions: vec![Condition::SingleAllyTarget, Condition::SkillTargetsSelf],
                    },
                ],
            },
            then_effects: vec![
                add_mod(&aura, Target::SelfUnit),
                add_mod(&team_crit, Target::TeamAuraRecipients),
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
                condition: has_mod(&aura, Target::SelfUnit),
                then_effects: vec![add_mod(&team_crit, Target::TeamAuraRecipients)],
                else_effects: vec![],
            }],
        ));
    }
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::TurnEnd,
        vec![Effect::Conditional {
            condition: Condition::Not {
                condition: Box::new(has_mod(&aura, Target::SelfUnit)),
            },
            then_effects: vec![revoke_mod(&team_crit)],
            else_effects: vec![],
        }],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::Death,
        vec![revoke_mod(&aura), revoke_mod(&team_crit)],
    ));
    Ok(())
}
