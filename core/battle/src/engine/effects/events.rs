//! 监听器到期、事件分派、复活与回放记录。
use crate::engine::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) enum Source {
    Unit(usize),
    Axis(usize),
}
impl Source {
    pub(in crate::engine) fn unit(self) -> Option<usize> {
        match self {
            Self::Unit(i) => Some(i),
            Self::Axis(_) => None,
        }
    }
}
impl From<usize> for Source {
    fn from(i: usize) -> Self {
        Self::Unit(i)
    }
}
impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn source_attack_type(&self, source: Source) -> AttackType {
        match source {
            Source::Unit(i) => self.hit_attack_type(i),
            Source::Axis(_) => self.damage_attack_type.unwrap_or(AttackType::Insert),
        }
    }
    pub(in crate::engine) fn dispatch_source(
        &mut self,
        event: BattleEvent,
        source: Source,
        action: &str,
    ) -> Result<(), String> {
        self.dispatch_event(
            event,
            Some(source),
            Some(action),
            None,
            EventContext {
                source: Some(source),
                target: self.bound_target,
                change: EventResult::None,
            },
        )
    }
    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) fn trace_actor(&self, actor: usize, summon: Option<SummonId>) -> Source {
        summon.map_or(Source::Unit(actor), |i| TraceAxis(self.summons[i.0].axis))
    }
    pub(in crate::engine) fn dispatch_turn(
        &mut self,
        event: BattleEvent,
        axis: usize,
    ) -> Result<(), String> {
        match self.axes[axis].kind {
            AxisKind::Normal(id) => self.dispatch(event, Some(id.0), None),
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
            AxisKind::Independent(_) | AxisKind::Countdown => unreachable!("natural turn"),
        }
    }
    /// 从自然弱点与当前活动状态合成单位弱点。
    pub(in crate::engine) fn weakness_state(
        &self,
        owner: usize,
    ) -> Option<crate::weakness::WeaknessState> {
        let mechanics = &self.input.mechanics;
        let unit = &self.units[owner];
        let natural = mechanics.natural_weaknesses.get(unit.spec.id)?;
        let attached = unit.modifiers.instances.iter().flat_map(|instance| {
            mechanics
                .modifier_weaknesses
                .get(&instance.state.id)
                .into_iter()
                .flatten()
                .copied()
        });
        Some(crate::weakness::WeaknessState::compose(natural, attached))
    }

    #[cfg(feature = "diagnostics")]
    /// 合成弱点变化时输出诊断记录。
    pub(in crate::engine) fn record_weakness_change(
        &mut self,
        owner: usize,
        before: Option<crate::weakness::WeaknessState>,
        action: Option<&str>,
    ) {
        let after = self.weakness_state(owner);
        if before != after {
            if let Some(after) = after {
                // Observation only; this is not a native OnBeingStackWeakness callback.
                trace!(
                    self,
                    "weakness_count",
                    owner,
                    Some(owner),
                    action,
                    Some(after.all.len() as f64),
                    None,
                );
            }
        }
    }

    /// 先处理适用状态到期，再按声明顺序运行事件监听器。
    pub(in crate::engine) fn dispatch(
        &mut self,
        event: BattleEvent,
        subject: Option<usize>,
        action: Option<&str>,
    ) -> Result<(), String> {
        let source = subject.map(Source::Unit);
        let target = match event {
            BattleEvent::ActionStart | BattleEvent::BeforeSkillUse | BattleEvent::ActionEnd => {
                self.bound_target
            }
            _ => None,
        };
        self.dispatch_event(
            event,
            source,
            action,
            None,
            EventContext {
                source,
                target,
                change: EventResult::None,
            },
        )
    }

    /// Enter the receiver's own listener context with the actual attack source.
    pub(in crate::engine) fn dispatch_received_attack(
        &mut self,
        attacker: Source,
        recipient: usize,
        action: &str,
    ) -> Result<(), String> {
        trace!(
            self,
            "after_being_attacked",
            attacker,
            Some(recipient),
            Some(action),
            None,
            None,
        );
        self.dispatch_reaction(
            BattleEvent::AfterBeingAttacked,
            recipient,
            action,
            Reaction::Received {
                recipient,
                source: attacker,
            },
            EventContext {
                source: Some(attacker),
                target: Some(recipient),
                change: EventResult::None,
            },
        )
    }

    fn dispatch_reaction(
        &mut self,
        event: BattleEvent,
        recipient: usize,
        action: &str,
        reaction: Reaction,
        context: EventContext,
    ) -> Result<(), String> {
        let previous_bound = self.bound_target.take();
        let previous_target = self.context_target.take();
        let result = self.dispatch_event(
            event,
            Some(recipient.into()),
            Some(action),
            Some(reaction),
            context,
        );
        self.bound_target = previous_bound;
        self.context_target = previous_target;
        result
    }

    pub(in crate::engine) fn dispatch_event(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
        action: Option<&str>,
        reaction: Option<Reaction>,
        context: EventContext,
    ) -> Result<(), String> {
        if self.event_depth >= 64 {
            return Err("runtime event recursion exceeds 64".into());
        }
        self.event_depth += 1;
        let previous = std::mem::replace(&mut self.reaction, reaction);
        let previous_event = std::mem::replace(&mut self.event, context);
        let subject_axis = match subject {
            Some(Source::Axis(i)) => Some(i),
            _ => None,
        };
        if matches!(event, BattleEvent::ActionStart | BattleEvent::TurnStart) {
            self.limits.boundary(event);
        }
        let result =
            self.run_listeners(event, subject.and_then(Source::unit), action, subject_axis);
        if matches!(event, BattleEvent::ActionEnd | BattleEvent::TurnEnd) {
            self.limits.boundary(event);
        }
        self.event = previous_event;
        self.reaction = previous;
        self.event_depth -= 1;
        result
    }

    fn run_listeners(
        &mut self,
        event: BattleEvent,
        subject: Option<usize>,
        action: Option<&str>,
        subject_axis: Option<usize>,
    ) -> Result<(), String> {
        let entry = self.by_event[event as usize];
        let subject_id = subject_axis
            .map(|i| self.axes[i].id)
            .or_else(|| subject.map(|i| self.units[i].spec.id));
        let recipient_event = event.is_recipient_reaction();
        let global = event.is_global();
        if entry.ticks_modifiers {
            #[cfg(feature = "diagnostics")]
            let weakness_before: Vec<_> =
                if !self.trace || self.input.mechanics.modifier_weaknesses.is_empty() {
                    Vec::new()
                } else {
                    (0..self.units.len())
                        .map(|i| self.weakness_state(i))
                        .collect()
                };
            // Settle all expiry before callbacks. Future-wave units are absent here.
            #[cfg(feature = "diagnostics")]
            let mut expired = vec![];
            for (owner, unit) in self.units.iter_mut().enumerate() {
                let owner_is_subject =
                    if recipient_event || event == BattleEvent::NormalTurnStartEnd {
                        subject == Some(owner)
                    } else {
                        subject_id == Some(unit.spec.id)
                    };
                let before = unit.modifiers.instances.len();
                unit.modifiers
                    .tick(event, subject.zip(subject_id), owner_is_subject, |_id| {
                        #[cfg(feature = "diagnostics")]
                        if self.trace {
                            expired.push((Source::Unit(owner), _id.to_owned()));
                        }
                    });
                if unit.modifiers.instances.len() != before {
                    unit.refresh_hp_limits()?;
                }
            }
            self.sync_speeds()?;
            for s in &mut self.summons {
                if self.axes[s.axis].active(&self.units) {
                    s.modifiers.tick(
                        event,
                        subject.zip(subject_id),
                        subject_axis == Some(s.axis),
                        |_id| {
                            #[cfg(feature = "diagnostics")]
                            if self.trace {
                                expired.push((TraceAxis(s.axis), _id.to_owned()));
                            }
                        },
                    );
                }
            }
            #[cfg(feature = "diagnostics")]
            for (_owner, _id) in expired {
                self.emit(
                    "modifier_expired",
                    _owner,
                    Some(_owner),
                    Some(&_id),
                    None,
                    None,
                );
            }
            #[cfg(feature = "diagnostics")]
            for (owner, before) in weakness_before.into_iter().enumerate() {
                self.record_weakness_change(owner, before, action);
            }
        }
        // Expire every applicable status before any listener can dispatch nested
        // events. Global events have no unit subject; absent future-wave owners
        // have not entered the battle and their lifetimes have not started.
        let mut next = entry.expiry;
        while let Some(t) = self.hooks.get_mut(next) {
            next = t.next_expiry;
            if t.clock.remaining == Some(0) {
                continue;
            }
            if let Some(i) = t.summon {
                let axis = self.summons[i.0].axis;
                if (global || subject_axis == Some(axis)) && self.axes[axis].active(&self.units) {
                    t.clock.tick();
                }
            } else if t.instance_clocks.is_some() {
                for (owner, unit) in self.units.iter().enumerate() {
                    if (global || subject == Some(owner)) && unit.spec.id == t.spec.owner {
                        t.clock_for(owner).tick();
                    }
                }
            } else if let Some(owner) = self.units.iter().position(|u| u.spec.id == t.spec.owner) {
                if global || subject == Some(owner) {
                    t.clock.tick();
                }
            }
        }
        // 游标保存在当前调用栈，嵌套事件可以独立遍历同一条链。
        let mut next = entry.first;
        while let Some(t) = self.hooks.get(next) {
            let index = next;
            next = t.next;
            if t.clock.remaining == Some(0)
                || t.spec
                    .subject
                    .as_deref()
                    .is_some_and(|id| Some(id) != subject_id)
                || t.spec.action.as_deref().is_some_and(|a| Some(a) != action)
            {
                continue;
            }
            let owners: Vec<usize> = if recipient_event {
                // A duplicate ID in another slot or wave cannot take this callback.
                subject
                    .filter(|_| subject_id == Some(&t.spec.owner))
                    .into_iter()
                    .collect()
            } else if let Some(i) = t.summon {
                let axis = &self.axes[self.summons[i.0].axis];
                if !axis.active(&self.units) {
                    continue;
                }
                vec![axis.unit()]
            } else {
                let limit = if t.instance_clocks.is_some() {
                    usize::MAX
                } else {
                    1
                };
                self.units
                    .iter()
                    .enumerate()
                    .filter_map(|(owner, unit)| (unit.spec.id == t.spec.owner).then_some(owner))
                    .take(limit)
                    .collect()
            };
            for owner in owners {
                if event == BattleEvent::BeforeIncapacitation
                    && subject.is_some_and(|i| !self.units[i].pending_zero)
                {
                    return Ok(());
                }
                if event == BattleEvent::HpLost
                    && !self.units[owner].alive()
                    && !self.units[owner].pending_zero
                {
                    continue;
                }
                // 生命暂时归零时，允许本人执行保命监听器。
                if !self.units[owner].alive()
                    && !(matches!(
                        event,
                        BattleEvent::Death
                            | BattleEvent::DeathRattle
                            | BattleEvent::HpLost
                            | BattleEvent::BeforeIncapacitation
                    ) && subject == Some(owner))
                {
                    continue;
                }
                let t = &mut self.hooks[index];
                let clock = t.clock_for(owner);
                if clock.remaining == Some(0) {
                    continue;
                }
                if let Some(left) = &mut clock.remaining {
                    *left -= 1;
                }
                let effects = &t.spec.effects;
                let summon = t.summon;
                #[cfg(feature = "diagnostics")]
                self.emit(
                    "trigger",
                    self.trace_actor(owner, summon),
                    subject_axis
                        .map(TraceAxis)
                        .or_else(|| subject.map(Source::Unit)),
                    action,
                    None,
                    None,
                );
                let previous = self.current_summon;
                self.current_summon = summon;
                let result = self.apply_effects(owner, action.unwrap_or("event"), effects);
                self.current_summon = previous;
                result?;
            }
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
        amount: Option<f64>,
        critical: Option<bool>,
    ) {
        if !self.trace {
            return;
        }
        if self.events.len() >= TRACE_LIMIT {
            self.trace_truncated = true;
            return;
        }
        let actor = actor.into();
        let actor_id = match actor {
            Source::Unit(i) => self.units[i].spec.id,
            TraceAxis(i) => self.axes[i].id,
        };
        let attack_type = (kind == "damage").then(|| self.source_attack_type(actor));
        self.events.push(crate::diagnostics::Event {
            index: self.events.len() as u32,
            av: self.timeline.now(),
            kind: kind.into(),
            actor: actor_id.to_owned(),
            target: target.map(|t| {
                match t {
                    Source::Unit(i) => self.units[i].spec.id,
                    TraceAxis(i) => self.axes[i].id,
                }
                .to_owned()
            }),
            action: action.map(str::to_owned),
            amount,
            critical,
            attack_type,
            regarded_attack_type: attack_type.and_then(|original| {
                actor
                    .unit()
                    .and_then(|i| self.regarded_hit_attack_type(i, original))
            }),
        });
    }

    /// 扣血先触发本人阈值效果，耗血或命中监听结束后再判定是否进入无法战斗。
    pub(in crate::engine) fn settle_hp_loss(
        &mut self,
        target: usize,
        context: EventContext,
        action: &str,
        broken: &[shield::Layer],
    ) -> Result<(), String> {
        let loss = context.value(EventValue::HpLoss)?;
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
        let hooks = self.by_event[BattleEvent::HpLost as usize];
        if loss > 0.0
            && (hooks.first < self.hooks.len()
                || hooks.expiry < self.hooks.len()
                || hooks.ticks_modifiers)
        {
            self.dispatch_event(
                BattleEvent::HpLost,
                Some(target.into()),
                Some(action),
                Some(Reaction::HpLoss { recipient: target }),
                context,
            )?;
        }
        if matches!(context.change, EventResult::Consumption { .. }) && loss > 0.0 {
            self.dispatch_event(
                BattleEvent::HpConsumed,
                Some(target.into()),
                Some(action),
                None,
                context,
            )?;
        }
        if context
            .damage()
            .is_some_and(|report| report.attack_type.is_some())
        {
            self.dispatch_event(
                BattleEvent::Hit,
                context.source,
                Some(action),
                None,
                context,
            )?;
        }
        for &layer in broken {
            self.shield_event(BattleEvent::ShieldBroken, target, layer, Some(action))?;
        }
        if zero && self.units[target].pending_zero {
            self.dispatch_event(
                BattleEvent::BeforeIncapacitation,
                Some(target.into()),
                Some(action),
                Some(Reaction::HpLoss { recipient: target }),
                context,
            )?;
            if std::mem::take(&mut self.units[target].pending_zero) && !self.units[target].alive() {
                self.resolve_death(target, context, action)?;
            }
        }
        Ok(())
    }

    /// 分派死亡事件并处理护盾清除、即时复活和当前轮罚时。
    fn resolve_death(
        &mut self,
        target: usize,
        context: EventContext,
        action: &str,
    ) -> Result<(), String> {
        trace!(
            self,
            "death",
            target,
            Some(target),
            Some(action),
            None,
            None
        );
        self.dispatch_event(
            BattleEvent::Death,
            Some(target.into()),
            Some(action),
            None,
            context,
        )?;
        self.units[target].shields = Default::default();
        if self.units[target].revivals_left > 0 {
            let r = self.units[target]
                .spec
                .revival
                .ok_or("revival state missing policy")?;
            if !(r.hp_fraction > 0.0 && r.hp_fraction <= 1.0) {
                return Err("revival HP fraction must be in (0, 1]".into());
            }
            self.units[target].revivals_left -= 1;
            self.units[target].hp = finite(
                self.units[target].health.max_hp * r.hp_fraction,
                "revival hp",
            )?
            .min(self.units[target].health.recoverable_hp_cap);
            // Revival preserves distance and clock; only current-cycle AV is charged.
            let _applied = self
                .timeline
                .penalize(&mut self.axes[COUNTDOWN].remaining, r.av_penalty)?;
            trace!(
                self,
                "revive",
                target,
                Some(target),
                Some(action),
                Some(self.units[target].hp),
                None,
            );
            trace!(
                self,
                "revival_av_penalty",
                target,
                Some(target),
                Some(action),
                Some(_applied),
                None,
            );
            return self.dispatch_event(
                BattleEvent::Revive,
                Some(target.into()),
                Some(action),
                None,
                context,
            );
        }
        if self.units[target].ally && !self.units[target].alive() {
            self.dismiss_summons(target);
        }
        if !self.units[target].alive() {
            self.queue_reporter_photo(target)?;
        }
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
        if self.has_death_rattle {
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
