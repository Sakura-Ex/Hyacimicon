//! 货币战争 4.7 小队词缀与敌方状态。
use crate::{
    expression::Expression as Expr,
    model::{
        BattleEvent, Effect, EventValue, Permission, Scenario, StatusKind, StatusRule, Target,
        Trigger,
    },
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeSet;

const REDUCTION: &str = "permanent_wound.reduction";

impl Scenario {
    /// 用短名注册 cw/status/{id}，返回可供多个动作复用的施加效果。
    pub fn register_status(
        &mut self,
        id: &str,
        definition: ModifierDefinition,
        rule: StatusRule,
        target: Target,
    ) -> Result<Effect, String> {
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return Err(format!("invalid name {id:?}"));
        }
        let id = format!("cw/status/{id}");
        let m = &mut self.mechanics;
        if m.modifier_definitions.contains_key(&id) || m.status_rules.contains_key(&id) {
            return Err(format!("duplicate status {id}"));
        }
        if let Some(chance) = rule.chance {
            chance.validate()?;
        }
        if definition.max_stacks == 0
            || definition
                .lifetime
                .as_ref()
                .is_some_and(|life| life.ticks == 0)
        {
            return Err(format!("invalid stacks or lifetime for {id}"));
        }
        for change in &definition.properties {
            if let (Property::RecoverableHpReduction, Expr::Constant { value }) =
                (&change.property, &change.value)
            {
                if !(0.0..=1.0).contains(value) {
                    return Err(format!("reduction outside [0,1] for {id}"));
                }
            }
        }
        m.status_rules.insert(id.clone(), rule);
        m.modifier_definitions.insert(id.clone(), definition);
        Ok(Effect::AddModifier {
            id,
            target,
            stacks: Expr::Constant { value: 1.0 },
        })
    }

    /// 辅助机械臂「巨掌之间」101401003。击破施加者时解除其拘束。
    pub fn register_restraint(&mut self) -> Result<Effect, String> {
        self.register_status(
            "restraint",
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: Some(Lifetime {
                    event: BattleEvent::Break,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                burn_ratio: None,
                properties: [Permission::Action, Permission::Target]
                    .into_iter()
                    .map(|permission| PropertyChange {
                        property: Property::Restrict(permission),
                        value: Expr::Constant { value: 1.0 },
                    })
                    .collect(),
            },
            StatusRule {
                kind: StatusKind::Control,
                dispellable: false,
                chance: None,
            },
            Target::AbilityTarget,
        )
    }

    /// 「玄气噬身」202303005 全体命中后的噬命。录像显示削减 30%，重复施加按刷新处理。
    pub fn register_life_drain(&mut self) -> Result<Effect, String> {
        self.register_status(
            "life_drain",
            ModifierDefinition {
                stack_mode: StackMode::ReplaceGlobal,
                max_stacks: 1,
                lifetime: None,
                burn_ratio: None,
                properties: vec![PropertyChange {
                    property: Property::RecoverableHpReduction,
                    value: Expr::Constant { value: 0.30 },
                }],
            },
            StatusRule {
                kind: StatusKind::Debuff,
                dispellable: false,
                chance: None,
            },
            Target::AllEnemies,
        )
    }

    /// 永久创伤 affixes-036。组队完成后调用一次，全队通过检查后统一安装。
    pub fn add_permanent_wound(&mut self) -> Result<(), String> {
        if self.allies.is_empty() {
            return Err("team installation requires an affix and at least one ally".into());
        }
        let m = &self.mechanics;
        let mut owners = BTreeSet::new();
        let mut pending = Vec::with_capacity(self.allies.len());
        for (index, unit) in self.participants() {
            let owner = unit.id.as_str();
            if !owners.insert(owner) {
                return Err(format!("duplicate ally {owner:?}"));
            }
            let id = format!("cw/permanent_wound/{owner}/wound");
            if m.modifier_definitions.contains_key(&id)
                || m.dynamic_values
                    .get(owner)
                    .is_some_and(|values| values.contains_key(REDUCTION))
            {
                return Err(format!(
                    "incompatible permanent_wound talent configuration for {owner:?}"
                ));
            }
            pending.push((index, id));
        }

        let m = &mut self.mechanics;
        for (index, id) in pending {
            let owner = self.allies[index].id.as_str();
            m.dynamic_values
                .entry(owner.into())
                .or_default()
                .insert(REDUCTION.into(), 0.0);
            // 累计值以生命点数保存，应用状态时折算为入场上限的比例。
            let reduction = Expr::Variable {
                key: REDUCTION.into(),
            };
            m.modifier_definitions.insert(
                id.clone(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    burn_ratio: None,
                    properties: vec![PropertyChange {
                        property: Property::RecoverableHpReduction,
                        value: Expr::Divide {
                            left: Box::new(reduction.clone()),
                            right: Box::new(Expr::InitialMaxHp),
                        },
                    }],
                },
            );
            let increment = Expr::Multiply {
                left: Box::new(Expr::Event {
                    field: EventValue::HpLoss,
                }),
                right: Box::new(Expr::Constant { value: 0.20 }),
            };
            let cap = Expr::Multiply {
                left: Box::new(Expr::InitialMaxHp),
                right: Box::new(Expr::Constant { value: 0.60 }),
            };
            m.triggers.push(Trigger {
                owner: owner.into(),
                event: BattleEvent::HpLost,
                subject: Some(owner.into()),
                action: None,
                uses: 0,
                expires_on: None,
                duration: 0,
                effects: vec![
                    Effect::SetDynamicValue {
                        key: REDUCTION.into(),
                        value: Expr::Minimum {
                            left: Box::new(Expr::Add {
                                left: Box::new(reduction),
                                right: Box::new(increment),
                            }),
                            right: Box::new(cap),
                        },
                        target: Target::SelfUnit,
                    },
                    Effect::AddModifier {
                        id,
                        target: Target::SelfUnit,
                        stacks: Expr::Constant { value: 1.0 },
                    },
                ],
            });
        }
        Ok(())
    }
}
