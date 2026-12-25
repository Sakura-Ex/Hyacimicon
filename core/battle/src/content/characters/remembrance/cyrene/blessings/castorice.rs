//! 遐蝶的黄金裔祝福。依据 4.8.0 TurnBasedGameData@1d1c113d0 的
//! AvatarServantSkillConfig 1141517 和 Servant_CyreneServant_00_Ability。
//! 终结技扣费前记录溢出，死龙入场时按可选敌人数确定本次晦翼的倍率。
use super::super::{add, listen, mul, not, BASE_ID};
use super::{apply, has, n, set, status, when};
use crate::{
    content::characters::{remembrance::castorice::NEWBUD, var},
    content::prelude::*,
    dynamic_scope::DynamicScope,
    expression::Expression as Expr,
};
use Target::SelfUnit;

/// 持有祝福时，新蕊最多积累到通常上限的两倍。终结技可用门槛保持原值。
pub(crate) const BLESSING: ModifierKey = ModifierKey::new("cyrene.castorice");
/// 每溢出一个百分点所增加的基础倍率。
const RATE: VariableKey = VariableKey::new(14, "cyrene.castorice_rate");
/// 本次死龙每次晦翼弹射的附加倍率。
const BONUS: VariableKey = VariableKey::new(15, "cyrene.castorice_bonus");
/// 仅在入场选人期间使用，随任务帧释放。
const COUNT: VariableKey = VariableKey::new(0, "cyrene.castorice_targets");

/// 由昔涟撤回祝福。覆盖已阵亡或暂离的遐蝶，避免归队后沿用失效的额外容量。
pub(super) fn install(scene: &mut CharacterSetup<'_>) -> Result<(), String> {
    status(scene, BLESSING.name(), vec![], None)?;
    let owner = scene.owner().to_owned();
    let clear = vec![Effect::RemoveModifier {
        id: BLESSING.into(),
        target: Target::ParticipantRoster,
        from_any_source: true,
    }];
    listen(scene, BattleEvent::Death, Some(&owner), clear.clone());
    listen(
        scene,
        BattleEvent::MemospriteExit,
        Some(&format!("{owner}/cyrene")),
        clear,
    );
    Ok(())
}

/// 祝福在指定遐蝶身上生效，已经入场的死龙保留召唤时的倍率。
pub(super) fn grant(target: Target, scale: f64) -> Vec<Effect> {
    vec![
        apply(BLESSING.name(), target),
        set(RATE.name(), 0.0012 * scale, target),
    ]
}

fn write_bonus(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: BONUS.into(),
        value,
        target: SelfUnit,
    }
}

/// 遐蝶支付终结技费用前，传入含溢出的新蕊总量和通常上限，单位均为点。
/// 溢出百分比在脚本容差内贴近整数后向下取整。实际清空新蕊由终结技完成。
pub(crate) fn snapshot(newbud: Expr, maximum: Expr) -> Vec<Effect> {
    let ratio = Expr::Divide {
        left: Expr::Subtract {
            left: newbud.into(),
            right: maximum.clone().into(),
        }
        .into(),
        right: maximum.into(),
    };
    let percent = Expr::Floor {
        value: add(mul(ratio, n(100.)), n(0.00010000006)).into(),
    };
    let overflow = Expr::Maximum {
        left: n(0.).into(),
        right: Expr::Minimum {
            left: percent.into(),
            right: n(100.).into(),
        }
        .into(),
    };
    vec![when(
        has(BLESSING.name(), SelfUnit),
        vec![write_bonus(mul(overflow, var(RATE.name())))],
    )]
}

/// 读取本次晦翼每击增加的生命倍率，在星魂乘算前加到技能倍率上。
/// 死龙传入主人作为目标。未与昔涟同队时，额外倍率为零。
pub(crate) fn bonus(target: Target) -> Expr {
    Expr::TargetVariable {
        target,
        key: BONUS.into(),
        default: 0.,
    }
}

/// 召唤时至多统计三名存活且可选的敌人。目标数不超过两名时，每个百分点的总加成为基础值的三倍。
fn enter() -> Effect {
    let scope = DynamicScope::TaskTemplate;
    let count = Expr::ScopedVariable {
        scope,
        key: COUNT.into(),
    };
    let record = |value| Effect::SetScopedDynamicValue {
        scope,
        key: COUNT.into(),
        value,
    };
    when(
        has(BLESSING.name(), SelfUnit),
        vec![Effect::WithDynamicScope {
            scope,
            effects: vec![
                record(n(0.)),
                Effect::WithTargets {
                    selection: TargetSelection {
                        count: Some(3),
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![record(add(count.clone(), n(1.)))],
                },
                when(
                    Condition::Compare {
                        left: count,
                        comparison: Comparison::LessEqual,
                        right: n(2.),
                    },
                    vec![write_bonus(mul(bonus(SelfUnit), n(3.)))],
                ),
            ],
        }],
    )
}

/// 在遐蝶组装时绑定主人的私有槽和死龙监听。祝福结束时移除额外容量，
/// 保留通常上限以内的新蕊。死龙退场后清空本次快照。
pub(crate) fn bind(
    scene: &mut CharacterSetup<'_>,
    team: &Team,
    maximum: f64,
) -> Result<(), String> {
    let Some((cyrene, _)) = team.base_ids().iter().find(|(_, id)| **id == BASE_ID) else {
        return Ok(());
    };
    scene.set_variable(RATE, 0.)?;
    scene.set_variable(BONUS, 0.)?;
    let dragon = format!("{}/dragon", scene.owner());
    listen(
        scene,
        BattleEvent::MemospriteEnter,
        Some(&dragon),
        vec![enter()],
    );
    listen(
        scene,
        BattleEvent::MemospriteExit,
        Some(&dragon),
        vec![write_bonus(n(0.))],
    );
    // 两人的组装顺序不固定。用已授予的倍率判定是否需要清账，避免依赖祝福移除的先后。
    let expire = when(
        Condition::Compare {
            left: var(RATE.name()),
            comparison: Comparison::Greater,
            right: n(0.),
        },
        vec![
            set(RATE.name(), 0., SelfUnit),
            write_bonus(n(0.)),
            Effect::SetDynamicValue {
                key: NEWBUD.into(),
                target: SelfUnit,
                value: Expr::Minimum {
                    left: var(NEWBUD.name()).into(),
                    right: n(maximum).into(),
                },
            },
        ],
    );
    let owner = scene.owner().to_owned();
    listen(
        scene,
        BattleEvent::Revive,
        Some(&owner),
        vec![when(
            not(has(BLESSING.name(), SelfUnit)),
            vec![expire.clone()],
        )],
    );
    listen(
        scene,
        BattleEvent::Death,
        Some(cyrene),
        vec![expire.clone()],
    );
    listen(
        scene,
        BattleEvent::MemospriteExit,
        Some(&format!("{cyrene}/cyrene")),
        vec![expire],
    );
    Ok(())
}
