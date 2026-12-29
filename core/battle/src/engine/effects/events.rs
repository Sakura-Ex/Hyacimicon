//! 监听器到期、事件分派、复活与回放记录。
use crate::engine::listeners::HookOwner;
use crate::engine::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) enum Source {
    Unit(UnitId),
    Axis(usize),
}
impl Source {
    pub(in crate::engine) fn unit(self) -> Option<UnitId> {
        match self {
            Self::Unit(i) => Some(i),
            Self::Axis(_) => None,
        }
    }
}
impl From<UnitId> for Source {
    fn from(i: UnitId) -> Self {
        Self::Unit(i)
    }
}

/// 收集响应时固定实例身份、效果和施加时的面板。嵌套回调可刷新或移除原实例。
struct ModifierResponse<'a> {
    priority: i32,
    by_target: bool,
    holder: UnitId,
    serial: u64,
    source: UnitId,
    effects: &'a [Effect],
    snapshot: Option<std::sync::Arc<(Element, Stats)>>,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn source_attack_type(&self, source: Source) -> AttackType {
        match source {
            Source::Unit(i) => self.hit_attack_type(i),
            Source::Axis(_) => self
                .damage_context
                .attack_type
                .unwrap_or(AttackType::Insert),
        }
    }
    pub(in crate::engine) fn dispatch_source(
        &mut self,
        event: BattleEvent,
        source: Source,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if matches!(source, Source::Axis(_)) {
            match event {
                BattleEvent::ActionStart => self.companions.before(None, false),
                BattleEvent::ActionEnd => self.companions.after_action(),
                _ => {}
            }
        }
        self.dispatch_action_event(event, source, action, self.bound_target)
    }

    /// 动作和插入效果以出手者为事件主体，保留当前选择的目标。
    pub(in crate::engine) fn dispatch_action_event(
        &mut self,
        event: BattleEvent,
        source: Source,
        action: EffectOrigin<'_>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let source = Some(source);
        self.dispatch_event(
            event,
            source,
            Some(action),
            None,
            EventContext {
                source,
                target,
                change: EventResult::None,
            },
        )
    }

    /// 状态、资源和阶段变化以接收者为事件主体，保留实际来源。
    pub(in crate::engine) fn dispatch_unit_change(
        &mut self,
        event: BattleEvent,
        source: impl Into<Source>,
        recipient: UnitId,
        action: Option<EffectOrigin<'_>>,
        change: EventResult,
    ) -> Result<(), String> {
        let context = EventContext::for_unit(source, recipient, change);
        self.dispatch_event(event, Some(recipient.into()), action, None, context)
    }

    pub(super) fn attack_event_context(
        &self,
        source: Source,
        target: Option<UnitId>,
    ) -> EventContext {
        EventContext {
            source: Some(source),
            target,
            change: self
                .attack_snapshot()
                .map_or(EventResult::None, EventResult::Attack),
        }
    }

    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) fn trace_actor(&self, actor: UnitId, summon: Option<SummonId>) -> Source {
        summon.map_or(Source::Unit(actor), |i| TraceAxis(self.summons[i.0].axis))
    }
    pub(in crate::engine) fn dispatch_turn(
        &mut self,
        event: BattleEvent,
        axis: usize,
    ) -> Result<(), String> {
        match self.axes[axis].kind {
            AxisKind::Normal(id) => self.dispatch(event, Some(id), None),
            AxisKind::Summon { .. } => self.dispatch_event(
                event,
                Some(Source::Axis(axis)),
                None,
                None,
                EventContext {
                    source: Some(Source::Axis(axis)),
                    ..Default::default()
                },
            ),
            AxisKind::Timer { .. } | AxisKind::Independent(_) | AxisKind::Countdown => {
                unreachable!("natural turn")
            }
        }
    }

    /// 先处理适用状态到期，再按同一事件的优先级和登记顺序运行监听器。
    pub(in crate::engine) fn dispatch(
        &mut self,
        event: BattleEvent,
        subject: Option<UnitId>,
        action: Option<EffectOrigin<'_>>,
    ) -> Result<(), String> {
        let source = subject.map(Source::Unit);
        let target = match event {
            BattleEvent::EnemyEntered
            | BattleEvent::SharedPhaseEntered
            | BattleEvent::SharedPhaseExited
            | BattleEvent::BreakEnded
            | BattleEvent::ToughnessRecovered => subject,
            BattleEvent::BeforeActionCopy
            | BattleEvent::ActionStart
            | BattleEvent::BeforeSkillUse
            | BattleEvent::ActionEnd => self.bound_target,
            _ => None,
        };
        let change = match event {
            BattleEvent::ActionStart | BattleEvent::BeforeSkillUse | BattleEvent::ActionEnd => self
                .casting_summon_axis()
                .filter(|&axis| self.rules().battle_event_id(&self.axes[axis].id).is_some())
                .map_or(EventResult::None, |axis| EventResult::SummonSkill { axis }),
            _ => EventResult::None,
        };
        self.dispatch_event(
            event,
            source,
            action,
            (event == BattleEvent::BeforeActionCopy).then_some(Reaction::BeforeActionCopy),
            EventContext {
                source,
                target,
                change,
            },
        )
    }

    /// 直伤和主动持续伤害在预览本击前，先完成受击响应与护卫。
    pub(in crate::engine) fn before_attack_damage(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: EffectOrigin<'_>,
        guard: Option<UnitId>,
        batch: &mut combat::DamageBatch,
    ) -> Result<bool, String> {
        if !self.before_being_attacked(actor.into(), victim, action, Some(batch))? {
            return Ok(false);
        }
        self.offer_guard_and_recheck(actor, victim, action, guard, Some(batch))
    }

    /// 护卫回调后复查受击者和共生主体的生命。逐人结算的真伤没有待结算批次。
    pub(super) fn offer_guard_and_recheck(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: EffectOrigin<'_>,
        guard: Option<UnitId>,
        batch: Option<&mut combat::DamageBatch>,
    ) -> Result<bool, String> {
        if guard != Some(victim) {
            return Ok(true);
        }
        let life = self.damage_life(victim);
        self.offer_attack_guard(actor, action, victim)?;
        if let Some(batch) = batch {
            self.recheck_damage_batch(batch);
        }
        Ok(life.is_current(self) && (!self.is_linked_actor(actor) || self.can_act(actor)))
    }

    /// 每次攻击前回调结束时复查受击者和共生主体，旧命中在生命切换处停止。
    pub(in crate::engine) fn before_being_attacked(
        &mut self,
        attacker: Source,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        mut batch: Option<&mut combat::DamageBatch>,
    ) -> Result<bool, String> {
        let life = self.damage_life(recipient);
        // 回调也可能改变先前目标的生命池。下一事件的快照需要从有效命中重新读取。
        let mut dispatch = |state: &mut Self, event, subject| -> Result<bool, String> {
            let context = state.attack_event_context(attacker, Some(recipient));
            state.dispatch_event(event, Some(subject), Some(action), None, context)?;
            if let Some(batch) = batch.as_deref_mut() {
                state.recheck_damage_batch(batch);
            }
            Ok(life.is_current(state)
                && !attacker
                    .unit()
                    .is_some_and(|actor| state.is_linked_actor(actor) && !state.can_act(actor)))
        };
        // 先记录首次受击前的盾层，再执行本人受击响应和护卫。
        let first_in_group = self
            .attack
            .segment_targets
            .as_ref()
            .is_some_and(|targets| !targets.iter().any(|&(i, _)| i == recipient))
            && self.attack.owner.is_some_and(|owner| owner != recipient);
        if first_in_group {
            // 前次尝试可能在登记命中前取消。重试时按本次受击前的盾层取快照。
            self.attack.hit_shields.retain(|&(i, _, _)| i != recipient);
            self.attack.hit_shields.extend(
                self.units[recipient]
                    .shields
                    .keyed_layers()
                    .chain(
                        self.team_shields[usize::from(self.units[recipient].ally)].keyed_layers(),
                    )
                    .map(|(source, key)| (recipient, source, key)),
            );
        }
        if first_in_group
            && self.listeners.observes(BattleEvent::BeforeGroupHit)
            && self
                .attack
                .owner
                .is_some_and(|owner| self.units[owner].ally != self.units[recipient].ally)
            && !dispatch(self, BattleEvent::BeforeGroupHit, attacker)?
        {
            return Ok(false);
        }
        let event = BattleEvent::BeforeBeingAttacked;
        let first = BattleEvent::BeforeFirstHit;
        if !self.listeners.observes(event) && !self.listeners.observes(first) {
            return Ok(true);
        }
        if let Source::Unit(actor) = attacker {
            if self.attack.owner != Some(actor)
                || actor == recipient
                || self.attack.targets.contains(&recipient)
            {
                return Ok(true);
            }
        }
        let friendly = attacker
            .unit()
            .is_some_and(|i| self.units[i].ally == self.units[recipient].ally);
        if friendly && !self.listeners.observes(event) {
            return Ok(true);
        }
        if !friendly && self.listeners.observes(first) {
            let current = dispatch(self, first, attacker)?;
            if !current || !self.listeners.observes(event) {
                return Ok(current);
            }
        }
        trace!(
            self,
            "before_being_attacked",
            attacker,
            recipient,
            action.label()
        );
        dispatch(self, event, recipient.into())
    }

    /// 本人受击响应和旁观者共用同一份逐目标名单。
    pub(in crate::engine) fn observes_received_attack(&self) -> bool {
        use BattleEvent::{AfterBeingAttacked, UnitAttacked};
        self.modifier_index.has_hit_healing
            || self
                .listeners
                .observes_any([AfterBeingAttacked, UnitAttacked])
    }

    pub(in crate::engine) fn dispatch_received_attack(
        &mut self,
        attacker: Source,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        damage: f64,
    ) -> Result<(), String> {
        trace!(
            self,
            "after_being_attacked",
            attacker,
            recipient,
            action.label()
        );
        let context = self.attack_event_context(attacker, Some(recipient));
        self.dispatch_reaction(
            BattleEvent::AfterBeingAttacked,
            recipient,
            action,
            Reaction::Received {
                blocked: self.attack.blocked_targets.contains(&recipient),
                recipient,
                source: attacker,
            },
            context,
        )?;
        if self.modifier_index.has_hit_healing && self.units[recipient].alive() {
            self.resolve_hit_healing(recipient)?;
        }
        // 同阵营的直接命中触发持有者响应，旁观者的敌对攻击通知保持原范围。
        if self.units[recipient].alive()
            && attacker
                .unit()
                .is_none_or(|i| self.units[i].ally != self.units[recipient].ally)
        {
            self.dispatch_event(
                BattleEvent::UnitAttacked,
                Some(recipient.into()),
                Some(action),
                None,
                EventContext {
                    change: EventResult::Received(context.attack_snapshot(), damage),
                    ..context
                },
            )?;
        }
        Ok(())
    }

    /// 本人受击处理完毕后，沿首次命中顺序一次找出两类前台受击者。
    pub(super) fn dispatch_front_attacks(
        &mut self,
        attacker: UnitId,
        action: EffectOrigin<'_>,
        recipients: &[(UnitId, f64)],
    ) -> Result<(), String> {
        use BattleEvent::{AfterFrontCharacterAttacked, AfterFrontTargetAttacked};
        if self.units[attacker].ally {
            return Ok(());
        }
        let observes = |event: BattleEvent| self.listeners.observes(event);
        let characters =
            !self.attack.front_character_notified && observes(AfterFrontCharacterAttacked);
        let targets = !self.attack.front_target_notified && observes(AfterFrontTargetAttacked);
        if !characters && !targets {
            return Ok(());
        }
        let mut front = recipients
            .iter()
            .map(|&(i, _)| i)
            .filter(|&i| {
                let u = &self.units[i];
                u.ally && u.alive() && u.on_row(BattleRow::Front)
            })
            .peekable();
        let target = if targets { front.peek().copied() } else { None };
        let character = if characters {
            front.find(|&i| self.is_participating_character(i))
        } else {
            None
        };
        self.attack.front_character_notified |= character.is_some();
        self.attack.front_target_notified |= target.is_some();
        for (event, receiver) in [
            (AfterFrontCharacterAttacked, character),
            (AfterFrontTargetAttacked, target),
        ] {
            if let Some(recipient) = receiver {
                self.dispatch_reaction(
                    event,
                    attacker,
                    action,
                    Reaction::FrontAttacked,
                    EventContext {
                        source: Some(attacker.into()),
                        target: Some(recipient),
                        change: EventResult::Attack(
                            self.attack_snapshot().expect("attack is finishing"),
                        ),
                    },
                )?;
            }
        }
        Ok(())
    }

    fn dispatch_reaction(
        &mut self,
        event: BattleEvent,
        subject: UnitId,
        action: EffectOrigin<'_>,
        reaction: Reaction,
        context: EventContext,
    ) -> Result<(), String> {
        self.with_bound_target(None, |state| {
            state.with_target_context(Default::default(), |state| {
                state.dispatch_event(
                    event,
                    Some(subject.into()),
                    Some(action),
                    Some(reaction),
                    context,
                )
            })
        })
    }

    pub(in crate::engine) fn dispatch_event(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
        action: Option<EffectOrigin<'_>>,
        reaction: Option<Reaction>,
        context: EventContext,
    ) -> Result<(), String> {
        self.sync_attribute_peaks()?;
        self.refresh_ordered()?;
        if self.event_depth >= 64 {
            return Err("runtime event recursion exceeds 64".into());
        }
        let unit = subject.and_then(Source::unit);
        let rules = self.rules();
        let tick_turn = event == BattleEvent::ActionEnd
            && unit.is_some_and(|i| {
                self.acting_unit() == Some(i)
                    && rules.turn_ticks_on_actor.contains(&self.rule_id(i))
            });
        if event == BattleEvent::TurnEnd || tick_turn {
            if let Some(actor) = unit {
                self.notify_turn_clock(actor)?;
            }
        }
        if !self.listeners.observes(event) {
            // 没有回调和计时任务时省去上下文切换，动作与回合的计数边界仍生效。
            self.limits.boundary(event, subject);
            return Ok(());
        }
        // 有响应或到期任务时才进入嵌套事件。
        self.event_depth += 1;
        let previous = std::mem::replace(&mut self.reaction, reaction);
        let previous_event = std::mem::replace(&mut self.event, context);
        if matches!(event, BattleEvent::ActionStart | BattleEvent::TurnStart) {
            self.limits.boundary(event, subject);
        }
        // 触发命中的标记已保存在事件中。监听器发起的新伤害从无标记开始。
        let previous_tag = self.damage_context.tag.take();
        let previous_snapshot = self.modifier_snapshot.take();
        let result = self
            .run_listeners(event, subject, action, tick_turn)
            .and_then(|()| {
                // 保命请求在本次事件的监听器执行完后兑现，旁观者也能收到濒死通知。
                if let Some(Reaction::Prevention {
                    recipient,
                    form_heal: Some(ratio),
                }) = self.reaction
                {
                    if self.units[recipient].pending_zero {
                        self.restore_event_hp(
                            recipient,
                            action.ok_or("missing prevention action")?,
                            |hp| Ok(hp * ratio),
                        )?;
                        self.form.as_mut().ok_or("missing protected form")?.lethal = true;
                    }
                }
                Ok(())
            });
        if matches!(event, BattleEvent::ActionEnd | BattleEvent::TurnEnd) {
            self.limits.boundary(event, subject);
        }
        self.modifier_snapshot = previous_snapshot;
        self.damage_context.tag = previous_tag;
        self.event = previous_event;
        self.reaction = previous;
        self.event_depth -= 1;
        result
    }

    /// 同一持有者的新实例序号递增。原位替换保留位置，须按序号判断施加时点。
    fn latest_target_modifier_serial(&self) -> u64 {
        let Some(target) = self.event.target else {
            return 0;
        };
        self.units[target]
            .modifiers
            .instances
            .iter()
            .map(|mark| mark.serial)
            .max()
            .unwrap_or(0)
    }

    /// 按持有者的实例和规则登记顺序，收集指定优先级的响应。
    fn modifier_responses(
        &self,
        event: BattleEvent,
        holder: Option<UnitId>,
        by_target: bool,
        include: impl Fn(i32, u64) -> bool,
    ) -> Vec<ModifierResponse<'a>> {
        let mut pending = Vec::new();
        let Some(holder) = holder else { return pending };
        for mark in &self.units[holder].modifiers.instances {
            if mark.shared() {
                continue;
            }
            let entry = self.modifier_index[mark.state.id];
            let (defaults, ranked) = if by_target {
                (entry.target_triggers, entry.priority_target_triggers)
            } else {
                (entry.triggers, entry.priority_triggers)
            };
            for (priority, rule) in defaults
                .iter()
                .map(|rule| (0, rule))
                .chain(ranked.iter().map(|(p, rule)| (*p, rule)))
            {
                if rule.event == event && include(priority, mark.serial) {
                    pending.push(ModifierResponse {
                        priority,
                        by_target,
                        holder,
                        serial: mark.serial,
                        source: mark.state.source,
                        effects: &rule.effects,
                        snapshot: mark.damage_snapshot.clone(),
                    });
                }
            }
        }
        pending
    }

    fn handling_callback(&self, event: BattleEvent, owner: UnitId, effects: &[Effect]) -> bool {
        event.guards_callback()
            && self
                .listeners
                .active_effect_hooks
                .iter()
                .any(|&(id, list)| id == owner && std::ptr::eq(list, effects))
    }

    /// 只屏蔽当前正在执行的这条规则。其他订阅者仍能看到回调新发起的效果。
    fn run_callback(
        &mut self,
        event: BattleEvent,
        owner: UnitId,
        action: Option<EffectOrigin<'_>>,
        effects: &'a [Effect],
    ) -> Result<(), String> {
        if event.guards_callback() {
            self.listeners.active_effect_hooks.push((owner, effects));
        }
        let result = self.apply_effects(
            owner,
            action.unwrap_or(EffectOrigin::Action("event")),
            effects,
        );
        if event.guards_callback() {
            self.listeners.active_effect_hooks.pop();
        }
        result
    }

    fn run_modifier_response(
        &mut self,
        response: ModifierResponse<'a>,
        event: BattleEvent,
        action: Option<EffectOrigin<'_>>,
    ) -> Result<(), String> {
        if self.handling_callback(event, response.source, response.effects) {
            return Ok(());
        }
        let holder = &self.units[response.holder];
        if !(holder.alive()
            || event == BattleEvent::BeforeIncapacitation && holder.pending_zero_on_field())
            || !holder
                .modifiers
                .instances
                .iter()
                .any(|m| m.serial == response.serial)
        {
            return Ok(());
        }
        let summon = self.current_summon.take();
        let old = std::mem::replace(&mut self.modifier_snapshot, response.snapshot);
        let result = self.run_callback(event, response.source, action, response.effects);
        self.modifier_snapshot = old;
        self.current_summon = summon;
        result
    }

    fn run_listeners(
        &mut self,
        event: BattleEvent,
        source: Option<Source>,
        action: Option<EffectOrigin<'_>>,
        tick_turn: bool,
    ) -> Result<(), String> {
        let subject = source.and_then(Source::unit);
        let subject_axis = match source {
            Some(Source::Axis(i)) => Some(i),
            _ => None,
        };
        // 主人的单位计时仍按原主体推进，具名监听另可精确限定这次施放的召唤轴。
        let listener_axis = subject_axis.or(self.event.summon_skill_axis());
        // 订阅名仅用于筛选。子效果继续沿用原动作或变量名。
        let source_name = match self.event.change {
            EventResult::Effect(kind) => self.listeners.names.lookup(kind.name()),
            EventResult::ModifierWrite { key, .. }
            | EventResult::RejectedModifier(key)
            | EventResult::RemovedModifier(key) => {
                self.listeners.names.lookup(self.modifier_index[key].name)
            }
            _ => action.and_then(|source| match source {
                // 同一动作的多段事件复用已绑定的监听名。嵌套效果可提供独立来源。
                EffectOrigin::Action(name) => match self.current_action {
                    Some(a) if std::ptr::eq(name, a.definition.id.as_str()) => a.event_name,
                    _ => self.listeners.names.lookup(name),
                },
                EffectOrigin::Variable(key) => self.listeners.value_sources.get(key).copied(),
            }),
        };
        let entry = self.listeners.by_event[event as usize];
        let recipient_event = event.is_recipient_reaction();
        let sprite_event = matches!(
            event,
            BattleEvent::MemospriteEnter | BattleEvent::MemospriteExit
        );
        let global = event.is_global();
        let mut removals = Vec::new();
        if entry.ticks_modifiers {
            let report = self.listeners.observes(BattleEvent::ModifierRemoved);
            // Settle all expiry before callbacks. Future-wave units are absent here.
            #[cfg(feature = "diagnostics")]
            let mut expired = vec![];
            let mut any_expired = false;
            let mut deferred_hp = Vec::new();
            let mut energy = Vec::new();
            let turn_events = [BattleEvent::TurnStart, BattleEvent::TurnEnd];
            for index in 0..self.public_order.len() {
                let owner = self.public_order[index];
                let unit = &mut self.units[owner];
                if unit.absent && !(event == BattleEvent::TurnEnd && subject == Some(owner)) {
                    continue;
                }
                let owner_is_subject = subject == Some(owner);
                let before = unit.modifiers.instances.len();
                let mut record = |_id: ModifierId, source: UnitId, amount: u8| {
                    if report {
                        removals.push((owner, _id, source));
                    }
                    if amount > 0 {
                        energy.push((owner, _id, amount));
                    }
                    #[cfg(feature = "diagnostics")]
                    if self.trace {
                        expired.push((Source::Unit(owner), _id));
                    }
                };
                unit.modifiers
                    .tick(event, subject, owner_is_subject, &mut record);
                if tick_turn && owner_is_subject {
                    // 不派发自然回合事件，空主体使按施加者计时的状态保持原寿命。
                    for boundary in turn_events {
                        unit.modifiers.tick(boundary, None, true, &mut record);
                    }
                }
                if unit.modifiers.instances.len() != before {
                    any_expired = true;
                    if self.has_status_links() {
                        deferred_hp.push(owner);
                    } else {
                        self.refresh_expired_hp(owner)?;
                    }
                }
            }
            if self.has_status_links() {
                self.sync_status_clocks(event, &mut deferred_hp);
                if tick_turn {
                    for boundary in turn_events {
                        self.sync_status_clocks(boundary, &mut deferred_hp);
                    }
                }
                for owner in deferred_hp {
                    self.refresh_expired_hp(owner)?;
                }
            }
            if any_expired {
                self.sync_banger_caps();
                self.sync_inherited_hp()?;
            }
            self.sync_speeds()?;
            self.sync_attribute_peaks()?;
            for s in &mut self.summons {
                if self.axes[s.axis].active(&self.units) {
                    s.modifiers
                        .tick(event, subject, subject_axis == Some(s.axis), |_id, _, _| {
                            #[cfg(feature = "diagnostics")]
                            if self.trace {
                                expired.push((TraceAxis(s.axis), _id));
                            }
                        });
                }
            }
            // 首次回能就可能改变同批到期的其他实例所对应的生命或上限。
            energy.retain(|&(owner, _, _)| self.full_hp_at_removal(owner));
            for (owner, id, amount) in energy {
                self.grant_full_hp_energy(owner, id, amount)?;
            }
            #[cfg(feature = "diagnostics")]
            {
                for (owner, id) in &expired {
                    self.emit(
                        "modifier_expired",
                        *owner,
                        Some(*owner),
                        Some(self.modifier_index[*id].name),
                        TraceData::Value(None),
                    );
                }
                self.record_expired_weaknesses(&expired, action);
            }
        }
        // Expire every applicable status before any listener can dispatch nested
        // events. Global events have no unit subject; absent future-wave owners
        // have not entered the battle and their lifetimes have not started.
        let mut next = entry.expiry;
        while let Some(t) = self.listeners.hooks.get_mut(next) {
            next = t.next_expiry;
            if t.clock.remaining == Some(0) {
                continue;
            }
            match t.owner {
                HookOwner::Summon(None) => {}
                HookOwner::Summon(Some(i)) => {
                    let axis = self.summons[i.0].axis;
                    if (global || subject_axis == Some(axis)) && self.axes[axis].active(&self.units)
                    {
                        t.clock.tick();
                    }
                }
                HookOwner::Unit(id) if global => {
                    let unit = &self.units[id];
                    if unit.entry.is_some() && !unit.absent {
                        t.clock_for(id).tick();
                    }
                }
                HookOwner::Unit(_) => {
                    if let Some(actor) = subject
                        .filter(|i| t.spec.owner == EventId::Unit(self.units[*i].spec.rule_id))
                    {
                        t.clock_for(actor).tick();
                    }
                }
            }
        }
        // 先结清同一时点的状态、链接和监听寿命，再响应每个到期实例。
        for (owner, key, source) in removals {
            self.notify_modifier_removed(owner, key, source)?;
        }
        if entry.reacts_phases {
            self.phase_event(event, subject)?;
        }
        let mut pending = Vec::new();
        let mut event_serial = 0;
        if entry.reacts_modifiers {
            pending = self.modifier_responses(event, subject, false, |_, _| true);
            if !pending.is_empty() {
                event_serial = self.latest_target_modifier_serial();
            }
            // 有主体响应的档位留到主体执行完再收集目标，其他档位现在固定实例。
            let targets = self.modifier_responses(event, self.event.target, true, |priority, _| {
                !pending.iter().any(|r| r.priority == priority)
            });
            pending.extend(targets);
            pending.sort_by_key(|response| response.priority);
        }
        let mut responses = pending.into_iter().peekable();
        let mut same_tier = Vec::new().into_iter();
        let mut before_subjects = None;
        // 场景监听已在建场时排序。同档依次执行主体状态、目标状态和场景监听。
        let mut next = entry.first;
        loop {
            if event == BattleEvent::BeforeIncapacitation
                && subject.is_some_and(|i| !self.units[i].pending_zero)
            {
                return Ok(());
            }
            let hook = self.listeners.hooks.get(next);
            if let Some(response) = same_tier
                .next()
                .or_else(|| responses.next_if(|r| hook.is_none_or(|t| r.priority <= t.priority)))
            {
                if response.by_target {
                    self.run_modifier_response(response, event, action)?;
                    continue;
                }
                let priority = response.priority;
                let tier_serial =
                    *before_subjects.get_or_insert_with(|| self.latest_target_modifier_serial());
                self.run_modifier_response(response, event, action)?;
                if responses.peek().is_none_or(|r| r.priority != priority) {
                    // 保留事件开始时的实例，并纳入本档主体刚施加的状态。
                    // 更早档位移除重加的实例不能接替旧响应。
                    same_tier = self
                        .modifier_responses(event, self.event.target, true, |p, serial| {
                            p == priority && (serial <= event_serial || serial > tier_serial)
                        })
                        .into_iter();
                    before_subjects = None;
                }
                continue;
            }
            let Some(t) = hook else { break };
            let index = next;
            next = t.next;
            if t.clock.remaining == Some(0)
                || t.source_name.is_some_and(|id| Some(id) != source_name)
                || t.spec.subject.as_ref().is_some_and(|id| match id {
                    EventId::Unit(first) => !subject.is_some_and(|i| self.rule_id(i) == *first),
                    EventId::Axis(name) => {
                        let from_axis = listener_axis.is_some_and(|i| &self.axes[i].id == id);
                        let from_opening = self
                            .public_ids
                            .opening
                            .as_ref()
                            .is_some_and(|(actor, key)| subject == Some(*actor) && name == key);
                        !from_axis && !from_opening
                    }
                    EventId::Timer { .. } => {
                        unreachable!("timer triggers use their owner and action key")
                    }
                })
            {
                continue;
            }
            let (owner, summon) = match t.owner {
                HookOwner::Unit(current) => {
                    let original =
                        subject.filter(|i| t.spec.owner == EventId::Unit(self.rule_id(*i)));
                    // 嵌套召唤只改变后续事件的当前实例。本人响应始终跟随本次事件。
                    if recipient_event
                        || t.spec.subject.as_ref() == Some(&t.spec.owner)
                        || (sprite_event && original.is_some())
                    {
                        let Some(owner) = original else {
                            continue;
                        };
                        (owner, None)
                    } else {
                        (current, None)
                    }
                }
                HookOwner::Summon(Some(i)) if !recipient_event => {
                    let axis = &self.axes[self.summons[i.0].axis];
                    if !axis.active(&self.units) {
                        continue;
                    }
                    (axis.unit(), Some(i))
                }
                HookOwner::Summon(_) => continue,
            };
            let listener = &self.units[owner];
            if listener.absent {
                continue;
            }
            if !listener.alive() {
                let can_respond = match event {
                    // 同段承伤的防护者在死亡结算前仍能保护队友。
                    BattleEvent::BeforeIncapacitation | BattleEvent::HpGuardCheck => {
                        listener.pending_zero_on_field()
                    }
                    BattleEvent::HpLost => listener.pending_zero && subject == Some(owner),
                    BattleEvent::Death | BattleEvent::DeathRattle | BattleEvent::MemospriteExit => {
                        subject == Some(owner)
                    }
                    _ => false,
                };
                if !can_respond {
                    continue;
                }
            }
            if self.handling_callback(event, owner, &t.spec.effects) {
                continue;
            }
            let t = &mut self.listeners.hooks[index];
            let clock = t.clock_for(owner);
            if clock.remaining == Some(0) {
                continue;
            }
            if let Some(left) = &mut clock.remaining {
                *left -= 1;
            }
            let effects = &t.spec.effects;
            #[cfg(feature = "diagnostics")]
            self.emit(
                "trigger",
                self.trace_actor(owner, summon),
                source,
                action.map(EffectOrigin::label),
                TraceData::Value(None),
            );
            let previous = std::mem::replace(&mut self.current_summon, summon);
            let result = self.run_callback(event, owner, action, effects);
            self.current_summon = previous;
            result?;
        }
        Ok(())
    }

    #[cfg(feature = "diagnostics")]
    /// 按 trace 开关与条数上限保存诊断记录。
    pub(in crate::engine) fn emit(
        &mut self,
        kind: &str,
        actor: impl Into<Source>,
        target: Option<Source>,
        action: Option<&str>,
        data: TraceData<'_>,
    ) {
        if !self.trace {
            return;
        }
        if self.events.len() >= TRACE_LIMIT {
            self.trace_truncated = true;
            return;
        }
        let actor = actor.into();
        let (amount, hit, cast) = match data {
            TraceData::Value(amount) => (amount, None, None),
            TraceData::Damage(amount, hit) => (Some(amount), Some(hit), None),
            TraceData::Action(id, kind) => (None, None, Some((id, kind))),
        };
        let unit = if self.interval_trace {
            cast.map(|(id, _)| id)
                .or_else(|| self.source_actor(actor))
                .filter(|&id| !self.is_opening_event(id))
        } else {
            None
        };
        let identity = |source| match source {
            Source::Unit(i) => self.public_ids.source(i),
            TraceAxis(i) => self.public_ids.axis(&self.axes[i].id),
        };
        // 与 DamageResolved 共用本击的分类，后续目标的回调可能已改变别名。
        let attack = hit.and_then(|h| h.attack_type);
        self.events.push(crate::diagnostics::Event {
            index: self.events.len() as u32,
            av: self.timeline.now(),
            kind: kind.into(),
            actor: identity(actor),
            source_unit: unit.map(|id| self.public_ids.unit(id)),
            source_ally: unit.map(|id| self.units[id].ally),
            action_kind: cast.filter(|_| self.interval_trace).map(|(_, kind)| kind),
            target: target.map(identity),
            action: action.map(str::to_owned),
            amount,
            critical: hit.map(|h| h.critical),
            attack_type: attack.map(|a| a.original),
            regarded_attack_type: attack.and_then(|a| a.regarded_as),
        });
    }

    /// 扣血先触发本人阈值效果，耗血或命中监听结束后再判定是否进入无法战斗。
    pub(in crate::engine) fn settle_hp_loss(
        &mut self,
        target: UnitId,
        context: EventContext,
        action: EffectOrigin<'_>,
        broken: &[shield::Layer],
    ) -> Result<(), String> {
        let target = self.hp_recipient(target);
        let zero = self.prepare_loss(target, context)?;
        self.notify_loss(target, context, action, broken, zero)?;
        if zero && !self.defer_death(target, context) {
            let context = EventContext {
                target: Some(target),
                ..context
            };
            self.intercept_loss(target, context, action)?;
            self.guard_loss(target, action)?;
            self.finish_guard_window();
            self.finish_loss(target, context, action)?;
        }
        Ok(())
    }

    /// 紧接每次实际扣血登记。一个目标在同段内可能收到多份伤害。
    pub(in crate::engine) fn prepare_loss(
        &mut self,
        target: UnitId,
        context: EventContext,
    ) -> Result<bool, String> {
        self.sync_shared_hp(target);
        self.sync_sprite_hp(target);
        let loss = context.value(EventValue::HpLoss, None)?;
        if loss > 0.0 {
            let unit = &mut self.units[target];
            unit.health.accumulated_hp_loss = finite(
                unit.health.accumulated_hp_loss + loss,
                "accumulated HP loss",
            )?;
            if !self.speed_targets.is_empty() {
                self.sync_speeds()?;
            }
        }
        let zero = loss > 0.0 && self.units[target].hp == 0.0;
        if zero {
            self.units[target].pending_zero = true;
        }
        // 即使没有订阅损血事件，状态监听也应看到每个目标实际扣血的顺序。
        self.refresh_ordered()?;
        Ok(zero)
    }

    pub(in crate::engine) fn notify_loss(
        &mut self,
        target: UnitId,
        context: EventContext,
        action: EffectOrigin<'_>,
        broken: &[shield::Layer],
        zero: bool,
    ) -> Result<(), String> {
        if context.value(EventValue::HpLoss, None)? > 0.0 {
            use BattleEvent::{
                AllyHpLost, AllyHpLostOncePerAttack, FrontCharacterHpLost, HpConsumed, HpLost,
                UnitHpLost,
            };
            // 失去生命的单位可能代替原目标承伤。后续命中与破盾仍按原上下文结算。
            let context = EventContext {
                target: Some(target),
                ..context
            };
            let notify = |state: &mut Self, event, reaction| {
                state.dispatch_event(event, Some(target.into()), Some(action), reaction, context)
            };
            let observes_loss = self.listeners.observes(HpLost);
            if self.units[target].ally && self.listeners.observes(AllyHpLostOncePerAttack) {
                let in_attack = context.attack_snapshot().is_some_and(|hit| {
                    self.attack.snapshot.is_some_and(|frame| frame.id == hit.id)
                });
                if !in_attack || !self.attack.hp_loss_targets.contains(&target) {
                    if in_attack {
                        self.attack.hp_loss_targets.push(target);
                    }
                    notify(self, AllyHpLostOncePerAttack, None)?;
                }
            }
            if !zero && self.units[target].ally && self.listeners.observes(AllyHpLost) {
                notify(self, AllyHpLost, None)?;
            }
            let unit = &self.units[target];
            if unit.alive()
                && self.is_participating_character(target)
                && unit.on_row(BattleRow::Front)
                && self.listeners.observes(FrontCharacterHpLost)
            {
                notify(self, FrontCharacterHpLost, None)?;
            }
            let reaction = || Some(Reaction::HpLoss { recipient: target });
            if observes_loss {
                notify(self, HpLost, reaction())?;
            }
            if self.listeners.observes(UnitHpLost) {
                notify(self, UnitHpLost, reaction())?;
            }
            self.notify_hp_guard(target, action, context)?;
            self.notify_hp_change(target, context.source, action, false)?;
            if matches!(context.change, EventResult::Consumption { .. }) {
                notify(self, HpConsumed, None)?;
            }
        }
        if let Some(report) = context.damage() {
            if report.counts_as_hit {
                self.dispatch_event(
                    BattleEvent::Hit,
                    context.source,
                    Some(action),
                    None,
                    context,
                )?;
            }
            // 击破等独立伤害也完成结算。复用扣盾扣血时的快照，避免命中监听器的嵌套攻击改写读数。
            let resolved = BattleEvent::DamageResolved;
            if self.listeners.observes(resolved) {
                self.dispatch_event(resolved, context.source, Some(action), None, context)?;
            }
        }
        for &layer in broken {
            self.shield_event(
                BattleEvent::ShieldBroken,
                context.target.unwrap_or(target),
                layer,
                Some(action),
            )?;
        }
        Ok(())
    }

    pub(in crate::engine) fn intercept_loss(
        &mut self,
        target: UnitId,
        context: EventContext,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.units[target].pending_zero {
            self.dispatch_event(
                BattleEvent::BeforeIncapacitation,
                Some(target.into()),
                Some(action),
                Some(Reaction::Prevention {
                    recipient: target,
                    form_heal: None,
                }),
                context,
            )?;
        }
        Ok(())
    }

    pub(in crate::engine) fn guard_loss(
        &mut self,
        target: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.units[target].pending_zero {
            self.shared_death_guard(target, action)?;
        }
        Ok(())
    }

    /// 没有所属动作的波次与场地伤害，共享免死只持续到本段所有人处理完。
    pub(in crate::engine) fn finish_guard_window(&mut self) {
        if self.current_action.is_none() {
            self.protected_allies.clear();
        }
    }

    pub(in crate::engine) fn finish_loss(
        &mut self,
        target: UnitId,
        context: EventContext,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if std::mem::take(&mut self.units[target].pending_zero) && self.units[target].hp == 0. {
            let unit = &self.units[target];
            let next = self
                .rules()
                .enemy_phases
                .get(&unit.spec.rule_id)
                .and_then(|phases| phases.get(unit.phase as usize - 1));
            if !unit.ally && next.is_some() {
                self.pending_phases.push(target);
                return Ok(());
            }
            self.resolve_death(target, context, action, true)?;
        }
        Ok(())
    }

    /// 普通复活和独立单位触发的复活共用恢复流程，保留行动距离。
    pub(in crate::engine) fn restore_reviving_unit(
        &mut self,
        target: UnitId,
        _action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        let r = self.units[target]
            .spec
            .revival
            .ok_or("revival state missing policy")?;
        if !(r.hp_fraction > 0.0 && r.hp_fraction <= 1.0) {
            return Err("revival HP fraction must be in (0, 1]".into());
        }
        let unit = &mut self.units[target];
        unit.revivals_left -= 1;
        let hp = finite(unit.health.max_hp * r.hp_fraction, "revival hp")?
            .min(unit.health.recoverable_hp_cap);
        let recovered_from_zero = unit.hp == 0. && hp > 0.;
        unit.hp = hp;
        self.sync_restored_hp(target)?;
        trace!(
            self,
            "revive",
            target,
            target,
            _action.label(),
            self.units[target].hp
        );
        self.notify_hp_change(target, Some(target.into()), _action, recovered_from_zero)
    }

    /// 对应 ForceKill 的静默死亡并允许复活。直接归零，保留复活次数消耗和召唤物清理。
    pub(super) fn force_defeat_self(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if !self.units[actor].alive() {
            return Ok(());
        }
        self.units[actor].hp = 0.;
        self.sync_shared_hp(actor);
        self.sync_sprite_hp(actor);
        self.refresh_ordered()?;
        self.sync_speeds()?;
        let context = EventContext {
            target: Some(actor),
            ..Default::default()
        };
        self.resolve_death(actor, context, action, false)
    }

    /// 普通死亡先通知监听器，静默死亡与普通死亡共用复活和退场处理。
    fn resolve_death(
        &mut self,
        target: UnitId,
        context: EventContext,
        action: EffectOrigin<'_>,
        notify_death: bool,
    ) -> Result<(), String> {
        // 施加者死亡后移除伤害监听。已经占据的生命由目标自身持有。
        if self.occupation.is_some_and(|rule| rule.owner == target) {
            self.occupation = None;
        }
        trace!(self, "death", target, target, action.label());
        self.cancel_inserts_on_death(target);
        if self.units[target].ally && self.rules().aha_moment.is_some() {
            self.revoke_elation_bonus(target, None);
            self.sync_banger_caps();
        }
        let notify = |state: &mut Self, event| {
            state.dispatch_event(event, Some(target.into()), Some(action), None, context)
        };
        let mut record = self.capture_death_record(target);
        if notify_death {
            self.with_death_record(&mut record, |state| notify(state, BattleEvent::Death))?;
        }
        self.units[target].shields = Default::default();
        self.clear_team_shields(target);
        if self.units[target].revivals_left > 0 && !self.units[target].alive() {
            if !self.notify_independent_death(target, action)? {
                self.restore_reviving_unit(target, action)?;
            }
            notify(self, BattleEvent::Revive)?;
        } else if !self.units[target].alive() {
            if self.units[target].ally {
                self.dismiss_summons(target);
            }
            // 部位独自退场后，后续回调中的主体生命变化也不能写回该历史实例。
            self.units[target].hp_owner = None;
            self.queue_reporter_photo(target)?;
            self.with_death_record(&mut record, |state| {
                if !state.units[target].ally {
                    state.defeated_enemies += 1;
                    notify(state, BattleEvent::EnemyDefeated)?;
                }
                state.notify_kill(target, context, action)
            })?;
        }
        if self.units[target].ally && !self.units[target].alive() {
            self.retire_after_death(target)?;
        }
        Ok(())
    }
    fn notify_kill(
        &mut self,
        target: UnitId,
        context: EventContext,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        // 主动耗血和开场直接扣血均没有击杀者或可反击的攻击者。
        if context.damage().is_none() {
            return Ok(());
        }
        let Some(source) = context.source else {
            return Ok(());
        };
        if self.units[target].alive() || self.is_opening_event(target) {
            return Ok(());
        }
        let hostile = match source {
            Source::Unit(actor) => self.units[actor].ally != self.units[target].ally,
            Source::Axis(axis) => self.axes[axis].is_enemy(&self.units) == self.units[target].ally,
        };
        if hostile {
            self.dispatch_event(BattleEvent::Kill, Some(source), Some(action), None, context)?;
        }
        if self.listeners.observes(BattleEvent::DeathRattle) {
            self.dispatch_reaction(
                BattleEvent::DeathRattle,
                target,
                action,
                Reaction::DeathRattle {
                    recipient: target,
                    source,
                },
                context,
            )?;
        }
        Ok(())
    }
}
