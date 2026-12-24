//! 战斗监听登记表。场景声明与独立单位的原生回调共用战斗实例和登记入口。
//!
//! 事件按结算时点索引，普通效果沿用声明顺序。护盾吸收前的伤害、死亡监听后的
//! 复活机会及回合计时各有明确的参数和返回值，不借用含义不同的公开战斗事件。
//! 登记仅发生在组装或入场阶段。分支会话复制计数和下标，回调不捕获可变状态。
use super::*;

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
    ordered: Vec<OrderedTargets>,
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
        for (index, trigger) in mechanics.triggers.iter().enumerate() {
            if trigger.expires_on.is_some() && trigger.duration == 0 {
                return Err(format!(
                    "mechanics.triggers[{index}].duration must be positive when expires_on is set (owner {:?})",
                    trigger.owner
                ));
            }
        }
        let end = mechanics.triggers.len();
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
        if !mechanics.turn_ticks_on_action.is_empty() || !mechanics.turn_ticks_on_actor.is_empty() {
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
                PersistentResponse::EmergencyHeal { action } => (
                    RequestKind::EmergencyHeal,
                    State::<F>::emergency_heal_index(actions, action)?,
                ),
                PersistentResponse::OrderedEmergencyHeal { action, fraction } => {
                    if !(0.0..=1.0).contains(fraction) {
                        return Err("emergency HP threshold must be in [0, 1]".into());
                    }
                    let action = State::<F>::emergency_heal_index(actions, action)?;
                    registry.ordered.push(OrderedTargets {
                        actor,
                        action,
                        fraction: *fraction,
                        targets: Vec::new(),
                    });
                    (RequestKind::EmergencyHeal, action)
                }
            };
            if registry.persistent.iter().any(|w| {
                w.actor == actor
                    && (w.action == action
                        || (kind == RequestKind::EmergencyHeal && w.kind == kind))
            }) {
                return Err(format!("duplicate persistent request for {:?}", rule.owner));
            }
            registry.persistent.push(RequestWatch {
                actor,
                action,
                kind,
                condition: &rule.condition,
                needs_enemy_target: matches!(
                    rule.response,
                    PersistentResponse::FollowUp { .. } | PersistentResponse::FreeUltimate { .. }
                ),
                running: false,
            });
        }
        // 倒序插入链首，触发和到期均按原场景顺序遍历。
        for t in mechanics.triggers.iter().rev() {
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
    needs_enemy_target: bool,
    pub(super) running: bool,
}

/// 一份持续监听只占一个插入位置，候选目标按实际结算顺序独立保留。
#[derive(Clone)]
struct OrderedTargets {
    actor: usize,
    action: ActionId,
    fraction: f64,
    targets: Vec<usize>,
}

impl OrderedTargets {
    fn eligible(unit: &state::CombatUnit<'_>, fraction: f64) -> bool {
        unit.alive() && unit.on_row(BattleRow::Front) && unit.hp <= unit.health.max_hp * fraction
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 先登记再检查行动权限。重复损血不会把同一目标移到队尾。
    pub(super) fn register_emergency_target(
        &mut self,
        actor: usize,
        action: ActionId,
        target: usize,
    ) -> bool {
        let Some(order) = self
            .listeners
            .ordered
            .iter_mut()
            .find(|w| w.actor == actor && w.action == action)
        else {
            return false;
        };
        if self.units[target].ally == self.units[actor].ally
            && OrderedTargets::eligible(&self.units[target], order.fraction)
            && !order.targets.contains(&target)
        {
            order.targets.push(target);
        }
        true
    }

    /// 生命或上限改变后立即撤销失效资格，避免同一行动内恢复后再次损血继承旧顺序。
    pub(super) fn prune_emergency_targets(&mut self) {
        for order in &mut self.listeners.ordered {
            if order.targets.is_empty() {
                continue;
            }
            let fraction = order.fraction;
            order
                .targets
                .retain(|&i| OrderedTargets::eligible(&self.units[i], fraction));
            // 最后一名患者恢复后释放队列位置。后续损血应排在期间申请的其他动作之后。
            if order.targets.is_empty()
                && !self
                    .field
                    .side(self.units[order.actor].ally)
                    .iter()
                    .any(|&i| OrderedTargets::eligible(&self.units[i], fraction))
            {
                self.pending.cancel_emergency_heal(order.actor);
            }
        }
    }

    /// 取消施放者本轮的全部候选和等待中的急救，其他动作继续排队。
    pub(super) fn cancel_emergency(&mut self, actor: usize) {
        self.pending.cancel_emergency_heal(actor);
        for order in &mut self.listeners.ordered {
            if order.actor == actor {
                order.targets.clear();
            }
        }
    }

    /// 临时不可选时允许后续患者先接受治疗，恢复可选后仍沿用原次序。
    pub(super) fn emergency_target(&self, actor: usize, action: ActionId) -> Option<usize> {
        let Some(w) = self
            .listeners
            .ordered
            .iter()
            .find(|w| w.actor == actor && w.action == action)
        else {
            return self.lowest_front_ally(actor);
        };
        let eligible = |&i: &usize| OrderedTargets::eligible(&self.units[i], w.fraction);
        w.targets
            .iter()
            .copied()
            .filter(eligible)
            .find(|&i| self.selectable(actor, i))
            .or_else(|| self.lowest_front_ally(actor).filter(eligible))
    }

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
        if !matches!(
            request.kind,
            RequestKind::FollowUp | RequestKind::EmergencyHeal | RequestKind::FreeUltimate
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

    /// 入队和出队使用相同条件。等待期间可能失去资源、行动权限或合法目标。
    pub(super) fn watch_ready(&self, index: usize) -> Result<bool, String> {
        let w = self.listeners.persistent[index];
        let mode = if w.kind == RequestKind::FreeUltimate {
            CastMode::FreeUltimate
        } else {
            CastMode::Normal
        };
        Ok(!w.running
            && self.can_act(w.actor)
            && self.affordable(
                w.actor,
                self.units[w.actor].spec.actions.get(w.action),
                mode,
            )
            && (if w.needs_enemy_target {
                self.has_selectable_enemy(w.actor)
            } else {
                self.has_living_enemy(w.actor)
            })
            && (w.kind != RequestKind::EmergencyHeal
                || self.emergency_target(w.actor, w.action).is_some())
            && self.condition(w.actor, w.condition)?)
    }
    /// 仅在完整结算边界复查。每个动作最多保留一份请求，不在嵌套回调中递归出手。
    pub(super) fn check_persistent_requests(&mut self) -> Result<(), String> {
        for index in 0..self.listeners.persistent.len() {
            let w = self.listeners.persistent[index];
            self.enqueue(Pending {
                actor: w.actor,
                kind: w.kind,
                summon: None,
                action: Some(w.action),
                primary_target: None,
                target_policy: state::TargetPolicy::Normal,
            })?;
        }
        Ok(())
    }
}
