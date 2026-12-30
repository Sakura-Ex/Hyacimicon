//! 战技点抵扣和实付共享一次提交。预览按当前状态计算，正式付款取本次选中的实例。
use super::*;

/// 建场时已排除带属性、弱点或链接的抵扣标记。独立叠层只取状态簿中的首件。
pub(in crate::engine) struct Substitute {
    original: ModifierRef,
    amount: u8,
}

impl<F> State<'_, F> {
    pub(in crate::engine) fn skill_point_substitute(
        &self,
        actor: UnitId,
        cost: u8,
    ) -> (u8, Option<Substitute>) {
        let unit = &self.units[actor];
        let Some(id) = unit.spec.actions.choices.substitute else {
            return (cost, None);
        };
        let Some(mark) = unit
            .modifiers
            .instances
            .iter()
            .find(|m| m.link.is_none() && m.is_from(id, actor))
        else {
            return (cost, None);
        };
        let amount = mark.state.stacks.min(u32::from(cost)) as u8;
        let original = ModifierRef::capture(actor, None, mark);
        (cost - amount, Some(Substitute { original, amount }))
    }
}

impl<F: DamageFormula> Writes<'_, '_, F> {
    /// 同批扣清标记和费用。升格失效时先截断好活，字段通知结束后、动作开始前报告标记移除。
    pub(in crate::engine) fn spend_substitute(
        &mut self,
        payment: Option<Substitute>,
    ) -> Result<Option<ModifierId>, String> {
        let Some(Substitute { original, amount }) = payment else {
            return Ok(None);
        };
        let actor = original.id().holder;
        let state = &mut *self.state;
        let marker = original
            .get_mut(state)
            .ok_or("missing skill point substitute")?;
        let key = marker.state.id;
        marker.state.stacks = marker
            .state
            .stacks
            .checked_sub(u32::from(amount))
            .ok_or("insufficient skill point substitute stacks")?;
        let exhausted = marker.state.stacks == 0;
        if exhausted {
            original.remove_from(state, actor, None, |_| {});
        }
        trace!(
            state,
            "modifier_spent",
            actor,
            actor,
            state
                .rules()
                .skill_point_substitutes
                .get(&state.rule_id(actor))
                .map(String::as_str),
            f64::from(amount)
        );
        if exhausted && state.modifier_index.promotion == Some(key) {
            state.sync_banger_caps();
        }
        Ok(exhausted.then_some(key))
    }
}
