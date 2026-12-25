//! 遐蝶全局增益「月茧」。依据 4.8.0 的 AvatarGlobalBuffConfig（1407）与
//! Avatar_GlobalSkill_Castorice_00_Ability。各玩法共用同一资格规则，账号持有
//! 或本局试用的遐蝶实际参战时启用。救援由参战角色本人响应。
use super::{apply, has, hp, n, not, remove, when, Expr};
use crate::{
    content::prelude::*,
    modifiers::{ModifierDefinition, StackMode},
};
use Target::{ParticipantRoster, SelfUnit};

/// 每位参战角色持有自身来源的监听标记，生命暂时归零时仍可按来源读取。
const READY: ModifierKey = ModifierKey::new("castorice/global/ready");
/// 首次救援后标记整队，等本次行动内的所有致命段结算完再统一收回资格。
const TRIGGERED: ModifierKey = ModifierKey::new("castorice/global/triggered");
/// 一层表示刚获救，两层表示已迎来获救后的第一次自然回合。
const COCOON: ModifierKey = ModifierKey::new("castorice/global/mooncocoon");

fn stacks(key: ModifierKey, count: f64) -> Condition {
    Condition::Compare {
        left: Expr::ModifierStacks {
            id: key.into(),
            target: SelfUnit,
        },
        comparison: Comparison::Equal,
        right: n(count),
    }
}

/// OnLimboWaitHeal 的优先级为 -69，排在角色自救和队友救援之后。
/// 用直接恢复保留一点生命，不计算治疗加成。多段攻击重复致命时维持同一份月茧。
fn rescue() -> Effect {
    when(
        Condition::All {
            conditions: vec![
                stacks(READY, 1.),
                not(Condition::EventFlag {
                    flag: EventFlag::HpConsumption,
                }),
            ],
        },
        vec![
            Effect::RestoreEventHpPoints { amount: 1. },
            when(
                not(has(TRIGGERED, SelfUnit)),
                vec![apply(TRIGGERED, ParticipantRoster)],
            ),
            when(not(has(COCOON, SelfUnit)), vec![apply(COCOON, SelfUnit)]),
        ],
    )
}

/// 同一行动可能击倒多名角色。收尾时任一存活参战者均可代全队收回监听，
/// 包括暂时不可选或已经倒下的队员，复活和切波不会刷新次数。
fn close_window() -> Effect {
    when(
        has(TRIGGERED, SelfUnit),
        [READY, TRIGGERED]
            .into_iter()
            .map(|key| Effect::RemoveModifier {
                id: key.into(),
                target: ParticipantRoster,
                from_any_source: true,
            })
            .collect(),
    )
}

/// DeathTime 在第二次 OnPhase1 执行强制倒下。先清月茧，再允许系统复活。
fn turn_start() -> Effect {
    when(
        has(COCOON, SelfUnit),
        vec![Effect::Conditional {
            condition: stacks(COCOON, 2.),
            then_effects: vec![remove(COCOON, SelfUnit), Effect::ForceDefeatSelf],
            else_effects: vec![apply(COCOON, SelfUnit)],
        }],
    )
}

/// 整队装配完成后调用一次。只给初始参战角色登记监听，排除忆灵与独立战斗事件。
/// 调用方已核对账号持有或试用参战资格，状态名称冲突时拒绝重复安装。
pub(crate) fn install(scene: &mut Scenario) -> Result<(), String> {
    let keys = [READY, TRIGGERED, COCOON];
    if let Some(key) = keys
        .iter()
        .find(|k| scene.mechanics.modifier_id_in_use(k.name()))
    {
        return Err(format!(
            "duplicate Castorice global modifier {}",
            key.name()
        ));
    }
    let owners: Vec<_> = scene.participants().map(|(_, u)| u.id.clone()).collect();
    let m = &mut scene.mechanics;
    for key in keys {
        let definition = ModifierDefinition {
            stack_mode: if key == COCOON {
                StackMode::AddBySource
            } else {
                StackMode::ReplaceGlobal
            },
            max_stacks: if key == COCOON { 2 } else { 1 },
            lifetime: None,
            properties: vec![],
        };
        m.register_modifier(key.name(), definition, None)
            .map_err(|id| format!("duplicate Castorice global modifier {id}"))?;
    }
    for owner in owners {
        let own = |event, effect| Trigger {
            subject: Some(owner.clone()),
            ..Trigger::new(&owner, event, vec![effect])
        };
        m.register_trigger_at(
            priority::EnterBattle::GlobalBuff as i32,
            Trigger::new(
                &owner,
                BattleEvent::BattleStart,
                vec![apply(READY, SelfUnit)],
            ),
        );
        m.register_trigger_at(
            priority::FatalRescue::CastoriceRescue as i32,
            own(BattleEvent::BeforeIncapacitation, rescue()),
        );
        // 场地伤害可能没有对应的行动收尾，下一次行动前也要关闭上一次救援。
        for event in [
            BattleEvent::ActionEnd,
            BattleEvent::ActionStart,
            BattleEvent::TurnStart,
        ] {
            m.register_trigger(Trigger::new(&owner, event, vec![close_window()]));
        }
        m.register_trigger_at(
            priority::PhaseOne::Default as i32,
            own(BattleEvent::TurnStart, turn_start()),
        );
        // 治疗按实际增量判定，覆盖受击后仅余不足一点生命的小数情况。
        // Heal 的主体是治疗者，必须另查接收者。直接恢复生命则由 HpChanged 补查。
        m.register_trigger(Trigger::new(
            &owner,
            BattleEvent::Heal,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventFlag {
                            flag: EventFlag::TargetIsSelf,
                        },
                        has(COCOON, SelfUnit),
                        Condition::Compare {
                            left: Expr::Event {
                                field: EventValue::EffectiveHealing,
                            },
                            comparison: Comparison::Greater,
                            right: n(0.),
                        },
                    ],
                },
                vec![remove(COCOON, SelfUnit)],
            )],
        ));
        m.register_trigger(own(
            BattleEvent::HpChanged,
            when(
                Condition::All {
                    conditions: vec![
                        has(COCOON, SelfUnit),
                        Condition::Compare {
                            left: hp(SelfUnit),
                            comparison: Comparison::Greater,
                            right: n(1.),
                        },
                    ],
                },
                vec![remove(COCOON, SelfUnit)],
            ),
        ));
        m.register_trigger(own(BattleEvent::ShieldGained, remove(COCOON, SelfUnit)));
        m.register_trigger(own(
            BattleEvent::Death,
            remove(COCOON, Target::DefeatedSelf),
        ));
    }
    Ok(())
}
