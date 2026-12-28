//! 条件和表达式共享主目标。只有正在执行的受控首段能在读取时选敌。
use crate::engine::*;

/// 求值单位可能是接收者或借用的面板，主目标始终由发起效果的动作槽绑定。
pub(in crate::engine) enum ValueContext<'s, 'a, F> {
    Query(&'s State<'a, F>),
    Opening(&'s mut State<'a, F>, UnitId, EffectOrigin<'s>),
}

impl<'a, F> std::ops::Deref for ValueContext<'_, 'a, F> {
    type Target = State<'a, F>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Query(state) => state,
            Self::Opening(state, ..) => state,
        }
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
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
