//! 观测和回放的弱点集合。战斗查询仍直接读取当前状态。
use super::*;
use crate::weakness::WeaknessState;

// 每种元素占一位。临时比较保留精确集合，公开观测仍用有序集合。
fn element_mask(elements: impl Iterator<Item = Element>) -> u8 {
    const _: () = assert!(Element::ALL.len() <= u8::BITS as usize);
    elements.fold(0, |mask, element| mask | (1 << element as u8))
}

impl<F: DamageFormula> State<'_, F> {
    /// 合并给定的自然弱点、实时植入与全属性覆盖。选敌可传空切片，削韧先校验必需输入。
    pub(in crate::engine) fn matches_weakness(
        &self,
        target: UnitId,
        element: Element,
        natural: &[Element],
    ) -> bool {
        natural.contains(&element) || self.attached_weaknesses(target).any(|e| e == element)
    }

    /// 自然弱点随入场实例固定，仅附加弱点发生变化时重建观测。
    pub(in crate::engine) fn refresh_weaknesses(
        &self,
        owner: UnitId,
        out: &mut Option<WeaknessState>,
    ) {
        if let Some(previous) = out {
            if element_mask(previous.attached.iter().copied()) != self.attached_mask(owner) {
                *out = self.weakness_state(owner);
            }
        }
    }

    pub(in crate::engine) fn weakness_state(&self, owner: UnitId) -> Option<WeaknessState> {
        let natural = self
            .input
            .mechanics
            .natural_weaknesses
            .get(&self.units[owner.index()].spec.rule_id)
            .map(|elements| elements.as_slice())
            .or_else(|| self.weakness_override(owner).is_some().then_some(&[][..]))?;
        Some(WeaknessState::compose(
            natural,
            self.attached_weaknesses(owner),
        ))
    }

    pub(super) fn attached_mask(&self, owner: UnitId) -> u8 {
        element_mask(self.attached_weaknesses(owner))
    }

    pub(super) fn attached_weaknesses(&self, owner: UnitId) -> impl Iterator<Item = Element> + '_ {
        self.units[owner.index()]
            .modifiers
            .instances
            .iter()
            .flat_map(move |instance| {
                self.modifier_index[instance.state.id]
                    .weaknesses
                    .iter()
                    .copied()
            })
            .chain(
                self.form
                    .as_ref()
                    .filter(move |_| !self.units[owner.index()].ally)
                    .map(|f| f.rule.weakness),
            )
            .chain(
                Element::ALL
                    .iter()
                    .copied()
                    .filter(move |_| self.weakness_override(owner).is_some()),
            )
    }
}

#[cfg(feature = "diagnostics")]
impl<F: DamageFormula> State<'_, F> {
    pub(super) fn record_weakness_change(
        &mut self,
        owner: UnitId,
        before: u8,
        action: Option<crate::engine::EffectOrigin<'_>>,
    ) {
        let after = self.attached_mask(owner);
        if after != before {
            self.emit_weakness_count(owner, after, action);
        }
    }

    /// 到期记录按单位下标连续写入。一次计时只移除状态，仍有来源的元素保持不变。
    pub(super) fn record_expired_weaknesses(
        &mut self,
        expired: &[(Source, ModifierId)],
        action: Option<crate::engine::EffectOrigin<'_>>,
    ) {
        let sources = &self.input.mechanics.modifier_weaknesses;
        if sources.is_empty() {
            return;
        }
        for group in expired.chunk_by(|a, b| a.0 == b.0) {
            let Source::Unit(owner) = group[0].0 else {
                continue;
            };
            let removed = element_mask(
                group
                    .iter()
                    .flat_map(|(_, id)| self.modifier_index[*id].weaknesses)
                    .copied(),
            );
            if removed != 0 {
                let after = self.attached_mask(owner);
                if removed & !after != 0 {
                    self.emit_weakness_count(owner, after, action);
                }
            }
        }
    }

    fn emit_weakness_count(
        &mut self,
        owner: UnitId,
        attached: u8,
        action: Option<crate::engine::EffectOrigin<'_>>,
    ) {
        if let Some(natural) = self
            .input
            .mechanics
            .natural_weaknesses
            .get(&self.units[owner.index()].spec.rule_id)
        {
            let all = attached | element_mask(natural.iter().copied());
            trace!(
                self,
                "weakness_count",
                owner,
                Some(owner),
                action.map(EffectOrigin::label),
                Some(f64::from(all.count_ones())),
                None
            );
        }
    }
}
