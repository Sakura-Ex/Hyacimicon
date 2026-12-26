//! 遗器四件套对穿戴者动作和事件来源的判定。

use super::RelicLoadout;
use crate::model::{ActionKind, BattleEvent, Condition, Effect, Scenario, Target, Trigger, UnitId};

fn when(condition: Condition, effect: Effect) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![effect],
        else_effects: vec![],
    }
}

fn on_action(owner: UnitId, event: BattleEvent, kind: ActionKind, effect: Effect) -> Trigger {
    Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(
            owner,
            event,
            vec![when(Condition::ActionKind { kind }, effect)],
        )
    }
}

impl RelicLoadout<'_> {
    pub(super) fn cavern_triggers(&self, scene: &mut Scenario, owner: UnitId) {
        // 晨昏交界的翔鹰
        if self.counts.get("110") == Some(&4) {
            scene.mechanics.register_trigger(on_action(
                owner,
                BattleEvent::ActionEnd,
                ActionKind::Ultimate,
                Effect::Advance {
                    fraction: 0.25,
                    target: Target::SelfUnit,
                },
            ));
        }
    }
}
