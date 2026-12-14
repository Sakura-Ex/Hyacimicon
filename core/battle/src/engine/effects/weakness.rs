//! 观测和回放的弱点集合。战斗查询仍直接读取当前状态。
use super::*;
use crate::weakness::WeaknessState;

// 每种元素占一位。临时比较保留精确集合，公开观测仍用有序集合。
fn element_mask(elements: impl Iterator<Item = Element>) -> u8 {
    const _: () = assert!(Element::ALL.len() <= u8::BITS as usize);
    elements.fold(0, |mask, element| mask | (1 << element as u8))
}

impl<F: DamageFormula> State<'_, F> {
    /// 同一参战实例的自然弱点固定。附加弱点未变时复用上次观测的三份集合。
    pub(in crate::engine) fn weakness_state(
        &self,
        owner: usize,
        previous: Option<WeaknessState>,
    ) -> Option<WeaknessState> {
        if let Some(previous) = previous {
            if element_mask(previous.attached.iter().copied()) == self.attached_mask(owner) {
                return Some(previous);
            }
        }
        let natural = self
            .input
            .mechanics
            .natural_weaknesses
            .get(self.units[owner].spec.id)?;
        Some(WeaknessState::compose(
            natural,
            self.attached_weaknesses(owner),
        ))
    }

    fn attached_mask(&self, owner: usize) -> u8 {
        element_mask(self.attached_weaknesses(owner))
    }

    pub(super) fn attached_weaknesses(&self, owner: usize) -> impl Iterator<Item = Element> + '_ {
        let mechanics = &self.input.mechanics;
        self.units[owner]
            .modifiers
            .instances
            .iter()
            .flat_map(move |instance| {
                mechanics
                    .modifier_weaknesses
                    .get(&instance.state.id)
                    .into_iter()
                    .flatten()
                    .copied()
            })
    }
}

#[cfg(feature = "diagnostics")]
impl<F: DamageFormula> State<'_, F> {
    pub(super) fn trace_weakness_before(&self, owner: usize, id: &str) -> Option<u8> {
        (self.trace && self.input.mechanics.modifier_weaknesses.contains_key(id))
            .then(|| self.attached_mask(owner))
    }

    pub(super) fn record_weakness_change(
        &mut self,
        owner: usize,
        before: u8,
        action: Option<&str>,
    ) {
        let after = self.attached_mask(owner);
        if after != before {
            self.emit_weakness_count(owner, after, action);
        }
    }

    /// 到期记录按单位下标连续写入。一次计时只移除状态，仍有来源的元素保持不变。
    pub(super) fn record_expired_weaknesses(
        &mut self,
        expired: &[(Source, String)],
        action: Option<&str>,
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
                    .filter_map(|(_, id)| sources.get(id))
                    .flatten()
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

    fn emit_weakness_count(&mut self, owner: usize, attached: u8, action: Option<&str>) {
        if let Some(natural) = self
            .input
            .mechanics
            .natural_weaknesses
            .get(self.units[owner].spec.id)
        {
            let all = attached | element_mask(natural.iter().copied());
            trace!(
                self,
                "weakness_count",
                owner,
                Some(owner),
                action,
                Some(f64::from(all.count_ones())),
                None
            );
        }
    }
}
