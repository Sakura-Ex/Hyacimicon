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

fn on_owner(owner: UnitId, event: BattleEvent, effect: Effect) -> Trigger {
    Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, event, vec![effect])
    }
}

fn on_action(owner: UnitId, event: BattleEvent, kind: ActionKind, effect: Effect) -> Trigger {
    on_owner(owner, event, when(Condition::ActionKind { kind }, effect))
}

/// 登记穿戴者自身的属性增益。单层效果刷新，多层效果按同一施加者累计。
fn personal_buff(
    scene: &mut Scenario,
    owner: UnitId,
    set: &str,
    property: Property,
    amount: f64,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
) -> Result<Effect, String> {
    let id = format!("relics/{owner}/{set}");
    let definition = ModifierDefinition {
        stack_mode: if max_stacks == 1 {
            StackMode::ReplaceBySource
        } else {
            StackMode::AddBySource
        },
        max_stacks,
        lifetime,
        properties: vec![PropertyChange {
            property,
            value: number(amount),
        }],
    };
    scene
        .mechanics
        .register_modifier(&id, definition, None)
        .map_err(|name| format!("duplicate relic modifier {name}"))?;
    Ok(Effect::AddModifier {
        id,
        stacks: number(1.0),
        target: Target::SelfUnit,
    })
}

impl RelicLoadout<'_> {
    pub(super) fn install_cavern_buff(
        &self,
        scene: &mut Scenario,
        owner: UnitId,
    ) -> Result<(), String> {
        // 拳王按整次攻击收尾加层，多段命中合计一次。出手和受击共用五层上限。
        if self.counts.get("105") == Some(&4) {
            require_base(scene.mechanics.base_attack.get(&owner), "attack", owner)?;
            let stack = personal_buff(
                scene,
                owner,
                "105",
                Property::AttackAddedRatio,
                0.05,
                5,
                None,
            )?;
            for event in [BattleEvent::AfterAttack, BattleEvent::AfterBeingAttacked] {
                scene
                    .mechanics
                    .register_trigger(on_owner(owner, event, stack.clone()));
            }
            return Ok(());
        }
        // 乐队和猎人都在施放前生效，按穿戴者自然回合收尾计时。
        let (set, kind, property, amount, ticks) = if self.counts.get("109") == Some(&4) {
            require_base(scene.mechanics.base_attack.get(&owner), "attack", owner)?;
            (
                "109",
                ActionKind::Skill,
                Property::AttackAddedRatio,
                0.20,
                1,
            )
        } else if self.counts.get("104") == Some(&4) {
            ("104", ActionKind::Ultimate, Property::CritDamage, 0.25, 2)
        } else {
            return Ok(());
        };
        let lifetime = Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        };
        let buff = personal_buff(scene, owner, set, property, amount, 1, Some(lifetime))?;
        scene
            .mechanics
            .register_trigger(on_action(owner, BattleEvent::BeforeSkillUse, kind, buff));
        Ok(())
    }

    pub(super) fn cavern_triggers(&self, scene: &mut Scenario, owner: UnitId) {
        // 戍卫风雪的铁卫。治疗和回能共用同一次半血判定。
        if self.counts.get("106") == Some(&4) {
            use crate::expression::{Expression, TargetHealthField};
            scene.mechanics.register_trigger(on_owner(
                owner,
                BattleEvent::TurnStart,
                Effect::Conditional {
                    condition: Condition::Compare {
                        left: Expression::TargetHealth {
                            target: Target::SelfUnit,
                            field: TargetHealthField::Hp,
                        },
                        comparison: crate::model::Comparison::LessEqual,
                        right: Expression::Multiply {
                            left: Box::new(Expression::MaxHp),
                            right: Box::new(number(0.5)),
                        },
                    },
                    then_effects: vec![
                        Effect::Heal {
                            scale: crate::model::Scale::MaxHp,
                            ratio: 0.08,
                            flat: 0.,
                            target: Target::SelfUnit,
                        },
                        Effect::RegenerateEnergy {
                            amount: number(5.),
                            target: Target::SelfUnit,
                        },
                    ],
                    else_effects: vec![],
                },
            ));
        }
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
