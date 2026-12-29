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
    replacement: Option<Removals>,
}

impl StatusBatch {
    pub(super) fn replacing(recipient: UnitId, displaced: Option<RemovedModifier>) -> Self {
        Self {
            hp: Vec::new(),
            replacement: displaced.map(|old| Removals {
                recipient,
                changes: Entries::One(old),
                refund: None,
            }),
        }
    }
}

/// 同一持有者的一批旧实例。回调重施或换源后，仍按摘除时的来源和金额通知。
pub(super) struct Removals {
    recipient: UnitId,
    changes: Entries<RemovedModifier>,
    refund: Option<bool>,
}

impl Removals {
    pub(super) fn new(recipient: UnitId) -> Self {
        Self {
            recipient,
            changes: Entries::Empty,
            refund: None,
        }
    }

    pub(super) fn record(&mut self, m: &ModifierInstance<'_>, record_ids: bool) {
        let old = RemovedModifier::of(m);
        if record_ids || old.energy > 0 {
            self.changes.push(old);
        }
    }

    fn requests_energy(&self) -> bool {
        self.changes.iter().any(|old| old.energy > 0)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.changes.as_slice().is_empty()
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 面板和镜像稳定后一次固定全批资格。首笔回能也能触发嵌套的伤害和状态变更。
    pub(super) fn freeze_refunds(&self, groups: &mut [Removals]) {
        for group in groups {
            if group.refund.is_none() {
                group.refund =
                    Some(group.requests_energy() && self.full_hp_at_removal(group.recipient));
            }
        }
    }

    /// 在允许回调前结清已经确定的变更。原件的资格由第一次结算固定，后续镜像可继续写入。
    pub(in crate::engine) fn sync_status_batch(
        &mut self,
        batch: &mut StatusBatch,
    ) -> Result<(), String> {
        if self.modifier_index.promotion.is_some() {
            self.sync_banger_caps();
        }
        self.sync_modified_limits(std::mem::take(&mut batch.hp))?;
        self.freeze_refunds(batch.replacement.as_mut_slice());
        Ok(())
    }

    pub(super) fn refund_removals(&mut self, group: &Removals) -> Result<(), String> {
        if group.refund == Some(true) {
            for old in group.changes.iter().filter(|old| old.energy > 0) {
                self.grant_full_hp_energy(group.recipient, old.key, old.energy)?;
            }
        }
        Ok(())
    }

    /// 延后和镜像触发的回调结束后，按已固定的资格通知旧原件。
    pub(super) fn settle_replacement(
        &mut self,
        batch: StatusBatch,
        summon: Option<SummonId>,
    ) -> Result<(), String> {
        let Some(group) = batch.replacement else {
            return Ok(());
        };
        self.refund_removals(&group)?;
        if summon.is_none() {
            self.publish_removals(&group, false)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn finish_replacement(
        &mut self,
        recipient: UnitId,
        displaced: Option<RemovedModifier>,
    ) -> Result<(), String> {
        let mut pending = StatusBatch::replacing(recipient, displaced);
        self.freeze_refunds(pending.replacement.as_mut_slice());
        self.settle_replacement(pending, None)
    }

    pub(super) fn publish_removals(
        &mut self,
        group: &Removals,
        dispelled: bool,
    ) -> Result<(), String> {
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
            if !grouped && update_unit {
                // 显式移除逐个目标结算。同一目标的所有原件和镜像一起生效。
                self.sync_status_batch(batch)?;
                self.freeze_refunds(std::slice::from_mut(&mut group));
                self.refund_removals(&group)?;
            }
            #[cfg(feature = "diagnostics")]
            if self.trace {
                for old in &group.changes {
                    if matches!(removal, Removal::Expired(_)) {
                        self.trace_expired(self.execution_source(recipient, summon), old.key);
                    } else {
                        self.trace_modifier_change(actor, recipient, summon, old.key, None);
                    }
                }
                if let Some(before) = weakness_before {
                    let name = group
                        .changes
                        .iter()
                        .find(|old| !self.modifier_index[old.key].weaknesses.is_empty())
                        .map(|old| self.modifier_index[old.key].name.into());
                    self.record_weakness_change(recipient, before, name);
                }
            }
            if grouped {
                pending.push(group);
            } else if report {
                self.publish_removals(&group, dispelled)?;
            }
        }
        // 保护按整组固定资格，再按持有者结清回能和通知。
        if grouped {
            self.sync_status_batch(batch)?;
            self.freeze_refunds(&mut pending);
        }
        for group in &pending {
            self.refund_removals(group)?;
            if report {
                self.publish_removals(group, false)?;
            }
        }
        Ok(total)
    }
}
