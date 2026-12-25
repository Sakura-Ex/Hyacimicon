//! 巡猎命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{
    add_mod, has_mod, num, on_event, on_self, revoke_mod, LightConeInstall, LightConeRegistration,
};
use crate::content::assembly::CharacterPath;
use crate::expression::Expression;
use crate::model::{BattleEvent, Comparison, Condition, Effect, StatusKind, StatusRule, Target};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

pub(super) const ENTRIES: &[LightConeRegistration] = &[LightConeRegistration {
    id: LightConeId::ASHVEIL_SIGNATURE,
    path: CharacterPath::Hunt,
    install: ashveil_signature,
}];

/// 23056 不死途专武（4.7 `Equip/Equip41.json` `Ability23056`）。
///
/// 静态排除项：`CriticalChanceBase`（由 `core/account` 处理）。
/// 优先级：`OnEnterBattle = -80`（`EnterBattle::CharacterBuff`）。
/// 验证状态：由 `tests/light_cones/offensive.rs` 覆盖 S1/S5 攻击与易伤数值、开场与每 4 次追击激活、3 回合过期、换波/`EnemyReinforced` 同步、阵亡双撤销及自身复活无割裂残留。
fn ashveil_signature(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let atk_ratio = ctx.pick([0.40, 0.50, 0.60, 0.70, 0.80]);
    let vuln_val = ctx.pick([0.20, 0.225, 0.25, 0.275, 0.30]);
    let atk = ctx.register_modifier(
        "atk",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties: vec![PropertyChange {
                property: Property::AttackAddedRatio,
                value: num(atk_ratio),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: false,
            chance: None,
        }),
    )?;
    let vuln = ctx.register_modifier(
        "vuln",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::Vulnerability,
                value: num(vuln_val),
            }],
        },
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: false,
            chance: None,
        }),
    )?;
    let fua_count = ctx.set_value("fua_count", 0.0);
    let activate = vec![
        add_mod(&atk, Target::SelfUnit),
        add_mod(&vuln, Target::EnemyAuraRecipients),
    ];
    ctx.add_opening(activate.clone());
    let owner = ctx.owner().to_owned();
    let next = Expression::Add {
        left: Box::new(Expression::VariableOrDefault {
            key: fua_count.clone(),
            default: 0.0,
        }),
        right: Box::new(num(1.0)),
    };
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::AttackCompleted,
        vec![Effect::Conditional {
            condition: Condition::AttackIncludesFollowUp,
            then_effects: vec![
                Effect::SetDynamicValue {
                    key: fua_count.clone(),
                    value: next,
                    target: Target::SelfUnit,
                },
                Effect::Conditional {
                    condition: Condition::Compare {
                        left: Expression::VariableOrDefault {
                            key: fua_count.clone(),
                            default: 0.0,
                        },
                        comparison: Comparison::GreaterEqual,
                        right: num(4.0),
                    },
                    then_effects: {
                        let mut effects = vec![Effect::SetDynamicValue {
                            key: fua_count,
                            value: num(0.0),
                            target: Target::SelfUnit,
                        }];
                        effects.extend(activate);
                        effects
                    },
                    else_effects: vec![],
                },
            ],
            else_effects: vec![],
        }],
    ));
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyEntered,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
    ] {
        ctx.add_trigger(on_event(
            &owner,
            event,
            None,
            vec![Effect::Conditional {
                condition: has_mod(&atk, Target::SelfUnit),
                then_effects: vec![add_mod(&vuln, Target::EnemyAuraRecipients)],
                else_effects: vec![],
            }],
        ));
    }
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::TurnEnd,
        vec![Effect::Conditional {
            condition: Condition::Not {
                condition: Box::new(has_mod(&atk, Target::SelfUnit)),
            },
            then_effects: vec![revoke_mod(&vuln)],
            else_effects: vec![],
        }],
    ));
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::Death,
        vec![revoke_mod(&atk), revoke_mod(&vuln)],
    ));
    Ok(())
}
