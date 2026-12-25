//! 「终结技连播」和「安可！」使用同一组 SkillPC01 规则。
//! 对照前后台 PlayerBoy_40 与 PlayerGirl_40 的 Streamer、StreamerFreeUltraCasting。
use super::{apply, define};
use crate::{
    content::characters::{elation::trailblazer::ULTIMATE, n},
    content::prelude::*,
    expression::Expression as Expr,
};

/// 充能归开拓者所有，转移人气主播时保留余额。
const CHARGE: VariableKey = VariableKey::new(10, "trailblazer_elation/charge");
/// 最新受益者身上的人气主播标记。最后一次充能用尽时移除。
const STREAMER: ModifierKey = ModifierKey::new("trailblazer_elation/streamer");

fn balance() -> Expr {
    Expr::Variable { key: CHARGE.into() }
}

fn set_balance(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: CHARGE.into(),
        value,
        target: Target::SelfUnit,
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn clear() -> Effect {
    Effect::RevokeModifier {
        id: STREAMER.into(),
    }
}

/// 施放终结技后先充能，再按绑定的主目标换标。选中自己时保留原主播。
fn charge(stars: u8) -> Vec<Effect> {
    let next = Expr::Add {
        left: balance().into(),
        right: n(1.).into(),
    };
    vec![
        set_balance(Expr::Minimum {
            left: next.into(),
            right: n(f64::from(stars)).into(),
        }),
        when(
            Condition::Not {
                condition: Condition::AbilityTargetIsSelf.into(),
            },
            vec![clear(), apply(STREAMER, Target::AbilityTarget)],
        ),
    ]
}

/// 在主播的终结技收尾时扣除一点，先清空耗尽的标记，再请求重放。
/// 免费终结技及已有待执行连播的队员跳过本次监听，避免同一次施放连锁消耗多点。引擎负责无法重放时改给额外回合。
fn replay() -> Effect {
    let eligible = Condition::All {
        conditions: vec![
            Condition::ActionKind {
                kind: ActionKind::Ultimate,
            },
            Condition::Not {
                condition: Condition::IsFreeUltimate.into(),
            },
            Condition::Not {
                condition: Condition::HasPendingReplay.into(),
            },
            Condition::EventSourceIsTeammate,
            Condition::HasModifier {
                id: STREAMER.into(),
                target: Target::EventSource,
            },
            Condition::Compare {
                left: balance(),
                comparison: Comparison::GreaterEqual,
                right: n(1.),
            },
        ],
    };
    let remaining = Expr::Subtract {
        left: balance().into(),
        right: n(1.).into(),
    };
    when(
        eligible,
        vec![
            set_balance(remaining),
            when(
                Condition::Compare {
                    left: balance(),
                    comparison: Comparison::Equal,
                    right: n(0.),
                },
                vec![clear()],
            ),
            Effect::ReplayUltimateOrExtraTurn,
        ],
    )
}

/// 两个监听均由开拓者持有。队友换位、倒下或暂时不可选时，旧标记仍可按来源撤回。
pub(super) fn install(scene: &mut CharacterSetup<'_>, stars: u8) -> Result<(), String> {
    scene.set_variable(CHARGE, 0.)?;
    define(scene, STREAMER, vec![])?;
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().to_owned()),
        action: Some(ULTIMATE.into()),
        ..Trigger::new("", BattleEvent::ActionEnd, charge(stars))
    });
    scene.add_trigger(Trigger::new("", BattleEvent::ActionEnd, vec![replay()]));
    Ok(())
}
