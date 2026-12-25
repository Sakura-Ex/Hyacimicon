//! 丰饶命途光锥动态被动（4.7 `TurnBasedGameData@dfdfe3337`）。
use crate::content::assembly::LightConeId;

use super::{num, on_self, LightConeInstall, LightConeRegistration};
use crate::content::assembly::CharacterPath;
use crate::expression::Expression;
use crate::model::{
    BattleEvent, Comparison, Condition, Effect, Target, TargetArea, TargetOrder, TargetSelection,
    TargetSide,
};

pub(super) const ENTRIES: &[LightConeRegistration] = &[LightConeRegistration {
    id: LightConeId::QUID_PRO_QUO,
    path: CharacterPath::Abundance,
    install: quid_pro_quo,
}];

/// 21021 等价交换（4.7 `Equip/EquipmemtAbility.json` `Ability21021`）。
///
/// 静态排除项：无。
/// 能量回复使用 `RegenerateEnergy`（对应 `ModifySPNew.AddValue`，受目标充能效率缩放）。
/// `TargetOrder::Random` 且 `count: None` 在引擎中对全部候选均匀洗牌，配合 `done` 标记实现等概率单选。
/// 验证状态：由 `tests/light_cones/support.rs` 覆盖跳过自身、≥50% 能量与零上限队友的随机充能（含 ERR 缩放）。
fn quid_pro_quo(ctx: &mut LightConeInstall<'_, '_>) -> Result<(), String> {
    let energy = ctx.pick([8.0, 10.0, 12.0, 14.0, 16.0]);
    let done = ctx.set_value("done", 0.0);
    let owner = ctx.owner().to_owned();
    ctx.add_trigger(on_self(
        &owner,
        BattleEvent::TurnStart,
        vec![
            Effect::SetDynamicValue {
                key: done.clone(),
                value: num(0.0),
                target: Target::SelfUnit,
            },
            Effect::WithTargets {
                selection: TargetSelection {
                    side: TargetSide::Friendly,
                    area: TargetArea::All,
                    exclude_self: true,
                    order: TargetOrder::Random,
                    count: None,
                    repeat: false,
                },
                effects: vec![Effect::Conditional {
                    condition: Condition::All {
                        conditions: vec![
                            Condition::Compare {
                                left: Expression::VariableOrDefault {
                                    key: done.clone(),
                                    default: 0.0,
                                },
                                comparison: Comparison::Equal,
                                right: num(0.0),
                            },
                            Condition::Compare {
                                left: Expression::TargetMaxEnergy {
                                    target: Target::ContextTarget,
                                },
                                comparison: Comparison::Greater,
                                right: num(0.0),
                            },
                            Condition::Compare {
                                left: Expression::TargetEnergy {
                                    target: Target::ContextTarget,
                                },
                                comparison: Comparison::Less,
                                right: Expression::Multiply {
                                    left: Box::new(num(0.5)),
                                    right: Box::new(Expression::TargetMaxEnergy {
                                        target: Target::ContextTarget,
                                    }),
                                },
                            },
                        ],
                    },
                    then_effects: vec![
                        Effect::RegenerateEnergy {
                            amount: num(energy),
                            target: Target::ContextTarget,
                        },
                        Effect::SetDynamicValue {
                            key: done,
                            value: num(1.0),
                            target: Target::SelfUnit,
                        },
                    ],
                    else_effects: vec![],
                }],
            },
        ],
    ));
    Ok(())
}
