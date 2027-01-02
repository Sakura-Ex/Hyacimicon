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

/// 归零时保留受击部位及其生命池。延后判死还要回到这次命中的攻击帧。
#[derive(Clone)]
pub(in crate::engine) struct LethalHit {
    event: LifeEvent,
    scope: state::TargetContext,
    deferred: Option<combat::AttackRef>,
}

impl LethalHit {
    fn with_pending<F: DamageFormula>(
        &self,
        state: &mut State<'_, F>,
        run: impl FnOnce(&mut State<'_, F>, UnitId, LifeEvent) -> Result<(), String>,
    ) -> Result<(), String> {
        let pool = self.event.life.pool();
        if !self.event.life.same_life(state) || !state.units[pool].pending_zero {
            return Ok(());
        }
        state.with_target_context(self.scope, |state| {
            let settle = |state: &mut State<'_, F>| run(state, pool, self.event);
            match self.deferred {
                Some(attack) => state.with_captured_attack(attack, settle),
                None => settle(state),
            }
        })
    }
}

#[derive(Clone)]
pub(in crate::engine) struct DeferredDeaths {
    depth: u32,
    cast: Option<u64>,
    across_segments: bool,
    release: Option<usize>,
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

    fn current_death_window(&self) -> Option<&DeferredDeaths> {
        self.deferred_deaths
            .as_ref()
            .filter(|d| d.depth == self.event_depth && d.cast == self.cast.id)
    }

    fn push_death_window(&mut self, actor: UnitId, across_segments: bool) {
        let parent = self.deferred_deaths.take().map(Box::new);
        self.deferred_deaths = Some(DeferredDeaths {
            depth: self.event_depth,
            cast: self.cast.id,
            across_segments,
            release: self.retain_attacks(),
            target_side: !self.units[actor].ally,
            hits: Vec::new(),
            parent,
        });
    }

    /// 先摘下整份名单，再执行可能引起嵌套救援和伤害的通知。
    fn pop_death_window(&mut self, action: EffectOrigin<'_>, settle: bool) -> Result<(), String> {
        let window = self.deferred_deaths.take().ok_or("missing death window")?;
        self.deferred_deaths = window.parent.map(|parent| *parent);
        let result = if settle && !window.hits.is_empty() {
            self.settle_deaths(action, window.hits)
        } else {
            Ok(())
        };
        self.release_attacks(window.release);
        result
    }

    /// 同层嵌套沿用最外层边界。响应和插入动作各自拥有独立的死亡窗口。
    pub(super) fn with_deferred_deaths(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        if self.current_death_window().is_some() {
            return self.apply_effects(actor, action, effects);
        }
        self.push_death_window(actor, false);
        let result = self.apply_effects(actor, action, effects);
        self.pop_death_window(action, result.is_ok())?;
        result
    }

    pub(super) fn death_window(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        open: bool,
    ) -> Result<(), String> {
        if self.effect_depth != 1
            || self.event_depth != 0
            || self.action_caster() != Some(actor)
            || self.cast.id.is_none()
        {
            return Err("death window requires a top-level cast".into());
        }
        if open {
            if self.current_death_window().is_none() {
                self.push_death_window(actor, true);
            }
            Ok(())
        } else {
            self.close_cast_deaths(action)
        }
    }

    pub(in crate::engine) fn close_cast_deaths(
        &mut self,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self
            .current_death_window()
            .is_some_and(|d| d.across_segments)
        {
            self.pop_death_window(action, true)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn pending_in_cast(&self, id: UnitId) -> bool {
        self.current_death_window()
            .is_some_and(|d| d.across_segments)
            && self.pending_target_on_field(id)
            && self.can_hit(id)
    }

    /// 损血响应可以当场救援。仍在等待判死时，原命中的来源和读数随生命池一起交给后续阶段。
    pub(super) fn prepare_death(&mut self, event: LifeEvent) -> Option<LethalHit> {
        let pool = event.life.pool();
        let unit = &self.units[pool];
        if !unit.pending_zero || !event.life.same_life(self) {
            return None;
        }
        let mut hit = LethalHit {
            event: event.for_pool(),
            scope: self.target_context(),
            deferred: None,
        };
        if event.context.damage().is_some()
            && self
                .current_death_window()
                .is_some_and(|window| unit.ally == window.target_side)
        {
            hit.deferred = Some(self.capture_attack(event.context));
            self.deferred_deaths
                .as_mut()
                .expect("matched death scope")
                .hits
                .push(hit);
            return None;
        }
        Some(hit)
    }

    /// 恢复时撤销该实例的归零记录，包括监听器暂停的外层范围。再次致死时按新顺序登记。
    pub(in crate::engine) fn clear_pending_death(&mut self, target: UnitId) {
        if !std::mem::take(&mut self.units[target].pending_zero) {
            return;
        }
        let mut current = self.deferred_deaths.as_mut();
        while let Some(window) = current {
            window.hits.retain(|hit| hit.event.life.pool() != target);
            current = window.parent.as_deref_mut();
        }
    }

    /// 仅原伤害范围能继续命中归零者。共生部位以生命池主体的登记为准。
    pub(in crate::engine) fn can_hit(&self, id: UnitId) -> bool {
        let u = &self.units[id];
        u.alive()
            || self.current_death_window().is_some_and(|window| {
                let pool = self.hp_recipient(id);
                self.pending_target_on_field(id)
                    && window
                        .hits
                        .iter()
                        .any(|hit| hit.event.life.pool() == pool && hit.event.life.same_life(self))
            })
    }

    /// 同一批目标先完成所有救援检查，再逐个通知死亡，避免提前移除保护者。
    pub(in crate::engine) fn settle_deaths(
        &mut self,
        action: EffectOrigin<'_>,
        hits: impl AsRef<[LethalHit]>,
    ) -> Result<(), String> {
        let hits = hits.as_ref();
        for hit in hits {
            hit.with_pending(self, |state, _, event| state.intercept_loss(event, action))?;
        }
        for hit in hits {
            hit.with_pending(self, |state, pool, _| state.guard_loss(pool, action))?;
        }
        self.finish_guard_window();
        for hit in hits {
            hit.with_pending(self, |state, pool, event| {
                state.finish_loss(pool, event, action)
            })?;
        }
        Ok(())
    }
}
