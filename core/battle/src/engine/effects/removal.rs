//! 状态摘除后，按原实例结算回能与生命周期通知。
use super::{status::Removal, *};
use crate::{
    engine::resolution_batch::BatchEntries,
    entries::Entries,
    modifiers::{ModifierInstance, RemovedModifier},
};

/// 一次写入、撤销及其镜像共用的待结算名单。嵌套写入另建一批。
#[derive(Default)]
pub(in crate::engine) struct StatusBatch {
    pub(in crate::engine) hp: Vec<UnitId>,
    pending: Option<Removals>,
    replacement: Option<SettledRemovals>,
}

impl StatusBatch {
    pub(super) fn replacing(recipient: UnitId, displaced: Option<RemovedModifier>) -> Self {
        Self {
            pending: displaced.map(|old| Removals::one(recipient, old)),
            ..Self::default()
        }
    }

    /// 全批只在面板稳定后取得读权限。若遇到中途回调，原件在第一次提交时固定资格。
    pub(in crate::engine) fn commit<'s, 'a, F: DamageFormula>(
        &mut self,
        state: &'s mut State<'a, F>,
    ) -> Result<state::StatusPanel<'s, 'a>, String> {
        let panel = state.settle_status_panel(std::mem::take(&mut self.hp))?;
        if let Some(original) = self.pending.take() {
            self.replacement = Some(original.freeze(&panel));
        }
        Ok(panel)
    }

    pub(super) fn finish<F: DamageFormula>(
        mut self,
        state: &mut State<'_, F>,
    ) -> Result<Option<SettledRemovals>, String> {
        self.commit(state)?;
        Ok(self.replacement)
    }

    /// 仅需要回能或通知的独立副本会打断传递。先按同一面板固定原件和副本的资格。
    pub(in crate::engine) fn finish_copy<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        target: UnitId,
        displaced: Option<RemovedModifier>,
    ) -> Result<(), String> {
        let Some(old) = displaced
            .filter(|old| old.energy > 0 || state.listeners.observes(BattleEvent::ModifierRemoved))
        else {
            return Ok(());
        };
        let copy = Removals::one(target, old).freeze(&self.commit(state)?);
        state.settle_replacement(Some(copy))
    }

    /// 整组冻结完成后才交还可派发回调的战斗状态。
    pub(in crate::engine) fn finish_group<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        groups: Vec<Removals>,
    ) -> Result<Vec<SettledRemovals>, String> {
        let panel = self.commit(state)?;
        Ok(groups
            .into_iter()
            .map(|group| group.freeze(&panel))
            .collect())
    }
}

/// 同一持有者的一批旧实例。回调重施或换源后，仍按摘除时的来源和金额通知。
pub(in crate::engine) struct Removals {
    recipient: UnitId,
    changes: Entries<RemovedModifier>,
}

/// 只有持有本次提交的只读面板才能建立。通知保留摘除时的实例，回能只看已冻结的资格。
pub(in crate::engine) struct SettledRemovals {
    group: Removals,
    refund: bool,
}

impl Removals {
    pub(in crate::engine) fn new(recipient: UnitId) -> Self {
        Self {
            recipient,
            changes: Entries::Empty,
        }
    }

    pub(in crate::engine) fn record(&mut self, m: &ModifierInstance<'_>, record_ids: bool) {
        let old = RemovedModifier::of(m);
        if record_ids || old.energy > 0 {
            self.changes.push(old);
        }
    }

    fn one(recipient: UnitId, old: RemovedModifier) -> Self {
        Self {
            recipient,
            changes: Entries::One(old),
        }
    }

    fn freeze(self, panel: &state::StatusPanel<'_, '_>) -> SettledRemovals {
        let refund = self.changes.iter().any(|old| old.energy > 0) && panel.full_hp(self.recipient);
        SettledRemovals {
            group: self,
            refund,
        }
    }

    pub(in crate::engine) fn is_empty(&self) -> bool {
        self.changes.as_slice().is_empty()
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn refund_removals(&mut self, ready: &SettledRemovals) -> Result<(), String> {
        let group = &ready.group;
        if ready.refund {
            for old in group.changes.iter().filter(|old| old.energy > 0) {
                self.grant_full_hp_energy(group.recipient, old.key, old.energy)?;
            }
        }
        Ok(())
    }

    /// 延后和镜像触发的回调结束后，按已固定的资格通知旧原件。
    pub(super) fn settle_replacement(
        &mut self,
        replacement: Option<SettledRemovals>,
    ) -> Result<(), String> {
        if let Some(group) = replacement {
            self.refund_removals(&group)?;
            self.publish_removals(&group, false)?;
        }
        Ok(())
    }

    pub(super) fn publish_removals(
        &mut self,
        ready: &SettledRemovals,
        dispelled: bool,
    ) -> Result<(), String> {
        let group = &ready.group;
        for old in &group.changes {
            if dispelled {
                let context = EventContext::for_unit(
                    old.source,
                    group.recipient,
                    EventResult::RemovedModifier(old.key),
                );
                self.modifier_event(ModifierMoment::Dispelled, None, context)?;
            }
            self.notify_modifier_removed(group.recipient, old.key, old.source)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn notify_modifier_removed(
        &mut self,
        recipient: UnitId,
        key: ModifierId,
        source: UnitId,
    ) -> Result<(), String> {
        let context = EventContext::for_unit(source, recipient, EventResult::RemovedModifier(key));
        self.modifier_event(ModifierMoment::Removed, None, context)
    }

    #[cfg(feature = "diagnostics")]
    pub(super) fn trace_expired(&mut self, owner: Source, key: ModifierId) {
        self.emit(
            "modifier_expired",
            owner,
            Some(owner),
            Some(self.modifier_index[key].name),
            TraceData::Value(None),
        );
    }

    /// 以本场编号移除选定来源的状态，按需同步链接、生命上限和诊断记录。
    pub(in crate::engine) fn remove_modifier_from_targets(
        &mut self,
        actor: UnitId,
        key: ModifierId,
        source: Option<UnitId>,
        summon: Option<SummonId>,
        recipients: Targets,
    ) -> Result<(), String> {
        self.remove_instances(actor, Removal::BySource(key, source), summon, recipients)
            .map(|_| ())
    }

    /// 单次步进耗尽时按原安装移除，沿用显式移除的镜像、上限和回调顺序。
    pub(in crate::engine) fn expire_modifier(
        &mut self,
        original: state::ModifierRef,
        source: UnitId,
    ) -> Result<(), String> {
        let address = original.id();
        self.remove_instances(
            source,
            Removal::Expired(original),
            address.summon,
            Targets::one(address.holder),
        )
        .map(|_| ())
    }

    pub(super) fn remove_dots(&mut self, actor: UnitId, recipient: UnitId) -> Result<(), String> {
        self.remove_instances(actor, Removal::Dots, None, Targets::one(recipient))
            .map(|_| ())
    }

    /// 先清除整组保护，再按持有者顺序结算回能和移除通知，保留回调重施的新实例。
    pub(in crate::engine) fn remove_protection(
        &mut self,
        source: UnitId,
        key: ModifierId,
        holders: Targets,
        batch: &mut StatusBatch,
    ) -> Result<(), String> {
        self.remove_instances_in(source, Removal::Protection(key), None, holders, batch)
            .map(|_| ())
    }

    /// 返回本次直接撤下的实例数。嵌套移除、镜像同步和回调重施各自结算。
    pub(super) fn remove_instances(
        &mut self,
        actor: UnitId,
        removal: Removal<'_>,
        summon: Option<SummonId>,
        recipients: Targets,
    ) -> Result<usize, String> {
        self.remove_instances_in(
            actor,
            removal,
            summon,
            recipients,
            &mut StatusBatch::default(),
        )
    }

    fn remove_instances_in(
        &mut self,
        actor: UnitId,
        removal: Removal<'_>,
        summon: Option<SummonId>,
        recipients: Targets,
        batch: &mut StatusBatch,
    ) -> Result<usize, String> {
        let mut total = 0;
        // 互斥替换和转移由 sync_status_write 在新实例安装后处理链接和上限。
        let deferred = matches!(removal, Removal::Local(_));
        let grouped = matches!(removal, Removal::Protection(_));
        let mut pending = Vec::new();
        let update_unit = !deferred && summon.is_none();
        let dispelled = update_unit
            && matches!(removal, Removal::Dispelled(_))
            && self.listeners.observes(ModifierMoment::Dispelled.event());
        let report =
            dispelled || (update_unit && self.listeners.observes(ModifierMoment::Removed.event()));
        let links = update_unit && self.has_status_links();
        let record_ids = report || links;
        #[cfg(feature = "diagnostics")]
        let record_ids = record_ids || self.trace;
        for recipient in recipients {
            #[cfg(feature = "diagnostics")]
            let weakness_before = (self.trace && !self.rules().modifier_weaknesses.is_empty())
                .then(|| self.attached_mask(recipient));
            let mut group = Removals::new(recipient);
            let mut record = |m: &ModifierInstance<'_>| group.record(m, record_ids);
            let (removed, tracks_hp) = match removal {
                Removal::Local(reference)
                | Removal::Expired(reference)
                | Removal::Consumed(reference) => {
                    reference.remove_from(self, recipient, summon, record)
                }
                Removal::Dispelled(references) => {
                    let mut count = 0;
                    let mut hp = false;
                    for reference in references {
                        let (n, tracks_hp) =
                            reference.remove_from(self, recipient, summon, &mut record);
                        count += n;
                        hp |= tracks_hp;
                    }
                    (count, hp)
                }
                Removal::BySource(key, source) => self
                    .effect_modifiers(recipient, summon)
                    .remove(key, source, record),
                Removal::Protection(key) => {
                    self.effect_modifiers(recipient, summon)
                        .remove(key, Some(actor), record)
                }
                Removal::OnDelay => self
                    .effect_modifiers(recipient, summon)
                    .remove_on_delay(record),
                Removal::Dots => self.effect_modifiers(recipient, summon).remove_dots(record),
            };
            if removed == 0 {
                continue;
            }
            total += removed;
            if links {
                for same in group.changes.as_slice().chunk_by(|a, b| a.key == b.key) {
                    self.update_shared_links(recipient, same[0].key, &[], &mut batch.hp);
                }
            }
            if update_unit && tracks_hp {
                batch.hp.record_once(recipient);
            }
            #[cfg(feature = "diagnostics")]
            let trace = |state: &mut Self, group: &Removals| {
                if state.trace {
                    for old in &group.changes {
                        if matches!(removal, Removal::Expired(_)) {
                            state.trace_expired(state.execution_source(recipient, summon), old.key);
                        } else {
                            state.trace_modifier_change(actor, recipient, summon, old.key, None);
                        }
                    }
                    if let Some(before) = weakness_before {
                        let name = group
                            .changes
                            .iter()
                            .find(|old| !state.modifier_index[old.key].weaknesses.is_empty())
                            .map(|old| state.modifier_index[old.key].name.into());
                        state.record_weakness_change(recipient, before, name);
                    }
                }
            };
            if !grouped && update_unit {
                // 显式移除逐个目标结算。同一目标的所有原件和镜像一起生效。
                let ready = group.freeze(&batch.commit(self)?);
                self.refund_removals(&ready)?;
                #[cfg(feature = "diagnostics")]
                trace(self, &ready.group);
                if report {
                    self.publish_removals(&ready, dispelled)?;
                }
            } else {
                // 保护先收齐全组。转移中的局部撤下由目的状态安装完成后统一提交。
                #[cfg(feature = "diagnostics")]
                trace(self, &group);
                if grouped {
                    pending.push(group);
                }
            }
        }
        if grouped {
            for group in batch.finish_group(self, pending)? {
                self.refund_removals(&group)?;
                if report {
                    self.publish_removals(&group, false)?;
                }
            }
        }
        Ok(total)
    }
}
