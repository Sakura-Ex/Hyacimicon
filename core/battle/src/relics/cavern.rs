//! 遗器四件套对穿戴者动作和事件来源的判定。

use super::{
    number, on_owner, personal_buff, require_base, share_with_memosprite, when, RelicLoadout,
};
use crate::mechanics::attributes::Attribute;
use crate::model::{
    ActionKind, BattleEvent, Condition, Effect, EventFlag, Scenario, Target, Trigger, UnitId,
};
use crate::modifiers::{Lifetime, Property, PropertyChange, TickUnit};

fn on_action(owner: UnitId, event: BattleEvent, kind: ActionKind, effect: Effect) -> Trigger {
    on_owner(owner, event, when(Condition::ActionKind { kind }, effect))
}

/// 同一攻击可以分组收尾。整次攻击结束时，按累计命中名单给受击者加一次。
fn on_attacked(owner: UnitId, effect: Effect) -> Trigger {
    let hit = Condition::All {
        conditions: vec![Condition::AttackHitSelf, Condition::AttackFromOtherUnit],
    };
    Trigger::new(owner, BattleEvent::AttackCompleted, vec![when(hit, effect)])
}

impl RelicLoadout<'_> {
    pub(super) fn install_cavern_buff(
        &self,
        scene: &mut Scenario,
        wearer: usize,
    ) -> Result<(), String> {
        let owner = scene.allies[wearer].id;
        // 诗人只看入战前的速度，账号已经扣除了四件套的减速。
        if self.counts.get("124") == Some(&4) {
            let speed = scene.allies[wearer].stats.speed;
            let rate = if speed < 95.0 {
                0.32
            } else if speed < 110.0 {
                0.20
            } else {
                return Ok(());
            };
            return share_with_memosprite(
                scene,
                owner,
                format!("relics/{owner}/124"),
                PropertyChange {
                    property: Property::Bonus(Attribute::CritRate),
                    value: number(rate),
                },
            );
        }
        // 莳者分别监听整次受击和我方主动耗血。耗血事件只在实际支付生命时发出。
        if self.counts.get("113") == Some(&4) {
            let stack = personal_buff(
                scene,
                format!("relics/{owner}/113"),
                Property::Bonus(Attribute::CritRate),
                number(0.08),
                2,
                Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
            )?;
            scene
                .mechanics
                .register_trigger(on_attacked(owner, stack.clone()));
            scene.mechanics.register_trigger(on_owner(
                owner,
                BattleEvent::HpConsumed,
                when(Condition::EventSourceInTeam, stack),
            ));
            return Ok(());
        }
        // 拳王按整次攻击收尾加层，多段命中合计一次。出手和受击共用五层上限。
        if self.counts.get("105") == Some(&4) {
            require_base(scene.mechanics.base_attack.get(&owner), "attack", owner)?;
            let stack = personal_buff(
                scene,
                format!("relics/{owner}/105"),
                Property::AttackAddedRatio,
                number(0.05),
                5,
                None,
            )?;
            scene.mechanics.register_trigger(on_owner(
                owner,
                BattleEvent::AttackCompleted,
                stack.clone(),
            ));
            scene.mechanics.register_trigger(on_attacked(owner, stack));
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
        let buff = personal_buff(
            scene,
            format!("relics/{owner}/{set}"),
            property,
            number(amount),
            1,
            Some(lifetime),
        )?;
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
