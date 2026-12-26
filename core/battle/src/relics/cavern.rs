//! 遗器四件套对穿戴者动作和事件来源的判定。

use super::{number, require_base, RelicLoadout};
use crate::model::{
    ActionKind, BattleEvent, Condition, Effect, EventFlag, Scenario, Target, Trigger, UnitId,
};
use crate::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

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
    /// 激奏雷电的乐队。战技伤害读取面板前生效，按穿戴者自然回合收尾计时。
    pub(super) fn install_band(&self, scene: &mut Scenario, owner: UnitId) -> Result<(), String> {
        if self.counts.get("109") != Some(&4) {
            return Ok(());
        }
        require_base(scene.mechanics.base_attack.get(&owner), "attack", owner)?;
        let id = format!("relics/{owner}/109");
        scene
            .mechanics
            .register_modifier(
                &id,
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: Some(Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks: 1,
                    }),
                    properties: vec![PropertyChange {
                        property: Property::AttackAddedRatio,
                        value: number(0.20),
                    }],
                },
                None,
            )
            .map_err(|name| format!("duplicate relic modifier {name}"))?;
        scene.mechanics.register_trigger(on_action(
            owner,
            BattleEvent::BeforeSkillUse,
            ActionKind::Skill,
            Effect::AddModifier {
                id,
                stacks: number(1.0),
                target: Target::SelfUnit,
            },
        ));
        Ok(())
    }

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
        // 流星追迹的怪盗。事件主体是被击破者，需同时检查来源与目标阵营。
        if self.counts.get("111") == Some(&4) {
            scene.mechanics.register_trigger(Trigger::new(
                owner,
                BattleEvent::Break,
                vec![when(
                    Condition::All {
                        conditions: vec![
                            Condition::EventFlag {
                                flag: EventFlag::SourceIsSelf,
                            },
                            Condition::Not {
                                condition: Box::new(Condition::EventTargetInTeam),
                            },
                        ],
                    },
                    Effect::RegenerateEnergy {
                        amount: number(3.0),
                        target: Target::SelfUnit,
                    },
                )],
            ));
        }
    }
}
