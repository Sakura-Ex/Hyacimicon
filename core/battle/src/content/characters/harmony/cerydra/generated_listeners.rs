//! 角色监听器及其挂载的父修饰器。
use crate::content::prelude::*;
/// 登记此回调的父修饰器。
pub(super) const RECOVER_ENERGY_PARENT: ModifierKey = super::generated_keys::MERIT;
/// 构造安装时登记的触发器。
pub(super) fn recover_energy() -> ModifierTrigger {
    ModifierTrigger {
        event: BattleEvent::BeforeSkillUse,
        effects: vec![crate::content::characters::support::when(
            Condition::Any {
                conditions: vec![
                    Condition::ActionKind {
                        kind: ActionKind::Basic,
                    },
                    Condition::ActionKind {
                        kind: ActionKind::Skill,
                    },
                ],
            },
            vec![Effect::RegenerateEnergy {
                target: Target::SelfUnit,
                amount: crate::content::characters::n(5.0),
            }],
        )],
    }
}
