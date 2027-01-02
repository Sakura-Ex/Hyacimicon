//! 按来源检查实时弱点，维护观测和回放的弱点集合。
use super::*;
use crate::engine::operations::ValueContext;
use crate::weakness::{WeaknessElement, WeaknessSource, WeaknessState};

// 每种元素占一位。临时比较保留精确集合，公开观测仍用有序集合。
fn element_mask(elements: impl Iterator<Item = Element>) -> u8 {
    const _: () = assert!(Element::ALL.len() <= u8::BITS as usize);
    elements.fold(0, |mask, element| mask | (1 << element as u8))
}

impl<F: DamageFormula> ValueContext<'_, '_, F> {
    /// 先确认受检单位，再按当前作用域读取元素。命中加成复用本击绑定。
    pub(super) fn has_weakness(
        &mut self,
        actor: UnitId,
        target: Target,
        element: WeaknessElement,
        source: WeaknessSource,
    ) -> Result<bool, String> {
        let Some(unit) = self.condition_unit(actor, &target, "weakness")? else {
            return Ok(false);
        };
        let element = match element {
            WeaknessElement::Fixed(element) => element,
            WeaknessElement::Unit(provider) => {
                let provider = self.expression_target(actor, provider)?;
                self.profile_element(provider)?
            }
        };
        self.weakness_by_source(unit, element, source, "condition")
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 属性削韧和原有弱点条件按存活目标的有效弱点判定。
    pub(super) fn target_has_weakness(
        &self,
        target: Option<UnitId>,
        element: Element,
        scope: &str,
    ) -> Result<bool, String> {
        let Some(target) = target.filter(|&index| self.units[index].alive()) else {
            return Ok(false);
        };
        self.weakness_by_source(target, element, WeaknessSource::Effective, scope)
    }

    /// 状态覆盖可直接确定有效弱点，天然弱点始终取自入场时绑定的表。
    fn weakness_by_source(
        &self,
        target: UnitId,
        element: Element,
        source: WeaknessSource,
        scope: &str,
    ) -> Result<bool, String> {
        if source == WeaknessSource::Effective && self.weakness_override(target).is_some() {
            return Ok(true);
        }
        let natural = self.natural_weaknesses(target).ok_or_else(|| {
            let id = self.rule_id(target);
            format!("missing natural weaknesses for {scope} target {id:?}")
        })?;
        Ok(match source {
            WeaknessSource::Natural => natural.contains(&element),
            WeaknessSource::Effective => self.matches_weakness(target, element, natural),
        })
    }

    pub(in crate::engine) fn reveal_weakness(&mut self, owner: UnitId, element: Element) {
        if let Some((weakness, visible)) = &mut self.units[owner].secret_weakness {
            if *weakness == element {
                *visible = true;
            }
        }
    }
    pub(in crate::engine) fn natural_weaknesses(&self, owner: UnitId) -> Option<&[Element]> {
        self.rules()
            .natural_weaknesses
            .get(&self.units[owner].natural_weakness_source)
            .map(Vec::as_slice)
    }
    fn natural_mask(&self, owner: UnitId) -> u8 {
        element_mask(
            self.natural_weaknesses(owner)
                .unwrap_or_default()
                .iter()
                .copied(),
        )
    }

    /// 合并天然和附加弱点后统计不同属性的个数。
    pub(in crate::engine) fn weakness_count(&self, owner: UnitId) -> u32 {
        (self.natural_mask(owner) | self.attached_mask(owner)).count_ones()
    }

    /// 按目标当前弱点分配候选权重。存活目标存在正权重候选时消耗一次抽取。
    pub(super) fn implant_weakness(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        modifiers: &[String],
        missing_weight: u32,
        attached_weight: u32,
    ) -> Result<(), String> {
        let owner = self
            .effect_values(actor, action)
            .expression_target(actor, target)?;
        if !self.units[owner].alive() {
            return Ok(());
        }
        let natural = self.natural_mask(owner);
        let attached = self.attached_mask(owner);
        let candidates = self.modifier_index.implant_candidates(modifiers)?;
        let mut total = 0u32;
        let mut choices = [None; Element::ALL.len()];
        for (slot, &(bit, key)) in choices.iter_mut().zip(candidates) {
            if natural & bit == 0 {
                total += if attached & bit == 0 {
                    missing_weight
                } else {
                    attached_weight
                };
                *slot = Some((total, key));
            }
        }
        if total == 0 {
            return Ok(());
        }
        let draw = self.draw_effect_integer(actor, action, 1, total)?;
        let (_, key) = choices
            .into_iter()
            .flatten()
            .find(|&(upper, _)| draw <= upper)
            .ok_or("missing implant selection")?;
        self.add_modifier(actor, action, key, ONE_STACK, target)
    }

    /// 合并给定的自然弱点、实时植入与全属性覆盖。选敌可传空切片，削韧先校验必需输入。
    pub(in crate::engine) fn matches_weakness(
        &self,
        target: UnitId,
        element: Element,
        natural: &[Element],
    ) -> bool {
        natural.contains(&element) || self.attached_weaknesses(target).any(|e| e == element)
    }

    /// 自然弱点在入场时固定。附加弱点变化时重新生成观测中的弱点并集。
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
            .natural_weaknesses(owner)
            .or_else(|| self.weakness_override(owner).is_some().then_some(&[][..]))?;
        Some(WeaknessState::compose(
            natural,
            self.attached_weaknesses(owner),
        ))
    }

    pub(in crate::engine) fn attached_mask(&self, owner: UnitId) -> u8 {
        element_mask(self.attached_weaknesses(owner))
    }

    pub(super) fn attached_weaknesses(&self, owner: UnitId) -> impl Iterator<Item = Element> + '_ {
        self.units[owner]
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
                self.units[owner]
                    .secret_weakness
                    .and_then(|(e, visible)| visible.then_some(e)),
            )
            .chain(
                self.form
                    .as_ref()
                    .filter(move |_| !self.units[owner].ally)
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
        action: Option<EffectOrigin<'_>>,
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
        action: Option<EffectOrigin<'_>>,
    ) {
        let sources = &self.rules().modifier_weaknesses;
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
        action: Option<EffectOrigin<'_>>,
    ) {
        if let Some(natural) = self.natural_weaknesses(owner) {
            let all = attached | element_mask(natural.iter().copied());
            trace!(
                self,
                "weakness_count",
                owner,
                owner,
                action.map(EffectOrigin::label),
                f64::from(all.count_ones())
            );
        }
    }
}
