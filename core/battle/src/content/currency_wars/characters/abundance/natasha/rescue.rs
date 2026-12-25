//! 后台急救。对应 InstantHeal 的 OnListenHPChange 和 OnListenCharacterDie。
use super::{heal, when};
use crate::{
    content::characters::{n, set, var},
    content::prelude::*,
    expression::{Expression as Expr, TargetHealthField},
};
use Target::{ContextTarget, EventTarget};

const CHARGE: VariableKey = VariableKey::new(0, "natasha.back.charge");
const LOCK: VariableKey = VariableKey::new(1, "natasha.back.instant_heal_lock");

/// 读取急救触发时的充能或治疗锁。
fn check(key: VariableKey, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: var(key.name()),
        comparison,
        right: n(value),
    }
}

/// 按已通过上下限检查的增量更新充能。
fn change_charge(amount: f64) -> Effect {
    set(
        CHARGE.name(),
        Expr::Add {
            left: var(CHARGE.name()).into(),
            right: n(amount).into(),
        },
    )
}

/// 生命比例恰好为 30% 也能触发。先扣充能再治疗，期间阻止嵌套损血重复触发。
fn rescue(target: Target, i: usize) -> Effect {
    let health = |field| Expr::TargetHealth { target, field };
    when(
        Condition::All {
            conditions: vec![
                check(LOCK, Comparison::Equal, 0.),
                check(CHARGE, Comparison::GreaterEqual, 1.),
                Condition::Compare {
                    left: health(TargetHealthField::Hp),
                    comparison: Comparison::LessEqual,
                    right: Expr::Multiply {
                        left: health(TargetHealthField::MaxHp).into(),
                        right: n(0.3).into(),
                    },
                },
            ],
        },
        vec![
            set(LOCK.name(), n(1.)),
            change_charge(-1.),
            heal(
                target,
                [0.32, 0.48, 0.64, 0.8][i],
                [800., 1200., 1600., 2000.][i],
            ),
            set(LOCK.name(), n(0.)),
        ],
    )
}

/// 敌人死亡时最多回充至三点。仅从零恢复时复查生命比例最低的前台角色，排除忆灵。
pub(super) fn install(scene: &mut CharacterSetup<'_>, i: usize) -> Result<(), String> {
    scene.set_variable(CHARGE, [1., 1., 2., 2.][i])?;
    scene.set_variable(LOCK, 0.)?;
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::FrontCharacterHpLost,
        vec![rescue(EventTarget, i)],
    ));
    let check_lowest = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RosterRowIncludingUnselectable(BattleRow::Front),
            order: TargetOrder::LowestHpRatio,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![rescue(ContextTarget, i)],
    };
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::EnemyDefeated,
        vec![when(
            check(CHARGE, Comparison::Less, 3.),
            vec![
                change_charge(1.),
                when(check(CHARGE, Comparison::Equal, 1.), vec![check_lowest]),
            ],
        )],
    ));
    Ok(())
}
