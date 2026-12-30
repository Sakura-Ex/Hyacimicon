//! 监听器到期、事件分派、复活与回放记录。
use crate::engine::listeners::HookOwner;
use crate::engine::*;

use super::{EventBindings, ExecutionActor, Participants};

/// 事件携带的读数可来自更早的生命。派发依赖的受击生命与派生任务依赖的参与者分别记录。
#[derive(Clone, Copy)]
pub(in crate::engine) struct Notification {
    context: EventContext,
    life: Option<state::UnitLife>,
    bindings: Option<EventBindings>,
}

/// 只有完成绑定的通知才能进入监听作用域或保存在延迟任务中。
#[derive(Clone, Copy)]
pub(super) struct BoundEvent {
    pub(super) context: EventContext,
    pub(super) bindings: EventBindings,
}

impl From<BoundEvent> for Notification {
    fn from(bound: BoundEvent) -> Self {
        Self {
            context: bound.context,
            life: None,
            bindings: Some(bound.bindings),
        }
    }
}

impl From<EventContext> for Notification {
    fn from(context: EventContext) -> Self {
        Self {
            context,
            life: None,
            bindings: None,
        }
    }
}

impl EventContext {
    pub(in crate::engine) fn for_life(self, life: state::UnitLife) -> Notification {
        Notification {
            life: Some(life),
            ..self.into()
        }
    }

    pub(super) fn with_bindings(self, bindings: EventBindings) -> BoundEvent {
        BoundEvent {
            context: self,
            bindings,
        }
    }

    /// 预览和实扣使用同一份出手者与面板，回调无法用新生命替换它们。
    pub(in crate::engine) fn for_hit(
        self,
        source: combat::HitSource,
        life: state::UnitLife,
    ) -> LifeEvent {
        LifeEvent {
            context: self,
            life,
            source: Some(source),
        }
    }

    /// 主动消耗等独立操作在写入时绑定来源。
    pub(super) fn in_life<F: DamageFormula>(
        self,
        state: &State<'_, F>,
        life: state::UnitLife,
    ) -> LifeEvent {
        LifeEvent {
            context: self,
            life,
            source: self.source.map(|source| state.event_source_binding(source)),
        }
    }
}

/// 同一次写入会发出多种通知。命中和损血携带同一份原始读数与身份，延后判死也沿用它们。
#[derive(Clone, Copy)]
pub(in crate::engine) struct LifeEvent {
    pub(super) context: EventContext,
    pub(super) life: state::UnitLife,
    source: Option<combat::HitSource>,
}

impl LifeEvent {
    /// 复活和退场完成后绑定当时的单位，保留致死读数及来源。
    fn outcome(self, life: state::UnitLife) -> Self {
        Self { life, ..self }
    }

    pub(super) fn changed(self, change: EventResult) -> Self {
        Self {
            context: EventContext {
                change,
                ..self.context
            },
            ..self
        }
    }

    /// 损血和死亡通知指向池主体，仍需核对部位和池两者的原生命。
    pub(super) fn for_pool(self) -> Self {
        Self {
            context: EventContext {
                target: Some(self.life.pool()),
                ..self.context
            },
            ..self
        }
    }
}

impl From<LifeEvent> for Notification {
    fn from(event: LifeEvent) -> Self {
        Self {
            context: event.context,
            life: Some(event.life),
            bindings: Some(EventBindings {
                source: event.source,
                target: Some(event.life),
            }),
        }
    }
}

impl Notification {
    /// 普通事件在首次派发前绑定一次。实扣记录和已登记的任务沿用生成时的绑定。
    pub(super) fn bind<F: DamageFormula>(self, state: &State<'_, F>) -> BoundEvent {
        let context = self.context;
        let bindings = self.bindings.unwrap_or_else(|| EventBindings {
            source: context
                .source
                .map(|source| state.event_source_binding(source)),
            target: self
                .life
                .or_else(|| context.target.map(|id| state.unit_life(id))),
        });
        context.with_bindings(bindings)
    }
}

impl<F: DamageFormula> State<'_, F> {
    fn event_source_binding(&self, source: Source) -> combat::HitSource {
        let Some(actor) = source.combatant(self) else {
            return self.event_hit_source(source);
        };
        let summon = match source {
            Source::Unit(_) => self
                .current_summon
                .filter(|_| self.current_summon_owner() == Some(actor)),
            Source::Axis(axis) => self.axes[axis].summon().map(|id| self.summon_listener(id)),
        };
        let actor = ExecutionActor {
            life: self.unit_life(actor),
            summon,
        };
        combat::HitSource::effect(Participants::event(actor, source))
    }
}

/// 本次派发对接收者的要求。普通通知允许倒下，救援窗口在濒死状态解除时结束。
/// 派发和任务的资格分开判断，第三方仍能观察已经实扣、但来源已经换命的伤害。
#[derive(Clone, Copy)]
struct DispatchGuard {
    life: Option<state::UnitLife>,
    pending: Option<UnitId>,
}

impl DispatchGuard {
    fn new(notification: &Notification, reaction: Option<&Reaction>) -> Self {
        Self {
            life: notification.life,
            pending: match reaction {
                Some(Reaction::Prevention { recipient, .. }) => Some(*recipient),
                _ => None,
            },
        }
    }

    fn current<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.life.is_none_or(|life| life.same_life(state))
            && self.pending.is_none_or(|id| state.units[id].pending_zero)
    }
}

/// 收集响应时固定实例身份、效果和施加时的面板。嵌套回调可刷新或移除原实例。
struct ModifierResponse<'a> {
    priority: i32,
    by_target: bool,
    instance: state::ModifierRef,
    source: ExecutionActor,
    effects: &'a [Effect],
    snapshot: Option<std::sync::Arc<(Element, Stats)>>,
}

/// 优先级只决定下一条响应。轮到该响应时再检查实例、重入与剩余次数。
enum Callback<'a> {
    Scene {
        index: usize,
        executor: ExecutionActor,
        subject: Option<Source>,
    },
    Modifier(ModifierResponse<'a>),
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn source_attack_type(&self, source: Source) -> AttackType {
        match source.combatant(self) {
            Some(i) => self.hit_attack_type(i),
            None => self
                .damage_context
                .attack_type
                .unwrap_or(AttackType::Insert),
        }
    }

    /// 角色、召唤物技能和独立轴共用施放边界。实际付款已完成，费用通知夹在两个时点之间。
    pub(in crate::engine) fn open_action_events(
        &mut self,
        source: Source,
        action: EffectOrigin<'_>,
        notify_payment: impl FnOnce(&mut Self, bool) -> Result<(), String>,
    ) -> Result<(), String> {
        let (acting, ally) = match source {
            Source::Unit(actor) => (self.acting_unit(), self.units[actor].ally),
            Source::Axis(_) => (None, false),
        };
        self.companions.before(acting, ally);
        self.cast_event(Action::START, source, action)?;
        notify_payment(self, acting.is_some())?;
        self.cast_event(BattleEvent::BeforeSkillUse, source, action)
    }

    pub(in crate::engine) fn close_action_events(
        &mut self,
        source: Source,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        // 角色施放由带动作定义的 LinkEvent::End 收尾，独立轴直接结束联动计数。
        if matches!(source, Source::Axis(_)) {
            self.companions.after_action();
        }
        self.cast_event(Action::END, source, action)
    }

    fn cast_event(
        &mut self,
        event: BattleEvent,
        source: Source,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        // 每个时点重新读取绑定目标。召唤物技能另有具名轴，单位主体仍是主人。
        let change = match source {
            Source::Unit(_) => self
                .casting_summon_axis()
                .filter(|&axis| self.axes[axis].battle_event_id().is_some())
                .map_or(EventResult::None, |axis| EventResult::SummonSkill { axis }),
            Source::Axis(_) => EventResult::None,
        };
        self.dispatch_action_change(event, source, action, self.bound_target(), change)
    }

    /// 整段攻击外的结束标记没有攻击快照，沿用当前绑定目标。
    pub(in crate::engine) fn dispatch_attack_marker(
        &mut self,
        source: Source,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        self.dispatch_action_event(
            BattleEvent::AfterAttack,
            source,
            action,
            self.bound_target(),
        )
    }

    /// 目标结算和插入效果保留各自的目标，不继承角色施放的召唤物技能别名。
    pub(in crate::engine) fn dispatch_action_event(
        &mut self,
        event: BattleEvent,
        source: Source,
        action: EffectOrigin<'_>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        self.dispatch_action_change(event, source, action, target, EventResult::None)
    }

    fn dispatch_action_change(
        &mut self,
        event: BattleEvent,
        source: Source,
        action: EffectOrigin<'_>,
        target: Option<UnitId>,
        change: EventResult,
    ) -> Result<(), String> {
        let context = EventContext {
            source: Some(source),
            target,
            change,
        };
        // 结束通知仍属于原动作。新生命可以观察事件，显式借用来源时沿用最初的生命和部署。
        let notification = match source {
            Source::Unit(id) => self.caster_action(id),
            Source::Axis(_) => None,
        }
        .map_or_else(
            || Notification::from(context),
            |active| {
                context
                    .with_bindings(EventBindings {
                        source: Some(combat::HitSource::effect(Participants::event(
                            active.executor,
                            source,
                        ))),
                        target: target.map(|id| self.unit_life(id)),
                    })
                    .into()
            },
        );
        self.dispatch_event(event, Some(source), Some(action), None, notification)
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

    pub(in crate::engine) fn dispatch_turn(
        &mut self,
        event: BattleEvent,
        turn: timeline::NaturalTurn,
    ) -> Result<(), String> {
        let axis = turn.axis();
        if turn.summon().is_none() {
            return self.dispatch(event, Some(turn.actor()), None);
        }
        let source = Some(Source::Axis(axis));
        self.dispatch_event(
            event,
            source,
            None,
            None,
            EventContext {
                source,
                ..Default::default()
            },
        )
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
            BattleEvent::BeforeActionCopy => self.bound_target(),
            _ => None,
        };
        self.dispatch_event(
            event,
            source,
            action,
            (event == BattleEvent::BeforeActionCopy).then_some(Reaction::BeforeActionCopy),
            EventContext {
                source,
                target,
                change: EventResult::None,
            },
        )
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
        action: EffectOrigin<'_>,
        receipt: &combat::Receipt,
    ) -> Result<(), String> {
        let recipient = receipt.victim();
        trace!(
            self,
            "after_being_attacked",
            attacker,
            recipient,
            action.label()
        );
        let context = self.attack_event_context(attacker, Some(recipient));
        let life = self.unit_life(recipient);
        let received = context.in_life(self, life);
        self.dispatch_reaction(
            BattleEvent::AfterBeingAttacked,
            recipient,
            action,
            Reaction::Received {
                blocked: receipt.blocked(),
                recipient,
                source: attacker,
            },
            received,
        )?;
        if self.modifier_index.has_hit_healing
            && life.same_life(self)
            && self.units[recipient].alive()
        {
            self.resolve_hit_healing(recipient)?;
        }
        // 同阵营的直接命中触发持有者响应，旁观者的敌对攻击通知保持原范围。
        if self.units[recipient].alive()
            && attacker
                .combatant(self)
                .is_none_or(|i| self.units[i].ally != self.units[recipient].ally)
        {
            self.dispatch_event(
                BattleEvent::UnitAttacked,
                Some(recipient.into()),
                Some(action),
                None,
                received.changed(EventResult::Received(
                    context.attack_snapshot(),
                    receipt.damage(),
                )),
            )?;
        }
        Ok(())
    }

    /// 本人受击处理完毕后，沿首次命中顺序一次找出两类前台受击者。
    pub(in crate::engine) fn dispatch_front_attacks(
        &mut self,
        attacker: UnitId,
        action: EffectOrigin<'_>,
        recipients: &[combat::Receipt],
    ) -> Result<(), String> {
        use BattleEvent::{AfterFrontCharacterAttacked, AfterFrontTargetAttacked};
        if self.units[attacker].ally {
            return Ok(());
        }
        let observes = |event: BattleEvent| self.listeners.observes(event);
        let characters = observes(AfterFrontCharacterAttacked);
        let targets = observes(AfterFrontTargetAttacked);
        if !characters && !targets {
            return Ok(());
        }
        let mut front = recipients
            .iter()
            .map(combat::Receipt::victim)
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
        let (character, target) = self.attack.claim_front(character, target);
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
        context: impl Into<Notification>,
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
        notification: impl Into<Notification>,
    ) -> Result<(), String> {
        let notification = notification.into();
        let guard = DispatchGuard::new(&notification, reaction.as_ref());
        if !guard.current(self) {
            return Ok(());
        }
        let observed = self
            .listeners
            .observes(event)
            .then(|| notification.bind(self));
        self.settle_live_panel()?;
        if self.event_depth >= 64 {
            return Err("runtime event recursion exceeds 64".into());
        }
        self.limits.enter(event, subject);
        let result = if let Some(bound) = observed {
            self.dispatch_observed(event, subject, action, reaction, bound, guard)
        } else {
            Ok(())
        };
        self.limits.leave(event);
        result
    }

    /// 只有声明了响应或时钟的事件才切换上下文。嵌套事件返回或报错时一并恢复。
    fn dispatch_observed(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
        action: Option<EffectOrigin<'_>>,
        reaction: Option<Reaction>,
        notification: BoundEvent,
        guard: DispatchGuard,
    ) -> Result<(), String> {
        self.with_event_context(notification, self.event_depth + 1, reaction, |state| {
            state.run_listeners(event, subject, action, guard)?;
            if !guard.current(state) {
                return Ok(());
            }
            // 保命请求在本次事件的监听器执行完后兑现，旁观者也能收到濒死通知。
            if let Some(Reaction::Prevention {
                recipient,
                form_heal: Some(ratio),
            }) = state.reaction
            {
                state.restore_event_hp(
                    recipient,
                    action.ok_or("missing prevention action")?,
                    |hp| Ok(hp * ratio),
                )?;
                state.form.as_mut().ok_or("missing protected form")?.lethal = true;
            }
            Ok(())
        })
    }

    /// 比较事件和档位开始时的序号，区分之前已安装的状态与本档新施加的状态。
    fn target_modifier_cursor(&self) -> u64 {
        self.event
            .target
            .map_or(0, |id| self.units[id].modifiers.serial_cursor())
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
            let instance = state::ModifierRef::capture(holder, None, mark);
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
                if rule.event == event && include(priority, instance.serial()) {
                    pending.push(ModifierResponse {
                        priority,
                        by_target,
                        instance,
                        source: ExecutionActor::unit(self.unit_life(mark.state.source)),
                        effects: &rule.effects,
                        snapshot: mark.damage_snapshot.clone(),
                    });
                }
            }
        }
        pending
    }

    /// 场景和状态响应共用重入保护及上下文恢复。跳过的回调不消耗次数。
    fn run_callback(
        &mut self,
        event: BattleEvent,
        action: Option<EffectOrigin<'_>>,
        callback: Callback<'a>,
    ) -> Result<(), String> {
        let (executor, effects) = match &callback {
            Callback::Scene {
                index, executor, ..
            } => (
                *executor,
                self.listeners.hooks[*index].spec.effects.as_slice(),
            ),
            Callback::Modifier(response) => {
                let holder = &self.units[response.instance.id().holder];
                if !(holder.alive()
                    || event == BattleEvent::BeforeIncapacitation && holder.pending_zero_on_field())
                    || !response.instance.is_current(self)
                {
                    return Ok(());
                }
                (response.source, response.effects)
            }
        };
        let response = match &callback {
            Callback::Modifier(_) => super::Response::modifier_listener(executor),
            Callback::Scene { .. } => super::Response::immediate(executor),
        };
        let owner = executor.id();
        let guarded = event.guards_callback();
        if guarded
            && self
                .listeners
                .active_callbacks
                .iter()
                .any(|&(id, list)| id == owner && std::ptr::eq(list, effects))
        {
            return Ok(());
        }
        self.with_response(response, self.capture_response_targets(), |state| {
            let scope = match callback {
                Callback::Scene {
                    index,
                    subject: _subject,
                    ..
                } => {
                    if !state.listeners.hooks[index].consume(owner) {
                        return Ok(());
                    }
                    #[cfg(feature = "diagnostics")]
                    state.emit(
                        "trigger",
                        state
                            .execution_source(owner, executor.summon.map(timeline::SummonCast::id)),
                        _subject,
                        action.map(EffectOrigin::label),
                        TraceData::Value(None),
                    );
                    super::SourceScope::InheritPanel(executor.summon)
                }
                Callback::Modifier(response) => super::SourceScope::Unit(response.snapshot),
            };
            if guarded {
                state.listeners.active_callbacks.push((owner, effects));
            }
            let result = state.with_source_scope(scope, |state| {
                state.apply_effects(
                    owner,
                    action.unwrap_or(EffectOrigin::Action(action::EVENT_ORIGIN)),
                    effects,
                )
            });
            if guarded {
                state.listeners.active_callbacks.pop();
            }
            result
        })
    }

    fn run_listeners(
        &mut self,
        event: BattleEvent,
        source: Option<Source>,
        action: Option<EffectOrigin<'_>>,
        guard: DispatchGuard,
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
            EventResult::Effect(kind) => self.listeners.names.effect(kind),
            EventResult::ModifierWrite { key, .. }
            | EventResult::RejectedModifier(key)
            | EventResult::RemovedModifier(key) => {
                Some(self.listeners.names.known(self.modifier_index[key].name))
            }
            _ => action.and_then(|source| match source {
                // 同一动作的多段事件复用已绑定的监听名。嵌套效果可提供独立来源。
                EffectOrigin::Action(name) => match self.current_action {
                    Some(a) if std::ptr::eq(name, a.definition.lifecycle_name()) => a.event_name,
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
        self.settle_event_clocks(event, source, action)?;
        if entry.reacts_phases && guard.current(self) {
            self.phase_event(event, subject)?;
        }
        let mut pending = Vec::new();
        let mut event_serial = 0;
        if entry.reacts_modifiers {
            pending = self.modifier_responses(event, subject, false, |_, _| true);
            if !pending.is_empty() {
                event_serial = self.target_modifier_cursor();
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
        while guard.current(self) {
            let hook = self.listeners.hooks.get(next);
            if let Some(response) = same_tier
                .next()
                .or_else(|| responses.next_if(|r| hook.is_none_or(|t| r.priority <= t.priority)))
            {
                if response.by_target {
                    self.run_callback(event, action, Callback::Modifier(response))?;
                    continue;
                }
                let priority = response.priority;
                let tier_serial =
                    *before_subjects.get_or_insert_with(|| self.target_modifier_cursor());
                self.run_callback(event, action, Callback::Modifier(response))?;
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
            if t.disabled()
                || !t.matches_name(source_name)
                || t.spec.subject.as_ref().is_some_and(|id| match id {
                    EventId::Unit(first) => !subject.is_some_and(|i| self.rule_id(i) == *first),
                    EventId::Axis(name) => {
                        let key = self.listeners.names.known(name);
                        let from_axis =
                            listener_axis.is_some_and(|i| self.axes[i].name() == Some(key));
                        let from_opening =
                            self.public_ids.opening.as_ref().is_some_and(|(actor, _)| {
                                subject == Some(*actor)
                                    && self.axis_definitions.opening == Some(key)
                            });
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
                    // 本次事件由该轴发出时，后序监听继续使用原部署。
                    let cast = self
                        .event_bindings()
                        .participants()
                        .and_then(|roles| roles.executor().summon)
                        .filter(|cast| cast.id() == i)
                        .unwrap_or_else(|| self.summon_listener(i));
                    (axis.unit(), Some(cast))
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
            self.run_callback(
                event,
                action,
                Callback::Scene {
                    index,
                    executor: ExecutionActor {
                        life: self.unit_life(owner),
                        summon,
                    },
                    subject: source,
                },
            )?;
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
            TraceData::Damage(hit) => (Some(hit.amount), Some(hit), None),
            TraceData::Action(id, kind) => (None, None, Some((id, kind))),
        };
        let unit = if self.interval_trace {
            cast.map(|(id, _)| id)
                .or_else(|| actor.combatant(self))
                .filter(|&id| !self.is_opening_event(id))
        } else {
            None
        };
        let identity = |source| match source {
            Source::Unit(i) => self.public_ids.source(i),
            TraceAxis(i) => self.public_ids.axis(self.axes[i].id()),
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
        change: resources::ValueChange,
        context: EventContext,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        let life = self.unit_life(target);
        let event = context.in_life(self, life);
        let zero = self.write_values(|write| write.consume_hp(life.pool(), change))?;
        if context.value(EventValue::HpLoss, None)? > 0. {
            self.notify_hp_loss(event, action, zero)?;
        }
        if zero {
            if let Some(hit) = self.prepare_death(event) {
                self.settle_deaths(action, [hit])?;
            }
        }
        Ok(())
    }

    /// 消费实扣记录。即时命中可立即判死，分摊段先收齐所有通知返回的归零记录。
    pub(in crate::engine) fn notify_damage(
        &mut self,
        action: EffectOrigin<'_>,
        hit: combat::AppliedHit,
    ) -> Result<Option<super::death::LethalHit>, String> {
        let life = hit.report().life();
        if !life.in_segment(self) {
            return Ok(None);
        }
        self.with_target_context(hit.scope(), |state| {
            let event = hit.event();
            let report = hit.report();
            if report.hp_loss > 0. {
                state.notify_hp_loss(event, action, report.lethal)?;
            }
            // 受击部位和生命池任意一方换命，原实扣仍入账，后续通知到此为止。
            if report.counts_as_hit {
                let original = if report.shared || report.additional || report.break_damage {
                    None
                } else {
                    state.hit_callback_actor()
                };
                state.dispatch_event(
                    BattleEvent::Hit,
                    event.context.source,
                    Some(action),
                    None,
                    event,
                )?;
                if let Some(actor) = original {
                    state.finish_hit_callback(actor);
                }
            }
            let resolved = BattleEvent::DamageResolved;
            if state.listeners.observes(resolved) {
                state.dispatch_event(resolved, event.context.source, Some(action), None, event)?;
            }
            for &layer in hit.broken() {
                if !life.same_life(state) {
                    return Ok(None);
                }
                state.shield_event(BattleEvent::ShieldBroken, life.id(), layer, Some(action))?;
            }
            Ok(if report.lethal {
                state.prepare_death(event)
            } else {
                None
            })
        })
    }

    /// 主动耗血与命中共用损血通知。每次重入后都沿用实扣时的生命和生命池。
    fn notify_hp_loss(
        &mut self,
        event: LifeEvent,
        action: EffectOrigin<'_>,
        zero: bool,
    ) -> Result<(), String> {
        let target = event.life.pool();
        use BattleEvent::{
            AllyHpLost, AllyHpLostOncePerAttack, FrontCharacterHpLost, HpConsumed, HpLost,
            UnitHpLost,
        };
        let notification = event.for_pool();
        let context = notification.context;
        let notify = |state: &mut Self, event, reaction| {
            state.dispatch_event(
                event,
                Some(target.into()),
                Some(action),
                reaction,
                notification,
            )
        };
        let observes_loss = self.listeners.observes(HpLost);
        if self.units[target].ally
            && self.listeners.observes(AllyHpLostOncePerAttack)
            && self.attack.claim_hp_loss(context.attack_snapshot(), target)
        {
            notify(self, AllyHpLostOncePerAttack, None)?;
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
        self.notify_hp_guard(target, action, notification)?;
        self.notify_hp_change_in_life(target, action, false, notification)?;
        if matches!(context.change, EventResult::Consumption { .. }) {
            notify(self, HpConsumed, None)?;
        }

        Ok(())
    }

    pub(super) fn intercept_loss(
        &mut self,
        event: LifeEvent,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        let target = event.life.pool();
        self.dispatch_event(
            BattleEvent::BeforeIncapacitation,
            Some(target.into()),
            Some(action),
            Some(Reaction::Prevention {
                recipient: target,
                form_heal: None,
            }),
            event,
        )
    }

    pub(super) fn guard_loss(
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
    pub(super) fn finish_guard_window(&mut self) {
        if self.current_action.is_none() {
            self.protected_allies.clear();
        }
    }

    pub(super) fn finish_loss(
        &mut self,
        target: UnitId,
        event: LifeEvent,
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
            self.resolve_death(target, event, action, true)?;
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
        self.commit_recovery(target, hp)?;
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
        self.write_values(|write| {
            write.defeat(actor);
            Ok(())
        })?;
        let context = EventContext {
            target: Some(actor),
            ..Default::default()
        };
        self.resolve_death(
            actor,
            context.in_life(self, self.unit_life(actor)),
            action,
            false,
        )
    }

    /// 普通死亡先通知监听器，静默死亡与普通死亡共用复活和退场处理。
    fn resolve_death(
        &mut self,
        target: UnitId,
        resolved: LifeEvent,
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
            self.revoke_elation_bonus(target, None)?;
        }
        let subject = Some(target.into());
        let mut record = self.capture_death_record(target);
        if notify_death {
            self.with_death_record(&mut record, |state| {
                state.dispatch_event(BattleEvent::Death, subject, Some(action), None, resolved)
            })?;
        }
        self.write_values(|write| {
            write.clear_shields(target);
            Ok(())
        })?;
        if self.units[target].revivals_left > 0 && !self.units[target].alive() {
            if !self.notify_independent_death(target, action)? {
                self.restore_reviving_unit(target, action)?;
            }
            let revived = resolved.outcome(self.unit_life(target));
            self.dispatch_event(BattleEvent::Revive, subject, Some(action), None, revived)?;
        } else if !self.units[target].alive() {
            if self.units[target].ally {
                self.dismiss_summons(target);
            }
            let defeated = resolved.outcome(self.unit_life(target));
            self.queue_reporter_photo(target)?;
            self.with_death_record(&mut record, |state| {
                if !state.units[target].ally {
                    state.defeated_enemies += 1;
                    state.dispatch_event(
                        BattleEvent::EnemyDefeated,
                        subject,
                        Some(action),
                        None,
                        defeated,
                    )?;
                }
                state.notify_kill(target, defeated, action)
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
        resolved: LifeEvent,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        // 主动耗血和开场直接扣血均没有击杀者或可反击的攻击者。
        if resolved.context.damage().is_none() {
            return Ok(());
        }
        let Some(source) = resolved.context.source else {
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
            self.dispatch_event(
                BattleEvent::Kill,
                Some(source),
                Some(action),
                None,
                resolved,
            )?;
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
                resolved,
            )?;
        }
        Ok(())
    }
}
