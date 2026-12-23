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
    transitions: Vec<(usize, &'a PersistentTransition)>,
    pub(super) persistent: Vec<FollowUpWatch<'a>>,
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
            transitions: Vec::with_capacity(mechanics.persistent_transitions.len()),
            persistent: Vec::with_capacity(mechanics.persistent_follow_ups.len()),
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

        for rule in &mechanics.persistent_transitions {
            let actor = scenario
                .participants()
                .find(|(_, u)| u.id == rule.owner)
                .map(|(i, _)| i)
                .ok_or_else(|| format!("unknown transition owner {:?}", rule.owner))?;
            if rule.id.is_empty()
                || rule.effects.is_empty()
                || registry
                    .transitions
                    .iter()
                    .any(|(i, r)| *i == actor && r.id == rule.id)
            {
                return Err(format!(
                    "invalid or duplicate transition {:?}/{:?}",
                    rule.owner, rule.id
                ));
            }
            registry.transitions.push((actor, rule));
        }
        for rule in &mechanics.persistent_follow_ups {
            let actor = scenario
                .participants()
                .find(|(_, u)| u.id == rule.owner)
                .map(|(i, _)| i)
                .ok_or_else(|| format!("unknown persistent follow-up owner {:?}", rule.owner))?;
            let unit = &units[actor];
            if !rule.threshold.is_finite()
                || rule.threshold <= 0.
                || unit.dynamic_values.get(&rule.resource).is_none()
            {
                return Err(format!(
                    "invalid persistent follow-up resource or threshold for {:?}",
                    rule.owner
                ));
            }
            let action = State::<F>::follow_up_index(
                &unit.spec.actions,
                &rule.owner,
                &rule.action,
                "persistent follow-up",
            )?;
            if registry
                .persistent
                .iter()
                .any(|w| w.actor == actor && w.action == action)
            {
                return Err(format!(
                    "duplicate persistent follow-up {:?}/{:?}",
                    rule.owner, rule.action
                ));
            }
            let reserve_revision = if let Some(key) = &rule.reserve {
                if key == &rule.resource || unit.dynamic_values.get(key).is_none() {
                    return Err(format!("invalid reserve {key:?} for {:?}", rule.owner));
                }
                Some(units[actor].dynamic_values.track(key))
            } else {
                None
            };
            registry.persistent.push(FollowUpWatch {
                reserve_revision,
                actor,
                action,
                rule,
                revision: units[actor].dynamic_values.track(&rule.resource),
                running: false,
                stalled_at: None,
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

/// 追击监听绑定本场动作下标。余额停滞标记随会话分支独立复制。
#[derive(Clone, Copy)]
pub(super) struct FollowUpWatch<'a> {
    pub(super) actor: usize,
    pub(super) action: ActionId,
    rule: &'a PersistentFollowUp,
    pub(super) running: bool,
    revision: usize,
    reserve_revision: Option<usize>,
    stalled_at: Option<(u64, Option<u64>)>,
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 每次只执行一个成立的转换。状态转换不要求追击权限，角色自行声明条件。
    pub(super) fn apply_ready_transition(&mut self) -> Result<bool, String> {
        for &(actor, rule) in &self.listeners.transitions {
            if self.units[actor].alive() && self.condition(actor, &rule.condition)? {
                self.apply_effects(actor, &rule.id, &rule.effects)?;
                if self.units[actor].alive() && self.condition(actor, &rule.condition)? {
                    return Err(format!(
                        "transition {:?}/{:?} did not clear its condition",
                        rule.owner, rule.id
                    ));
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 普通事件可以先申请同一追击。持续监听与事件共用一份排队和执行状态。
    pub(super) fn follow_up_watch(&self, request: &Pending) -> Option<usize> {
        if request.kind != RequestKind::FollowUp || request.summon.is_some() {
            return None;
        }
        let action = request.action?;
        self.listeners
            .persistent
            .iter()
            .position(|w| w.actor == request.actor && w.action == action)
    }

    pub(super) fn watched_balance(&self, index: usize) -> f64 {
        let w = self.listeners.persistent[index];
        self.units[w.actor]
            .dynamic_values
            .get(&w.rule.resource)
            .copied()
            .unwrap_or(0.)
    }

    /// 回填使主资源恢复到上限时，按主资源与同单位储备的净消耗判断能否续发。
    pub(super) fn watched_total(&self, index: usize) -> f64 {
        let w = self.listeners.persistent[index];
        self.watched_balance(index)
            + w.rule
                .reserve
                .as_ref()
                .and_then(|key| self.units[w.actor].dynamic_values.get(key))
                .copied()
                .unwrap_or_default()
    }

    fn watched_revision(&self, index: usize) -> (u64, Option<u64>) {
        let w = self.listeners.persistent[index];
        let values = &self.units[w.actor].dynamic_values;
        (
            values.revision(w.revision),
            w.reserve_revision.map(|id| values.revision(id)),
        )
    }

    /// 入队和出队使用相同条件。队列中等待时，其他动作可能花掉资源或使目标消失。
    pub(super) fn watch_ready(&mut self, index: usize) -> Result<bool, String> {
        let w = self.listeners.persistent[index];
        let balance = self.watched_balance(index);
        if w.running || w.stalled_at == Some(self.watched_revision(index)) {
            return Ok(false);
        }
        self.listeners.persistent[index].stalled_at = None;
        if balance < w.rule.threshold
            || !self.can_act(w.actor)
            || !self.affordable(
                w.actor,
                self.units[w.actor].spec.actions.get(w.action),
                CastMode::Normal,
            )
            || !self.has_selectable_enemy(w.actor)
        {
            return Ok(false);
        }
        match &w.rule.condition {
            Some(c) => self.condition(w.actor, c),
            None => Ok(true),
        }
    }

    /// 仅在完整结算边界复查。每个动作最多保留一份请求，不在嵌套回调中递归出手。
    pub(super) fn check_persistent_follow_ups(&mut self) -> Result<(), String> {
        for index in 0..self.listeners.persistent.len() {
            let w = self.listeners.persistent[index];
            self.enqueue_follow_up(w.actor, w.action)?;
        }
        Ok(())
    }

    pub(super) fn finish_watched_follow_up(&mut self, index: usize, before: f64) {
        self.listeners.persistent[index].running = false;
        let after = self.watched_total(index);
        self.listeners.persistent[index].stalled_at =
            (after >= before).then(|| self.watched_revision(index));
    }
}
