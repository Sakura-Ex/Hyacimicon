//! 条件和表达式共享主目标。只有正在执行的受控首段能在读取时选敌。
use super::TargetValidity;
use crate::engine::*;
use crate::expression::{Expression, HitValue, SkillProperty, SkillSelector};

/// 逐击绑定，不借用外层事件、动作主目标或临时选人结果。
#[derive(Clone, Copy)]
pub(in crate::engine) struct HitValues {
    pub(in crate::engine) source: combat::DamageSource,
    pub(in crate::engine) victim: UnitId,
    pub(in crate::engine) stacks: u32,
    pub(in crate::engine) base_break_effect: f64,
}

impl HitValues {
    pub(in crate::engine) fn unit(self, target: Target) -> Result<UnitId, String> {
        match target {
            Target::SelfUnit => Ok(self.source.actor()),
            Target::ContextTarget => Ok(self.victim),
            _ => Err(format!("unsupported hit target {target:?}")),
        }
    }

    pub(in crate::engine) fn read<F: DamageFormula>(
        self,
        state: &State<'_, F>,
        node: &Expression,
    ) -> Result<f64, String> {
        let (actor, panel) = (self.source.actor(), self.source.panel());
        match node {
            // 属性转化走普通表达式入口，不能回读命中加成。沿用属性自身的循环检查。
            Expression::Attribute { stat, .. } => match stat {
                Attribute::Speed | Attribute::CritDamage => state.evaluate(panel, node),
                Attribute::BreakEffect => Ok(self.base_break_effect + state.evaluate(panel, node)?),
                _ => Err(format!("unsupported hit attribute {stat:?}")),
            },
            Expression::Event { .. } => Err("events unavailable in hit bonus".into()),
            Expression::Hit { field } => {
                let statuses = &state.units[self.victim].modifiers;
                use HitValue::*;
                Ok(match *field {
                    Stacks => f64::from(self.stacks),
                    DebuffCount => state.debuff_count(self.victim) as f64,
                    DotCount => statuses.dots().count() as f64,
                    Imprisoned => f64::from(statuses.instances.iter().any(|m| m.imprisoned())),
                    DefenseDown => f64::from(statuses.defense_down()),
                    MarkedByAttacker(group) => f64::from(
                        statuses
                            .group(group)
                            .is_some_and(|m| m.state.source == actor),
                    ),
                    WeaknessByAttacker => f64::from(
                        statuses
                            .instances_from(Some(actor))
                            .any(|m| !state.modifier_index[m.state.id].weaknesses.is_empty()),
                    ),
                })
            }
            _ => Err("unsupported target expression in hit bonus".into()),
        }
    }
}

/// 求值单位可能是接收者或借用的面板，主目标始终由发起效果的动作槽绑定。
pub(in crate::engine) enum ValueContext<'s, 'a, F> {
    Query(&'s State<'a, F>),
    Opening(&'s mut State<'a, F>, UnitId, EffectOrigin<'s>),
    Hit(&'s State<'a, F>, HitValues),
}

impl<'a, F> std::ops::Deref for ValueContext<'_, 'a, F> {
    type Target = State<'a, F>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Query(state) | Self::Hit(state, _) => state,
            Self::Opening(state, ..) => state,
        }
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 具名技能随目标换表重新查找。当前施放保留原槽，避免同名动作或换表改变读取结果。
    pub(in crate::engine) fn skill_property(
        &self,
        actor: UnitId,
        skill: &SkillSelector,
        property: SkillProperty,
    ) -> Result<f64, String> {
        let (slot, action) = match skill {
            SkillSelector::Named(name) => {
                if self.listeners.names.blank(name) {
                    return Err("skill name must not be blank".into());
                }
                let table = self.action_table(actor);
                match *table.named(name) {
                    [slot] => {
                        let selected = self.units[actor].mapped_slot(slot);
                        (selected, table.get(selected))
                    }
                    [] => return Err(format!("missing skill {name:?} on {actor}")),
                    _ => return Err(format!("ambiguous skill {name:?} on {actor}")),
                }
            }
            SkillSelector::Current => {
                let active = self
                    .caster_action(actor)
                    .ok_or_else(|| format!("no current skill for {actor}"))?;
                let slot = active
                    .source
                    .slot()
                    .ok_or_else(|| format!("current action has no skill slot for {actor}"))?;
                (slot, active.definition)
            }
        };
        let price = self.units[actor].price(action);
        Ok(match property {
            SkillProperty::SlotIndex => slot.0 as f64,
            SkillProperty::SkillPointCost => f64::from(
                self.sp_payment(actor, action, CastMode::Normal, price.points)
                    .0,
            ),
            SkillProperty::EnergyCost => price.energy,
        })
    }

    pub(in crate::engine) fn effect_binding(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        validity: TargetValidity,
    ) -> Result<Option<UnitId>, String> {
        self.effect_values(actor, action).resolve_binding(
            actor,
            target,
            BindingUse::Effect(action, validity),
        )
    }

    /// 事件层只读已有绑定，避免监听器替尚未执行的动作抽取目标。
    pub(in crate::engine) fn effect_values<'s>(
        &'s mut self,
        actor: UnitId,
        action: EffectOrigin<'s>,
    ) -> ValueContext<'s, 'a, F> {
        if self.controlled_opening().pending() && self.event_depth == 0 {
            ValueContext::Opening(self, actor, action)
        } else {
            ValueContext::Query(self)
        }
    }
}

/// 条件可以读取已经失效的实例标识，实际效果须按落点用途复查资格。
enum BindingUse<'a> {
    Inspect(Option<&'a str>),
    Effect(EffectOrigin<'a>, TargetValidity),
}

impl<F: DamageFormula> ValueContext<'_, '_, F> {
    /// 只在读取动作主目标或其忆灵时绑定。条件可指定检查名来拒绝非单体选择器。
    pub(in crate::engine) fn unit_binding(
        &mut self,
        owner: UnitId,
        target: Target,
        check: Option<&str>,
    ) -> Result<Option<UnitId>, String> {
        self.resolve_binding(owner, target, BindingUse::Inspect(check))
    }

    fn resolve_binding(
        &mut self,
        owner: UnitId,
        target: Target,
        usage: BindingUse<'_>,
    ) -> Result<Option<UnitId>, String> {
        let id = match target {
            Target::SelfUnit => Some(owner),
            Target::OwnedMemosprite => self.owned_memosprite(owner),
            Target::MemospriteOwner => self.memosprite_owner(owner),
            Target::EnemySummoner => self.enemy_summoner(owner),
            Target::ActionCaster => self.action_caster(),
            Target::SkillTrigger => self.cast.skill.as_ref().map(|s| s.trigger),
            Target::SkillAttacker => self.cast.skill.as_ref().map(|s| s.attacker),
            Target::SkillPrimary => self
                .cast
                .skill
                .as_ref()
                .and_then(|s| s.primary)
                .filter(|life| life.same_life(self))
                .map(state::UnitLife::id),
            Target::InsertRequester => self
                .cast
                .insert
                .as_ref()
                .map(|i| i.requester)
                .filter(|life| life.same_life(self))
                .map(state::UnitLife::id),
            Target::InsertAttacker => self
                .cast
                .insert
                .as_ref()
                .and_then(|i| i.attacker)
                .filter(|life| life.same_life(self))
                .map(state::UnitLife::id),
            Target::InsertPrimary => self
                .cast
                .insert
                .as_ref()
                .and_then(|i| i.primary)
                .filter(|life| life.same_life(self))
                .map(state::UnitLife::id),
            Target::AbilityTarget | Target::AbilityTargetMemosprite => {
                let bound = self.ability_target()?;
                // 先核对技能选中的主人，再取其当前忆灵。
                let primary = match usage {
                    BindingUse::Inspect(_) => bound,
                    BindingUse::Effect(action, validity) => {
                        self.effect_primary(owner, action, validity)
                    }
                };
                return Ok(if target == Target::AbilityTarget {
                    primary
                } else {
                    primary.and_then(|i| self.owned_memosprite(i))
                });
            }
            Target::ContextTarget => {
                let scope = self.target_context();
                let context = scope.target;
                if context.is_none() && scope.frame.is_some() {
                    return Ok(None);
                }
                if let BindingUse::Effect(action, validity) = usage {
                    let id = context.ok_or("context target used outside a retarget scope")?;
                    return Ok(self
                        .context_target_valid(owner, action, id, validity)
                        .then_some(id));
                }
                return Ok(context);
            }
            Target::EventSource => self.event.source.and_then(Source::unit),
            Target::EventTarget => self.event.target,
            _ => {
                let check = match usage {
                    BindingUse::Inspect(None) => return Ok(None),
                    BindingUse::Inspect(Some(name)) => name,
                    BindingUse::Effect(..) => "effect",
                };
                return Err(format!("unsupported {check} target {target:?}"));
            }
        };
        Ok(match usage {
            BindingUse::Inspect(_) => id,
            BindingUse::Effect(..) => id.filter(|&i| self.units[i].alive()),
        })
    }

    /// 同一表达式或短路条件树的后续读取复用第一次选择。
    pub(in crate::engine) fn ability_target(&mut self) -> Result<Option<UnitId>, String> {
        if let Self::Opening(state, actor, action) = self {
            state.bind_controlled_primary(*actor, *action)?;
        }
        Ok(self.bound_target())
    }
}
