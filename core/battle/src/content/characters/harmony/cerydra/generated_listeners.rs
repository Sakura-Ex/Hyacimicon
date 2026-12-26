//! 军功持有者施放普攻或战技时，为刻律德菈恢复能量。由 `battle-codegen generate avatar` 生成。
use super::{kind, n, when, SelfUnit};
use crate::content::prelude::*;

/// 由前台刻律德菈解锁第三行迹后登记到军功。复制的战技也会独立触发回能。
pub(super) fn recover_energy() -> ModifierTrigger {
    ModifierTrigger {
        event: BattleEvent::BeforeSkillUse,
        effects: vec![when(
            Condition::Any {
                conditions: vec![kind(ActionKind::Basic), kind(ActionKind::Skill)],
            },
            vec![Effect::RegenerateEnergy {
                target: SelfUnit,
                amount: n(5.0),
            }],
        )],
    }
}
