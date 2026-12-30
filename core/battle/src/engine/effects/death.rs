//! 延后死亡时保留致死命中。确认死亡后，按声明记录本次回调可查的状态。
use super::*;
use crate::engine::operations::ValueContext;
use crate::entries::Entries;

/// 与事件的伤害和来源并存。共享镜像仅参与不限来源的查询。
#[derive(Clone)]
pub(in crate::engine) struct DeathRecord {
    depth: u32,
    target: UnitId,
    marks: Entries<(ModifierId, Option<UnitId>)>,
}

type LethalHit = (UnitId, EventContext, state::TargetContext);

#[derive(Clone)]
pub(in crate::engine) struct DeferredDeaths {
    depth: u32,
    target_side: bool,
    hits: Vec<LethalHit>,
    parent: Option<Box<Self>>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 在死亡事件可能移除状态之前，按实例保存匹配所需的编号。
    pub(super) fn capture_death_record(&self, target: UnitId) -> Option<DeathRecord> {
        let wanted = &self.modifier_index.death_marks;
        if wanted.is_empty() {
            return None;
        }
        let marks = self.units[target]
            .modifiers
            .instances
            .iter()
            .filter(|m| wanted.contains(&m.state.id))
            .map(|m| (m.state.id, (!m.shared()).then_some(m.state.source)))
            .collect();
        Some(DeathRecord {
            depth: self.event_depth + 1,
            target,
            marks,
        })
    }

    /// 同一单位的移除等嵌套事件也可能以死者为目标，须同时核对派发深度。
    pub(super) fn had_modifier_before_death(
        &self,
        actor: UnitId,
        id: &str,
        target: &Target,
        source: Option<&Target>,
    ) -> Result<bool, String> {
        let Some(record) = &self.death_record else {
            return Ok(false);
        };
        if record.depth != self.event_depth || self.event.target != Some(record.target) {
            return Ok(false);
        }
        let Some(id) = self.modifier_index.resolve(id) else {
            return Ok(false);
        };
        let mut bindings = ValueContext::Query(self);
        if bindings.condition_binding(actor, target, "death record")? != Some(record.target) {
            return Ok(false);
        }
        Ok(match source {
            None => record.marks.iter().any(|&(key, _)| key == id),
            Some(source) => bindings
                .condition_binding(actor, source, "modifier source")?
                .is_some_and(|unit| record.marks.as_slice().contains(&(id, Some(unit)))),
        })
    }

    /// 仅在派发死亡及最终退场通知时借用记录，复活和其他退场清理各自沿用原上下文。
    pub(super) fn with_death_record(
        &mut self,
        record: &mut Option<DeathRecord>,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if record.is_none() {
            return run(self);
        }
        std::mem::swap(&mut self.death_record, record);
        let result = run(self);
        std::mem::swap(&mut self.death_record, record);
        result
    }

    /// 同层嵌套沿用最外层边界。监听器新开的范围独立结算。
    pub(super) fn with_deferred_deaths(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        if self
            .deferred_deaths
            .as_ref()
            .is_some_and(|d| d.depth == self.event_depth)
        {
            return self.apply_effects(actor, action, effects);
        }
        let parent = self.deferred_deaths.take().map(Box::new);
        self.deferred_deaths = Some(DeferredDeaths {
            depth: self.event_depth,
            target_side: !self.units[actor].ally,
            hits: Vec::new(),
            parent,
        });
        let result = self.apply_effects(actor, action, effects);
        let window = self
            .deferred_deaths
            .take()
            .expect("death scope installed before running effects");
        self.deferred_deaths = window.parent.map(|parent| *parent);
        result?;
        let hits = window.hits;
        if hits.is_empty() {
            return Ok(());
        }
        let saved = self.target_context;
        let result = self.settle_deaths(action, hits.iter().copied());
        self.target_context = saved;
        result
    }

    /// 损血事件可以当场恢复生命。只登记仍待救援的伤害，保留首次归零的命中。
    pub(in crate::engine) fn defer_death(
        &mut self,
        target: UnitId,
        mut context: EventContext,
    ) -> bool {
        let Some(window) = &mut self.deferred_deaths else {
            return false;
        };
        let unit = &self.units[target];
        if self.event_depth != window.depth
            || unit.ally != window.target_side
            || !unit.pending_zero
            || context.damage().is_none()
        {
            return false;
        }
        context.target = Some(target);
        window.hits.push((target, context, self.target_context));
        true
    }

    /// 恢复时撤销该实例的归零记录，包括监听器暂停的外层范围。再次致死时按新顺序登记。
    pub(in crate::engine) fn clear_pending_death(&mut self, target: UnitId) {
        if !std::mem::take(&mut self.units[target].pending_zero) {
            return;
        }
        let mut current = self.deferred_deaths.as_mut();
        while let Some(window) = current {
            window.hits.retain(|&(id, ..)| id != target);
            current = window.parent.as_deref_mut();
        }
    }

    /// 仅原伤害范围能继续命中归零者。共生部位以生命池主体的登记为准。
    pub(in crate::engine) fn can_hit(&self, id: UnitId) -> bool {
        let u = &self.units[id];
        u.alive()
            || self.deferred_deaths.as_ref().is_some_and(|window| {
                let pool = self.hp_recipient(id);
                window.depth == self.event_depth
                    && self.pending_target_on_field(id)
                    && window.hits.iter().any(|&(target, ..)| target == pool)
            })
    }

    /// 同一批目标先完成所有救援检查，再逐个通知死亡，避免提前移除保护者。
    pub(in crate::engine) fn settle_deaths(
        &mut self,
        action: EffectOrigin<'_>,
        hits: impl Iterator<Item = LethalHit> + Clone,
    ) -> Result<(), String> {
        for (target, context, scope) in hits.clone() {
            self.target_context = scope;
            self.intercept_loss(target, context, action)?;
        }
        for (target, _, scope) in hits.clone() {
            self.target_context = scope;
            self.guard_loss(target, action)?;
        }
        self.finish_guard_window();
        for (target, context, scope) in hits {
            self.target_context = scope;
            self.finish_loss(target, context, action)?;
        }
        Ok(())
    }
}
