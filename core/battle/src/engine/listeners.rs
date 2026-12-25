//! 战斗监听登记表。场景声明与独立单位的原生回调共用战斗实例和登记入口。
//!
//! 事件按结算时点索引，同优先级的效果沿用声明顺序。护盾吸收前的伤害、死亡监听后的
//! 复活机会及回合计时各有明确的参数和返回值，不借用含义不同的公开战斗事件。
//! 登记仅发生在组装或入场阶段。分支会话复制计数和下标，回调不捕获可变状态。
use super::*;
mod ordered;
use ordered::OrderedWatch;

/// 同一事件分别索引触发和到期，链尾使用 usize::MAX，新增登记不会把旧链尾变成监听。
#[derive(Clone, Copy)]
pub(super) struct EventHooks {
    pub(super) first: usize,
    pub(super) expiry: usize,
    pub(super) ticks_modifiers: bool,
}

impl EventHooks {
    pub(super) fn active(self) -> bool {
        self.first != usize::MAX || self.expiry != usize::MAX || self.ticks_modifiers
    }
}

/// 单位按场景 ID 匹配当前实例，传统召唤物按本场登记的轴位绑定。
#[derive(Clone, Copy)]
pub(super) enum HookOwner {
    UnitById,
    Summon(SummonId),
}

/// 一条监听规则在本场的剩余次数与寿命。
#[derive(Clone)]
pub(super) struct Hook<'a> {
    /// 场景中的只读触发条件与效果。
    pub(super) spec: &'a Trigger,
    pub(super) source_name: Option<EventNameId>,
    pub(super) owner: HookOwner,
    pub(super) next: usize,
    pub(super) next_expiry: usize,
    /// 召唤轴的时钟，或每个单位实例入场时使用的初值。
    pub(super) clock: HookClock,
    /// 按运行时下标独立计时，补位和跨波次均使用新下标。
    pub(super) instance_clocks: std::collections::BTreeMap<usize, HookClock>,
}

#[derive(Clone, Copy)]
pub(super) struct HookClock {
    /// 剩余触发次数，None 表示无限，Some(0) 表示停用。
    pub(super) remaining: Option<u32>,
    /// 剩余或初始寿命事件计数。
    pub(super) duration: u32,
}

impl HookClock {
    pub(super) fn tick(&mut self) {
        if self.remaining != Some(0) {
            self.duration -= 1;
            if self.duration == 0 {
                self.remaining = Some(0);
            }
        }
    }
}

impl<'a> Hook<'a> {
    pub(super) fn clock_for(&mut self, owner: usize) -> &mut HookClock {
        if matches!(self.owner, HookOwner::Summon(_))
            || (self.spec.uses == 0 && self.spec.expires_on.is_none())
        {
            return &mut self.clock;
        }
        self.instance_clocks.entry(owner).or_insert(self.clock)
    }
}

/// 伤害修正完成、护盾吸收前的读数。召唤攻击沿用战斗中已解析的来源。
#[derive(Clone, Copy)]
pub(super) struct CalculatedDamage<'e> {
    pub actor: usize,
    pub victim: usize,
    pub action: &'e str,
    pub amount: f64,
    pub real: bool,
}

type DamageFn<F> = fn(&mut State<'_, F>, IndependentId, CalculatedDamage<'_>) -> Result<(), String>;
type DeathFn<F> = fn(&mut State<'_, F>, IndependentId, usize, &str) -> Result<bool, String>;
type TickFn<F> = fn(&mut State<'_, F>, IndependentId, usize);

/// 配置监听按拥有者匹配运行实例。独立单位在创建时以自身 ID 登记所需阶段。
pub(super) enum Subscription<'a, F> {
    Trigger(&'a Trigger),
    ModifierClock(BattleEvent),
    Damage(IndependentId, DamageFn<F>),
    AfterDeath(IndependentId, DeathFn<F>),
    TurnClock(IndependentId, TickFn<F>),
}

#[derive(Clone)]
pub(super) struct Registry<'a, F> {
    /// 参演角色的属性查询与类型化监听共用一份只读索引，分支会话共享。
    pub(super) performers: std::sync::Arc<performers::Index<'a>>,
    effects: Vec<EffectWatch<'a>>,
    pub(super) persistent: Vec<RequestWatch<'a>>,
    ordered: Vec<OrderedWatch<'a>>,
    pub(super) hooks: Vec<Hook<'a>>,
    pub(super) names: EventNames<'a>,
    pub(super) by_event: [EventHooks; BattleEvent::COUNT],
    damage: Vec<(IndependentId, DamageFn<F>)>,
    after_death: Vec<(IndependentId, DeathFn<F>)>,
    turn_clock: Vec<(IndependentId, TickFn<F>)>,
}

impl<'a, F> Registry<'a, F> {
    pub(super) fn new(
        scenario: &'a Scenario,
        units: &mut [state::CombatUnit<'a>],
        modifiers: &modifier_index::ModifierIndex<'_>,
    ) -> Result<Self, String>
    where
        F: DamageFormula,
    {
        let mechanics = &scenario.mechanics;
        let mut end = 0;
        for (priority, triggers) in std::iter::once((None, &mechanics.triggers)).chain(
            mechanics
                .priority_triggers
                .iter()
                .map(|(&p, group)| (Some(p), group)),
        ) {
            end += triggers.len();
            for (index, trigger) in triggers.iter().enumerate() {
                if trigger.expires_on.is_some() && trigger.duration == 0 {
                    let field = priority.map_or_else(
                        || "triggers".to_owned(),
                        |p| format!("priority_triggers[{p}]"),
                    );
                    return Err(format!(
                        "mechanics.{field}[{index}].duration must be positive when expires_on is set (owner {:?})",
                        trigger.owner
                    ));
                }
            }
        }
        let by_event = [EventHooks {
            first: usize::MAX,
            expiry: usize::MAX,
            ticks_modifiers: false,
        }; BattleEvent::COUNT];
        let mut registry = Self {
            performers: std::sync::Arc::new(performers::bind(scenario, units, modifiers)?),
            effects: vec![],
            persistent: vec![],
            ordered: vec![],
            hooks: Vec::with_capacity(end),
            names: EventNames::default(),
            by_event,
            damage: Vec::new(),
            after_death: Vec::new(),
            turn_clock: Vec::new(),
        };
        if !mechanics.turn_ticks_on_actor.is_empty() {
            registry.register(Subscription::ModifierClock(BattleEvent::ActionEnd));
        }
        for (id, definition) in &mechanics.modifier_definitions {
            let Some(life) = &definition.lifetime else {
                continue;
            };
            registry.register(Subscription::ModifierClock(life.event));
            if life.ticks == 0 {
                return Err(format!(
                    "mechanics.modifier_definitions[{id:?}].lifetime.ticks must be positive"
                ));
            }
        }

        for rule in &mechanics.persistent_listeners {
            let actor = scenario
                .participants()
                .find(|(_, u)| u.id == rule.owner)
                .map(|(i, _)| i)
                .ok_or_else(|| format!("unknown persistent listener owner {:?}", rule.owner))?;
            let actions = &units[actor].spec.actions;
            let mut ordered = None;
            let (kind, action) = match &rule.response {
                PersistentResponse::Effects { id, effects } => {
                    if id.is_empty()
                        || effects.is_empty()
                        || registry
                            .effects
                            .iter()
                            .any(|w| w.actor == actor && w.id == id)
                    {
                        return Err(format!(
                            "invalid or duplicate persistent effects {:?}/{id:?}",
                            rule.owner
                        ));
                    }
                    registry.effects.push(EffectWatch {
                        actor,
                        condition: &rule.condition,
                        id,
                        effects,
                    });
                    continue;
                }
                PersistentResponse::FollowUp { action }
                | PersistentResponse::AllyFollowUp { action } => (
                    RequestKind::FollowUp,
                    State::<F>::follow_up_index(
                        actions,
                        &rule.owner,
                        action,
                        "persistent follow-up",
                    )?,
                ),
                PersistentResponse::ExtraTurnSkill { action } => (
                    RequestKind::ExtraTurn,
                    State::<F>::request_action_index(
                        actions,
                        &rule.owner,
                        action,
                        ActionKind::Skill,
                        "persistent extra-turn skill",
                    )?,
                ),
                PersistentResponse::FreeUltimate { action } => (
                    RequestKind::FreeUltimate,
                    State::<F>::request_action_index(
                        actions,
                        &rule.owner,
                        action,
                        ActionKind::Ultimate,
                        "persistent free ultimate",
                    )?,
                ),
                PersistentResponse::InsertEffects { action } => (
                    RequestKind::InsertEffects,
                    State::<F>::insert_effect_index(actions, action)?,
                ),
                PersistentResponse::Ordered {
                    action,
                    kind,
                    side,
                    row,
                    eligible,
                    source,
                } => {
                    let action = match kind {
                        RequestKind::InsertEffects => {
                            State::<F>::insert_effect_index(actions, action)?
                        }
                        RequestKind::FollowUp => State::<F>::follow_up_index(
                            actions,
                            &rule.owner,
                            action,
                            "ordered follow-up",
                        )?,
                        _ => {
                            return Err(
                                "ordered listeners require inserted effects or follow-up".into()
                            )
                        }
                    };
                    ordered = Some(registry.ordered.len());
                    registry.ordered.push(OrderedWatch::new(
                        actor,
                        action,
                        *kind,
                        (*side, *row),
                        eligible,
                        *source,
                    )?);
                    (*kind, action)
                }
            };
            if registry
                .persistent
                .iter()
                .any(|w| w.actor == actor && w.action == action)
            {
                return Err(format!("duplicate persistent request for {:?}", rule.owner));
            }
            registry.persistent.push(RequestWatch {
                actor,
                action,
                kind,
                condition: &rule.condition,
                ordered,
                needs_enemy_target: matches!(
                    rule.response,
                    PersistentResponse::FollowUp { .. }
                        | PersistentResponse::FreeUltimate { .. }
                        | PersistentResponse::ExtraTurnSkill { .. }
                ),
                running: false,
            });
        }
        // 倒序插入链首，保持同级登记顺序。
        for t in mechanics.triggers_by_priority().rev() {
            registry.register(Subscription::Trigger(t));
        }
        Ok(registry)
    }

    pub(super) fn register(&mut self, subscription: Subscription<'a, F>) {
        match subscription {
            Subscription::ModifierClock(event) => {
                self.by_event[event as usize].ticks_modifiers = true
            }
            Subscription::Damage(id, f) => self.damage.push((id, f)),
            Subscription::AfterDeath(id, f) => self.after_death.push((id, f)),
            Subscription::TurnClock(id, f) => self.turn_clock.push((id, f)),
            Subscription::Trigger(t) => {
                let index = self.hooks.len();
                let next = std::mem::replace(&mut self.by_event[t.event as usize].first, index);
                let next_expiry = t.expires_on.map_or(usize::MAX, |event| {
                    std::mem::replace(&mut self.by_event[event as usize].expiry, index)
                });
                self.hooks.push(Hook {
                    spec: t,
                    source_name: t.action.as_deref().map(|name| self.names.bind(name)),
                    owner: HookOwner::UnitById,
                    next,
                    next_expiry,
                    clock: HookClock {
                        remaining: (t.uses != 0).then_some(t.uses),
                        duration: t.duration,
                    },
                    instance_clocks: std::collections::BTreeMap::new(),
                });
            }
        }
    }

    pub(super) fn bind_summon(&mut self, name: &str, id: SummonId) {
        for hook in &mut self.hooks {
            if hook.spec.owner == name {
                hook.owner = HookOwner::Summon(id);
            }
        }
    }

    pub(super) fn observes(&self, event: BattleEvent) -> bool {
        self.by_event[event as usize].active()
    }
}

impl<F> State<'_, F> {
    pub(super) fn notify_calculated_damage(
        &mut self,
        damage: CalculatedDamage<'_>,
    ) -> Result<(), String> {
        for i in 0..self.listeners.damage.len() {
            let (owner, callback) = self.listeners.damage[i];
            callback(self, owner, damage)?;
        }
        Ok(())
    }

    /// 死亡与护盾清理后按登记顺序询问。成功复活后结束本次处理，避免重复扣款。
    pub(super) fn notify_independent_death(
        &mut self,
        target: usize,
        action: &str,
    ) -> Result<bool, String> {
        for i in 0..self.listeners.after_death.len() {
            let (owner, callback) = self.listeners.after_death[i];
            if callback(self, owner, target, action)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn notify_turn_clock(&mut self, actor: usize) {
        for i in 0..self.listeners.turn_clock.len() {
            let (owner, callback) = self.listeners.turn_clock[i];
            callback(self, owner, actor);
        }
    }
}

/// 直接响应借用场景中的效果列表。每轮复查从第一项开始，按登记顺序执行。
#[derive(Clone, Copy)]
struct EffectWatch<'a> {
    actor: usize,
    condition: &'a Condition,
    id: &'a str,
    effects: &'a [Effect],
}

/// 组装时解析动作下标，执行标记随会话独立复制。
#[derive(Clone, Copy)]
pub(super) struct RequestWatch<'a> {
    pub(super) actor: usize,
    pub(super) action: ActionId,
    condition: &'a Condition,
    kind: RequestKind,
    pub(super) ordered: Option<usize>,
    needs_enemy_target: bool,
    pub(super) running: bool,
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 每次执行一项直接响应，再结清死亡、阶段和补位。条件可以连续成立。
    pub(super) fn apply_ready_effects(&mut self) -> Result<bool, String> {
        for &EffectWatch {
            actor,
            condition,
            id,
            effects,
        } in &self.listeners.effects
        {
            if self.units[actor].alive() && self.condition(actor, condition)? {
                self.record_resolution(self.units[actor].spec.id, id)?;
                self.apply_effects(actor, id, effects)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 普通事件可以先申请同一动作。持续监听与事件共用一份排队和执行状态。
    pub(super) fn request_watch(&self, request: &Pending) -> Option<usize> {
        if request.target_policy == state::TargetPolicy::ReplayUltimate {
            return None;
        }
        if !matches!(
            request.kind,
            RequestKind::FollowUp
                | RequestKind::InsertEffects
                | RequestKind::FreeUltimate
                | RequestKind::ExtraTurn
        ) || request.summon.is_some()
        {
            return None;
        }
        let action = request.action?;
        self.listeners
            .persistent
            .iter()
            .position(|w| w.actor == request.actor && w.action == action && w.kind == request.kind)
    }

    /// 入队和出队复查同一套施放条件。有序目标由请求的选人规则单独复查。
    pub(super) fn watch_can_cast(&mut self, index: usize) -> Result<bool, String> {
        let w = self.listeners.persistent[index];
        if w.running {
            return Ok(false);
        }
        let skill = self.units[w.actor].spec.actions.get(w.action);
        let allowed = if w.kind == RequestKind::InsertEffects {
            self.can_insert_effects(w.actor, skill)
        } else {
            let mode = if w.kind == RequestKind::FreeUltimate {
                CastMode::FreeUltimate
            } else {
                CastMode::Normal
            };
            self.can_act(w.actor) && self.affordable(w.actor, skill, mode)
        };
        Ok(allowed
            && (if w.needs_enemy_target {
                self.has_selectable_enemy(w.actor)
            } else {
                self.has_living_enemy(w.actor)
            })
            && self.condition(w.actor, w.condition)?)
    }
    /// 仅在完整结算边界复查。每个动作最多保留一份请求，不在嵌套回调中递归出手。
    /// 若成功入队时触发了回调，则立即返回 true，由会话重新结算清场、阶段和补位。
    pub(super) fn check_persistent_requests(&mut self) -> Result<bool, String> {
        self.refresh_ordered()?;
        for index in 0..self.listeners.persistent.len() {
            let w = self.listeners.persistent[index];
            let added = self.enqueue_if_new(
                Pending {
                    actor: w.actor,
                    kind: w.kind,
                    summon: None,
                    action: Some(w.action),
                    primary_target: None,
                    target_policy: state::TargetPolicy::Normal,
                },
                None,
            )?;
            if added
                && w.kind == RequestKind::InsertEffects
                && self.listeners.observes(BattleEvent::InsertEffectsQueued)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
