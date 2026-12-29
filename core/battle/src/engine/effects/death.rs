//! 显式延后退场时，伤害照常结算。记录首次致死命中的来源和选人上下文。
use super::*;

type LethalHit = (UnitId, EventContext, state::TargetContext);

#[derive(Clone)]
pub(in crate::engine) struct DeferredDeaths {
    depth: u32,
    target_side: bool,
    hits: Vec<LethalHit>,
}

impl<F: DamageFormula> State<'_, F> {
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
        let parent = self.deferred_deaths.replace(DeferredDeaths {
            depth: self.event_depth,
            target_side: !self.units[actor].ally,
            hits: Vec::new(),
        });
        let result = self.apply_effects(actor, action, effects);
        let current = std::mem::replace(&mut self.deferred_deaths, parent);
        result?;
        let hits = current
            .expect("death scope installed before running effects")
            .hits;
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

    /// 仅原伤害范围能继续命中归零者。共生部位以生命池主体的登记为准。
    pub(in crate::engine) fn can_hit(&self, id: UnitId) -> bool {
        let u = &self.units[id];
        u.alive()
            || self.deferred_deaths.as_ref().is_some_and(|window| {
                let pool = self.hp_recipient(id);
                window.depth == self.event_depth
                    && u.entry.is_some()
                    && !u.absent
                    && self.units[pool].pending_zero_on_field()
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
