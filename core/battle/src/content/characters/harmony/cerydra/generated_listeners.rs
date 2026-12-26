//! 军功持有者施放普攻或战技时，为刻律德菈恢复能量。由 `battle-codegen generate avatar` 生成。
use crate::content::prelude::*;

/// 由前台刻律德菈解锁第三行迹后登记到军功。复制的战技也会独立触发回能。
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
