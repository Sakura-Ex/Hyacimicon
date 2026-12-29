//! 条件和表达式共享主目标。只有正在执行的受控首段能在读取时选敌。
use crate::engine::*;
use crate::expression::{Expression, HitValue};

/// 逐击绑定，不借用外层事件、动作主目标或临时选人结果。
#[derive(Clone, Copy)]
pub(in crate::engine) struct HitContext {
    source: combat::DamageSource,
    pub(in crate::engine) victim: UnitId,
    stacks: u32,
    base_break_effect: f64,
}

impl HitContext {
    pub(in crate::engine) fn unit(self, target: Target) -> Result<UnitId, String> {
        match target {
            Target::SelfUnit => Ok(self.source.actor),
            Target::ContextTarget => Ok(self.victim),
            _ => Err(format!("unsupported hit target {target:?}")),
        }
    }

    pub(in crate::engine) fn read<F: DamageFormula>(
        self,
        state: &State<'_, F>,
        node: &Expression,
    ) -> Result<f64, String> {
        let combat::DamageSource { actor, panel } = self.source;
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
                    DotCount => statuses
                        .instances
                        .iter()
                        .filter(|m| m.dot_element().is_some())
                        .count() as f64,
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
    Hit(&'s State<'a, F>, HitContext),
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
    pub(in crate::engine) fn hit_value(
        &self,
        source: combat::DamageSource,
        victim: UnitId,
        stacks: u32,
        base_break_effect: f64,
        value: &Expression,
    ) -> Result<f64, String> {
        let hit = HitContext {
            source,
            victim,
            stacks,
            base_break_effect,
        };
        ValueContext::Hit(self, hit).evaluate(source.actor, value)
    }

    /// 事件层只读已有绑定，避免监听器替尚未执行的动作抽取目标。
    pub(in crate::engine) fn effect_values<'s>(
        &'s mut self,
        actor: UnitId,
        action: EffectOrigin<'s>,
    ) -> ValueContext<'s, 'a, F> {
        if self.controlled_opening_pending && self.event_depth == 0 {
            ValueContext::Opening(self, actor, action)
        } else {
            ValueContext::Query(self)
        }
    }
}

impl<F: DamageFormula> ValueContext<'_, '_, F> {
    /// 同一表达式或短路条件树的后续读取复用第一次选择。
    pub(in crate::engine) fn ability_target(&mut self) -> Result<Option<UnitId>, String> {
        if let Self::Opening(state, actor, action) = self {
            if state.controlled_opening_pending {
                state.bind_controlled_primary(*actor, *action)?;
            }
        }
        Ok(self.bound_target)
    }
}
