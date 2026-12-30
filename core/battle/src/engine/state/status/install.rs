//! 施加、转入和击破各自准备快照。状态安装完成后同步链接，交还可以发布的写入结果。
use super::*;
use crate::{
    engine::{effects::Removal, operations::Targets, resolution_batch::BatchEntries},
    modifiers::{
        ActiveHealing, BreakTick, DotBinding, ModifierAmounts, ModifierValues, RemovedModifier,
        StackMode,
    },
};

/// 选定目标后交给状态簿的施加参数，持续伤害按各接收者的原件决定刷新方式。
pub(in crate::engine) struct StatusApplication<'a> {
    pub(in crate::engine) key: ModifierId,
    pub(in crate::engine) source: UnitId,
    pub(in crate::engine) definition: &'a ModifierDefinition,
    pub(in crate::engine) amounts: ModifierAmounts,
    pub(in crate::engine) values: ModifierValues,
    pub(in crate::engine) dot: Option<DotBinding<'a>>,
    pub(in crate::engine) variables: BTreeMap<ValueKey, f64>,
    pub(in crate::engine) healing: Option<ActiveHealing>,
    pub(in crate::engine) kind: Option<StatusKind>,
}

/// 原件和已接收的副本已同步。回调可以撤销新件，通知仍使用写入时的快照。
#[must_use]
pub(in crate::engine) struct InstalledStatus {
    pub(in crate::engine) write: StatusWrite,
    pub(in crate::engine) pending: Option<SettledRemovals>,
    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) displaced: bool,
    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) weakness_before: Option<u8>,
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 判定成功后撤销同组旧实例。同源同名刷新沿用原快照。
    /// 新实例安装并同步后再回能和通知，让监听器看到完整的组，避免反复移除它补回的状态。
    fn replace_group_member(
        &mut self,
        actor: UnitId,
        key: ModifierId,
        mode: StackMode,
        recipient: UnitId,
        summon: Option<SummonId>,
    ) -> Result<Option<RemovedModifier>, String> {
        let StackMode::ReplaceGroup(group) = mode else {
            return Ok(None);
        };
        let Some(old) = self.modifier_book(recipient, summon).group(group) else {
            return Ok(None);
        };
        if old.is_from(key, actor) {
            return Ok(None);
        }
        let previous = ModifierRef::capture(recipient, summon, old);
        let displaced = RemovedModifier::of(old);
        self.remove_instances(
            actor,
            Removal::Local(previous),
            summon,
            Targets::one(recipient),
        )?;
        Ok(Some(displaced))
    }

    pub(in crate::engine) fn install_status(
        &mut self,
        action: EffectOrigin<'_>,
        (recipient, summon): (UnitId, Option<SummonId>),
        input: StatusApplication<'a>,
    ) -> Result<InstalledStatus, String> {
        let key = input.key;
        let actor = input.source;
        let definition = input.definition;
        // 先登记速度，再读取此目标的伤害快照。互斥旧件在快照完成后才摘除。
        if definition.tracks_speed() {
            if summon.is_some() {
                return Err("summon axis speed must use a direct speed effect".into());
            }
            self.prepare_speed(recipient, definition.uses_base_speed())?;
        }
        let snapshot = if let Some(binding) = input.dot {
            let prior = if definition.stack_mode == StackMode::Independent {
                None
            } else {
                self.modifier_book(recipient, summon)
                    .dot_snapshot(key, actor)
                    .cloned()
            };
            Some(self.bind_status_dot(actor, action, binding, prior)?)
        } else {
            None
        };
        if summon.is_none()
            && input
                .values
                .iter()
                .any(|&(property, _)| property == Property::SummonSpeedAddedRatio)
        {
            for s in &mut self.summons {
                let axis = &self.axes[s.axis];
                if axis.unit() == recipient
                    && axis.active(&self.units)
                    && !s.speed_links.contains(&(key, actor))
                {
                    s.speed_links.push((key, actor));
                }
            }
        }
        let damage_snapshot = self.modifier_index[key]
            .snapshot_element
            .map(|element| {
                self.snapshot_attack(actor, element)
                    .map(|stats| Arc::new((element, stats)))
            })
            .transpose()?;
        let links = self.prepare_status_links(recipient, summon, key, actor)?;
        let displaced =
            self.replace_group_member(actor, key, definition.stack_mode, recipient, summon)?;
        #[cfg(feature = "diagnostics")]
        let weakness_before = (self.trace && !self.modifier_index[key].weaknesses.is_empty())
            .then(|| self.attached_mask(recipient));
        let (instance, installed) = self.effect_modifiers(recipient, summon).apply(
            key,
            actor,
            input.amounts,
            definition,
            input.values,
            snapshot,
        );
        instance.dynamic_values.extend(input.variables);
        instance.damage_snapshot = damage_snapshot;
        instance.healing = input.healing.map(Box::new);
        let write = StatusWrite::capture(recipient, summon, instance, installed.before, input.kind);
        let pending = self.sync_status_write(
            write.reference,
            key,
            displaced.or(installed.displaced),
            None,
            links,
        )?;
        Ok(InstalledStatus {
            write,
            pending,
            #[cfg(feature = "diagnostics")]
            displaced: installed.displaced.is_some(),
            #[cfg(feature = "diagnostics")]
            weakness_before,
        })
    }

    /// 目标状态簿分配新安装序号，原持有者和新持有者共用本批面板。
    pub(in crate::engine) fn install_transferred_status(
        &mut self,
        from: UnitId,
        to: UnitId,
        instance: ModifierInstance<'a>,
        kind: Option<StatusKind>,
    ) -> Result<(StatusWrite, Option<SettledRemovals>), String> {
        let key = instance.state.id;
        let actor = instance.state.source;
        let definition = instance.definition;
        let links = self.prepare_status_links(to, None, key, actor)?;
        if definition.tracks_speed() {
            self.prepare_speed(to, definition.uses_base_speed())?;
        }
        self.remove_instances(
            actor,
            Removal::Local(ModifierRef::capture(from, None, &instance)),
            None,
            Targets::one(from),
        )?;
        let displaced = self.replace_group_member(actor, key, definition.stack_mode, to, None)?;
        let (installed, _) = self.units[to].modifiers.book.install(None, instance);
        let write = StatusWrite::capture(to, None, installed, None, kind);
        let pending = self.sync_status_write(write.reference, key, displaced, Some(from), links)?;
        Ok((write, pending))
    }

    /// 转移、同组互斥和全局换源都先撤下失效的镜像，再传递新件。
    /// 原持有者可能通过反向链接重新获得同一项加成。
    fn sync_status_write(
        &mut self,
        reference: ModifierRef,
        key: ModifierId,
        displaced: Option<RemovedModifier>,
        from: Option<UnitId>,
        links: StatusLinks<'a>,
    ) -> Result<Option<SettledRemovals>, String> {
        let recipient = reference.id().holder;
        if reference.id().summon.is_some() {
            return Ok(None);
        }
        let mut batch = StatusBatch::replacing(recipient, displaced);
        let old = from
            .map(|holder| (holder, key))
            .into_iter()
            .chain(displaced.map(|m| (recipient, m.key)));
        for (holder, id) in old {
            if self.modifier_index[id]
                .definition
                .is_some_and(ModifierDefinition::tracks_hp)
            {
                batch.hp.record_once(holder);
            }
            self.update_shared_links(holder, id, &[], &mut batch.hp);
        }
        if let Some(definition) = self.modifier_index[key].definition {
            if definition.tracks_hp() {
                batch.hp.record_once(recipient);
            }
            // 全局叠层可沿用槽位并换源，拒收新来源的镜像也要先撤下旧来源。
            if definition.stack_mode == StackMode::AddGlobal {
                self.update_shared_links(recipient, key, &[], &mut batch.hp);
            }
        }
        self.transfer_status_links(reference, links, &mut batch)?;
        batch.finish(self)
    }

    /// 风化叠层可沿用状态实例。每次击破的跳伤单独编号，旧回调只认原编号。
    pub(in crate::engine) fn install_break_status(
        &mut self,
        (actor, victim): (UnitId, UnitId),
        key: ModifierId,
        kind: StatusKind,
        definition: &'a ModifierDefinition,
        values: ModifierValues,
        snapshot: effects::BreakSnapshot,
    ) -> Result<InstalledStatus, String> {
        if definition.tracks_speed() {
            // 击破减速在效果层已换算为固定速度。
            self.prepare_speed(victim, false)?;
        }
        let book = &mut self.units[victim].modifiers.book;
        let serial = book.next_serial();
        let (instance, installed) =
            book.apply(key, actor, snapshot.stacks, definition, values, None);
        instance.break_tick = Some(Box::new(BreakTick {
            element: snapshot.element,
            per_stack: snapshot.per_stack,
            base_break_effect: snapshot.base_break_effect,
            action: self.actions,
            ticked: false,
            serial,
        }));
        let write = StatusWrite::capture(victim, None, instance, installed.before, Some(kind));
        self.listeners
            .register(listeners::Subscription::ModifierClock(
                BattleEvent::NormalTurnStartEnd,
            ));
        Ok(InstalledStatus {
            write,
            pending: StatusBatch::replacing(victim, installed.displaced).finish(self)?,
            #[cfg(feature = "diagnostics")]
            displaced: installed.displaced.is_some(),
            #[cfg(feature = "diagnostics")]
            weakness_before: None,
        })
    }
}
