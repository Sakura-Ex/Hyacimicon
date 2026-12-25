//! 毁灭命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{
    add_mod, has_mod, num, on_event, on_self, remove_mod, LightConeInstall, LightConeRegistration,
};
use crate::content::assembly::CharacterPath;
use crate::expression::Expression;
use crate::mechanics::attributes::Attribute;
use crate::model::{
    priority, ActionKind, BattleEvent, Comparison, Condition, Effect, EventFlag, EventValue,
    HpCost, StatusKind, StatusRule, Target, Trigger,
};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

pub(super) const ENTRIES: &[LightConeRegistration] = &[
    LightConeRegistration {
        id: LightConeId::SOMETHING_IRREPLACEABLE,
        path: CharacterPath::Destruction,
        install: something_irreplaceable,
    },
    LightConeRegistration {
        id: LightConeId::BRIGHTER_THAN_THE_SUN,
        path: CharacterPath::Destruction,
        install: brighter_than_the_sun,
    },
    LightConeRegistration {
        id: LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH,
        path: CharacterPath::Destruction,
        install: flame_of_blood_blaze_my_path,
    },
    LightConeRegistration {
        id: LightConeId::THUS_BURNS_THE_DAWN,
        path: CharacterPath::Destruction,
        install: thus_burns_the_dawn,
    },
    LightConeRegistration {
        id: LightConeId::ON_THE_FALL_OF_AN_AEON,
        path: CharacterPath::Destruction,
        install: on_the_fall_of_an_aeon,
    },
    LightConeRegistration {
        id: LightConeId::INDELIBLE_PROMISE,
        path: CharacterPath::Destruction,
        install: indelible_promise,
    },
];

/// 23002 无可取代的东西（4.7 `Equip/EquipmemtAbility.json` `Ability23002`）。
///
/// 静态排除项：`AttackAddedRatio`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖 S1/S3/S5 受击与击杀回血及 `MDF_Flag` 回合结束清理。
fn something_irreplaceable(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let heal_ratio = ctx.pick([0.08, 0.09, 0.10, 0.11, 0.12]);
    let dmg_bonus = ctx.pick([0.24, 0.28, 0.32, 0.36, 0.40]);
    let dmg = ctx.register_modifier(
        "dmg",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: num(dmg_bonus),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
    let flag = ctx.set_value("flag", 0.0);
    let owner = ctx.owner().to_owned();
    let trigger_effects = vec![Effect::Conditional {
        condition: Condition::Not {
            condition: Box::new(has_mod(&dmg, Target::SelfUnit)),
        },
        then_effects: vec![
            Effect::Heal {
                scale: crate::model::Scale::Attack,
                ratio: heal_ratio,
                flat: 0.0,
                target: Target::SelfUnit,
            },
            add_mod(&dmg, Target::SelfUnit),
            Effect::SetDynamicValue {
                key: flag.clone(),
                value: num(0.0),
                target: Target::SelfUnit,
            },
        ],
        else_effects: vec![],
    }];
    ctx.add_trigger(on_self(&owner, BattleEvent::Kill, trigger_effects.clone()));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::AfterBeingAttacked,
        trigger_effects,
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::TurnStart,
        vec![Effect::Conditional {
            condition: has_mod(&dmg, Target::SelfUnit),
            then_effects: vec![Effect::SetDynamicValue {
                key: flag.clone(),
                value: num(1.0),
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        }],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::TurnEnd,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    has_mod(&dmg, Target::SelfUnit),
                    Condition::Compare {
                        left: Expression::VariableOrDefault {
                            key: flag.clone(),
                            default: 0.0,
                        },
                        comparison: Comparison::Equal,
                        right: num(1.0),
                    },
                ],
            },
            then_effects: vec![
                remove_mod(&dmg, Target::SelfUnit),
                Effect::SetDynamicValue {
                    key: flag,
                    value: num(0.0),
                    target: Target::SelfUnit,
                },
            ],
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 23015 比阳光更明亮的（4.7 `Equip/EquipmemtAbility.json` `Ability23015`）。
///
/// 静态排除项：`CriticalChanceBase`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖 S1/S5 普攻叠层、2 层上限与攻击/充能效率增益。
fn brighter_than_the_sun(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let atk_ratio = ctx.pick([0.18, 0.21, 0.24, 0.27, 0.30]);
    let err_bonus = ctx.pick([0.06, 0.07, 0.08, 0.09, 0.10]);
    let call = ctx.register_modifier(
        "call",
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 2,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![
                PropertyChange {
                    property: Property::AttackAddedRatio,
                    value: num(atk_ratio),
                },
                PropertyChange {
                    property: Property::Bonus(Attribute::EnergyRegenRate),
                    value: num(err_bonus),
                },
            ],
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
        BattleEvent::BeforeSkillUse,
        vec![Effect::Conditional {
            condition: Condition::ActionKind {
                kind: ActionKind::Basic,
            },
            then_effects: vec![add_mod(&call, Target::SelfUnit)],
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 23039 血火啊，燃烧前路（4.7 `Equip/Equip31.json` `Ability23039`）。
///
/// 静态排除项：`HPAddedRatio`、`HealTakenRatio`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖 S1/S5 ≤500 与 >500 耗血分档、技能自身耗血隔离、1 点保底及动作结束清理。
fn flame_of_blood_blaze_my_path(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let hp_cost = ctx.pick([0.06, 0.065, 0.07, 0.075, 0.08]);
    let base_dmg = ctx.pick([0.30, 0.35, 0.40, 0.45, 0.50]);
    let extra_dmg = ctx.pick([0.30, 0.35, 0.40, 0.45, 0.50]);
    let buff_rule = Some(StatusRule {
        kind: StatusKind::Buff,
        dispellable: false,
        chance: None,
    });
    let base = ctx.register_modifier(
        "base",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: num(base_dmg),
            }],
        },
        buff_rule,
    )?;
    let extra = ctx.register_modifier(
        "extra",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: num(extra_dmg),
            }],
        },
        buff_rule,
    )?;
    let active = ctx.set_value("active", 0.0);
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::BeforeSkillUse,
        vec![Effect::Conditional {
            condition: Condition::Any {
                conditions: vec![
                    Condition::ActionKind {
                        kind: ActionKind::Skill,
                    },
                    Condition::ActionKind {
                        kind: ActionKind::Ultimate,
                    },
                ],
            },
            then_effects: vec![
                Effect::SetDynamicValue {
                    key: active.clone(),
                    value: num(1.0),
                    target: Target::SelfUnit,
                },
                Effect::ConsumeHp {
                    cost: HpCost::Max { ratio: hp_cost },
                    minimum_hp: 1.0,
                    target: Target::SelfUnit,
                },
                Effect::SetDynamicValue {
                    key: active.clone(),
                    value: num(0.0),
                    target: Target::SelfUnit,
                },
                add_mod(&base, Target::SelfUnit),
            ],
            else_effects: vec![],
        }],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::HpConsumed,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::Compare {
                        left: Expression::VariableOrDefault {
                            key: active.clone(),
                            default: 0.0,
                        },
                        comparison: Comparison::Equal,
                        right: num(1.0),
                    },
                    Condition::Compare {
                        left: Expression::Event {
                            field: EventValue::HpConsumed,
                        },
                        comparison: Comparison::Greater,
                        right: num(500.0),
                    },
                ],
            },
            then_effects: vec![add_mod(&extra, Target::SelfUnit)],
            else_effects: vec![],
        }],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::ActionEnd,
        vec![
            remove_mod(&base, Target::SelfUnit),
            remove_mod(&extra, Target::SelfUnit),
            Effect::SetDynamicValue {
                key: active,
                value: num(0.0),
                target: Target::SelfUnit,
            },
        ],
    ));
    Ok(())
}

/// 23044 黎明恰如此燃烧（4.7 `Equip/Equip34.json` `Ability23044`）。
///
/// 静态排除项：`BaseSpeed`（由 `core/account` 处理）。
/// 优先级：`OnEnterBattle = -80`（`EnterBattle::CharacterBuff`），
/// `MEquip_23044_Sub` 移除时机为 `OnPhase1 = 200`（`PhaseOne::BuffTick`）。
/// 对于终结技后进入临时变身实体的角色（如白厄），`enter_form()` 在 `ActionEnd` 前执行，
/// 因此改为在 `BeforeSkillUse` 挂载，使变身实体继承 `blazing_sun` 并保留至本体下次自然回合开始。
/// 验证状态：由 `tests/light_cones/offensive.rs` 与 `tests/light_cones.rs` 覆盖 S1/S5 普通毁灭角色、白厄变身继承及 `TurnStart@200` 优先级顺序。
fn thus_burns_the_dawn(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let def_ignore_val = ctx.pick([0.18, 0.225, 0.27, 0.315, 0.36]);
    let dmg_bonus = ctx.pick([0.60, 0.78, 0.96, 1.14, 1.32]);
    let def_ignore = ctx.register_modifier(
        "def_ignore",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::DefenseIgnore),
                value: num(def_ignore_val),
            }],
        },
        None,
    )?;
    let blazing_sun = ctx.register_modifier(
        "blazing_sun",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: num(dmg_bonus),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
    ctx.add_opening(vec![add_mod(&def_ignore, Target::SelfUnit)]);
    let owner = ctx.owner().to_owned();
    let ult_event = if ctx.setup().has_transformation() {
        BattleEvent::BeforeSkillUse
    } else {
        BattleEvent::ActionEnd
    };
    ctx.add_trigger(on_self(
        &owner,
        ult_event,
        vec![Effect::Conditional {
            condition: Condition::ActionKind {
                kind: ActionKind::Ultimate,
            },
            then_effects: vec![add_mod(&blazing_sun, Target::SelfUnit)],
            else_effects: vec![],
        }],
    ));
    ctx.add_trigger_at(
        priority::PhaseOne::BuffTick as i32,
        Trigger {
            owner: owner.clone(),
            event: BattleEvent::TurnStart,
            subject: Some(owner),
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![remove_mod(&blazing_sun, Target::SelfUnit)],
        },
    );
    Ok(())
}

/// 24000 记一位星神的陨落（4.7 `Equip/EquipmemtAbility.json` `Ability24000`）。
///
/// 静态排除项：无。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖 S1/S5 4 层叠攻与击破增伤数值。
fn on_the_fall_of_an_aeon(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let atk_ratio = ctx.pick([0.08, 0.10, 0.12, 0.14, 0.16]);
    let break_dmg = ctx.pick([0.12, 0.15, 0.18, 0.21, 0.24]);
    let atk = ctx.register_modifier(
        "atk",
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 4,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::AttackAddedRatio,
                value: num(atk_ratio),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
    let dmg = ctx.register_modifier(
        "dmg",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: num(break_dmg),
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
        BattleEvent::AttackStart,
        vec![add_mod(&atk, Target::SelfUnit)],
    ));
    ctx.add_trigger(on_event(
        &owner,
        BattleEvent::Break,
        None,
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::SourceIsSelf,
            },
            then_effects: vec![add_mod(&dmg, Target::SelfUnit)],
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 21042 铭记于心的约定（4.7 `Equip/EquipmemtAbility.json` `Ability21042`）。
///
/// 静态排除项：`BreakDamageAddedRatioBase`（由 `core/account` 处理）。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖 S1/S5 终结技暴击率提升。
fn indelible_promise(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let crit_rate = ctx.pick([0.15, 0.1875, 0.225, 0.2625, 0.30]);
    let cr = ctx.register_modifier(
        "cr",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::CritRate),
                value: num(crit_rate),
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
        BattleEvent::BeforeSkillUse,
        vec![Effect::Conditional {
            condition: Condition::ActionKind {
                kind: ActionKind::Ultimate,
            },
            then_effects: vec![add_mod(&cr, Target::SelfUnit)],
            else_effects: vec![],
        }],
    ));
    Ok(())
}
