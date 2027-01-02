//! 战斗监听登记表。场景声明与独立单位的原生回调共用战斗实例和登记入口。
//!
//! 事件按结算时点索引，同优先级的效果沿用声明顺序。护盾吸收前的伤害、死亡监听后的
//! 复活机会及回合计时各有明确的参数和返回值，不借用含义不同的公开战斗事件。
//! 登记仅发生在组装或入场阶段。分支会话复制计数和下标，回调不捕获可变状态。
//!
//! 场景用 [Mechanics::register_trigger] 登记瞬时响应，将持续条件写入
//! [Mechanics::persistent_listeners]。建场时 [Registry] 把事件分成到期链和响应链，
//! 并把持续请求解析为持有者与动作下标。事件分派先结清到期项，再逐项执行响应。
//!
//! 会话在结算边界先执行一条就绪的直接效果，处理退场、阶段切换和补位后从头复查。
//! 直接效果结清后再尝试排队。名单更新、请求入队和执行时选人各有独立时点，
//! 具体绑定规则见 [OrderedSource]。
use super::*;
use crate::{entries::Entries, variables::ValueKey};
use std::sync::Arc;
mod ordered;
use ordered::OrderedWatch;

/// 同一事件分别索引触发和到期，链尾使用 usize::MAX，新增登记不会把旧链尾变成监听。
#[derive(Clone, Copy)]
pub(super) struct EventHooks {
    /// 本事件的首条响应在登记表中的下标。
    pub(super) first: usize,
    /// 以本事件计时的首条监听下标，先于响应链遍历。
    expiry: usize,
    /// 即使没有响应，也要检查状态寿命。
    pub(super) ticks_modifiers: bool,
    /// 自然回合结束推进独立时钟。配置的本人动作结束还要折算持有者的回合寿命。
    pub(super) ticks_turn: bool,
    pub(super) reacts_phases: bool,
    pub(super) reacts_modifiers: bool,
}

impl EventHooks {
    /// 判断此事件是否有分派工作，具体实例的剩余次数在遍历时检查。
    pub(super) fn active(self) -> bool {
        self.first != usize::MAX || self.has_other_work()
    }

    /// 具名筛选只能跳过场景响应，仍须处理所有按事件登记的任务。
    fn has_other_work(self) -> bool {
        self.expiry != usize::MAX
            || self.ticks_turn
            || self.ticks_modifiers
            || self.reacts_phases
            || self.reacts_modifiers
    }
}

/// 监听在入场时绑定实际单位或传统召唤轴。
#[derive(Clone, Copy)]
pub(super) enum HookOwner {
    /// 由事件主体或场上成员查找同名实例。
    Unit(UnitId),
    /// 按召唤轴独立计次，执行效果时通过主人读取属性。
    Summon(Option<SummonId>),
    /// 实例已经退场，保留规则以便下一次入场重新绑定。
    Retired,
}

/// 一条监听规则在本场的剩余次数与寿命。
#[derive(Clone)]
pub(super) struct Hook<'a> {
    /// 场景中的只读触发条件与效果。
    pub(super) spec: &'a Trigger,
    /// 与当前生效的状态响应共同排序，数值较小的先执行。
    pub(super) priority: i32,
    /// 动作名称或计时条键在本场名称表中的编号，省略时不限名称。
    source_name: Option<EventNameId>,
    /// 决定运行时如何定位持有者与计数器。
    pub(super) owner: HookOwner,
    /// 同一响应事件的下一条登记。
    pub(super) next: usize,
    /// 同一寿命事件的下一条登记，顺序独立于响应链。
    next_expiry: usize,
    /// 同一实例在移动、复活或转阶段后继续使用该时钟。
    clock: HookClock,
    /// 重召可嵌套在退场通知内。有限次数和寿命按事件中的实例保存。
    clocks: std::collections::BTreeMap<UnitId, HookClock>,
}

#[derive(Clone, Copy)]
/// 一条监听的次数与期限。任一耗尽都会停用该监听。
struct HookClock {
    /// 剩余触发次数，None 表示无限，Some(0) 表示停用。
    remaining: Option<u32>,
    /// 剩余或初始寿命事件计数。
    duration: u32,
}

impl HookClock {
    /// 在匹配的寿命事件上扣减一次。调用方须保证启用中的监听具有正数期限。
    fn tick(&mut self) {
        if self.remaining != Some(0) {
            self.duration -= 1;
            if self.duration == 0 {
                self.remaining = Some(0);
            }
        }
    }
}

impl Hook<'_> {
    /// 快速筛选和实际执行都用建场时绑定的名称编号。
    pub(super) fn matches_name(&self, name: Option<EventNameId>) -> bool {
        self.source_name.is_none() || self.source_name == name
    }

    /// 召唤轴只有一个时钟。单位规则的登记值是新实例的初值，次数在选定实例后检查。
    pub(super) fn disabled(&self) -> bool {
        self.clock.remaining == Some(0)
    }

    /// 确认实例、筛选和重入条件后才消耗次数。嵌套事件立刻看到新余额。
    pub(super) fn consume(&mut self, owner: UnitId) -> bool {
        match &mut self.clock_for(owner).remaining {
            Some(0) => return false,
            Some(left) => *left -= 1,
            None => {}
        }
        true
    }

    /// 传入本场单位下标，首次访问时复制初值。召唤轴和无限期不限次的规则直接使用登记值。
    fn clock_for(&mut self, actor: UnitId) -> &mut HookClock {
        if matches!(self.owner, HookOwner::Unit(_))
            && (self.spec.uses > 0 || self.spec.expires_on.is_some())
        {
            self.clocks.entry(actor).or_insert(self.clock)
        } else {
            &mut self.clock
        }
    }
}

impl From<&Trigger> for HookClock {
    fn from(rule: &Trigger) -> Self {
        Self {
            remaining: (rule.uses != 0).then_some(rule.uses),
            duration: rule.duration,
        }
    }
}

/// 伤害修正完成、护盾吸收前的读数。召唤攻击沿用战斗中已解析的来源。
#[derive(Clone, Copy)]
pub(super) struct CalculatedDamage<'e> {
    /// 已解析的伤害来源下标。
    pub actor: UnitId,
    /// 本次实际承伤单位的下标。
    pub victim: UnitId,
    /// 产生本击的动作名称。
    pub action: EffectOrigin<'e>,
    /// 护盾吸收前的伤害量，尚未按剩余生命截断。
    pub amount: f64,
    /// 本击是否为真实伤害。
    pub real: bool,
}

type DamageFn<F> = fn(&mut State<'_, F>, IndependentId, CalculatedDamage<'_>) -> Result<(), String>;
type DeathFn<F> =
    fn(&mut State<'_, F>, IndependentId, UnitId, EffectOrigin<'_>) -> Result<bool, String>;
/// 独立时钟先交出到期结果，待同刻的状态和监听寿命全部结清后再调用角色效果。
#[derive(Clone, Copy)]
pub(super) enum TurnExpiry {
    Banger(UnitId, performers::BangerExpired),
}
type TickFn<F> = fn(&mut State<'_, F>, IndependentId, UnitId) -> Option<TurnExpiry>;

/// 配置监听按拥有者匹配运行实例。独立单位在创建时以自身 ID 登记所需阶段。
pub(super) enum Subscription<'a, F> {
    /// 将场景声明同时接入响应链和可选的到期链。
    Trigger(&'a Trigger, Option<EventNameId>, i32),
    /// 标记需要推进状态寿命的事件，重复登记沿用同一标记。
    ModifierClock(BattleEvent),
    /// 护盾吸收前依次传递同一份伤害读数。
    Damage(IndependentId, DamageFn<F>),
    /// 死亡清理后尝试复活，返回真时停止询问。
    AfterDeath(IndependentId, DeathFn<F>),
    /// 推进独立单位维护的回合计时。
    TurnClock(IndependentId, TickFn<F>),
}

/// 从计时条或资源键定位事件编号。到期效果可能继续派发回能、伤害等事件，
/// 因此索引也包含仅在这些后续事件上声明的动作名。
type ValueSources = std::collections::BTreeMap<ValueKey, EventNameId>;

#[derive(Clone)]
/// 本场战斗的事件索引、持续监听和独立单位回调。分支独立维护名单与运行标记。
pub(super) struct Registry<'a, F> {
    /// 参演角色的属性查询与类型化监听共用一份只读索引，分支会话共享。
    pub(super) performers: Arc<performers::Index<'a>>,
    /// 按声明顺序复查的直接效果。
    effects: Vec<EffectWatch<'a>>,
    /// 按声明顺序申请的动作，执行顺序由调度器决定。
    pub(super) persistent: Vec<RequestWatch<'a>>,
    /// 由持续请求的有序监听下标访问，每条规则维护自己的候选。
    ordered: Vec<OrderedWatch<'a>>,
    pub(super) hooks: Vec<Hook<'a>>,
    /// 同一持有者的同一条时点响应在自己的子任务中暂时停用。
    pub(super) active_callbacks: Vec<(UnitId, &'a [Effect])>,
    pub(super) names: EventNames<'a>,
    /// 建场后各分支共享同一份计时条来源索引。
    pub(super) value_sources: Arc<ValueSources>,
    /// 初始分派表由所有场次和分支共享。击破新增寿命事件时才复制。
    pub(super) by_event: Arc<[EventHooks; BattleEvent::COUNT]>,
    damage: Vec<(IndependentId, DamageFn<F>)>,
    after_death: Vec<(IndependentId, DeathFn<F>)>,
    turn_clock: Vec<(IndependentId, TickFn<F>)>,
}

impl<'a, F> Registry<'a, F> {
    /// 校验监听期限和状态寿命，绑定参战者、动作及有序选人规则。
    /// 持续响应重名、动作不匹配或排序不支持时返回错误。修正场景后重新建场。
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
            ticks_turn: false,
            reacts_phases: false,
            reacts_modifiers: false,
        }; BattleEvent::COUNT];
        let mut registry = Self {
            performers: Arc::new(performers::bind(scenario, units, modifiers)?),
            effects: vec![],
            persistent: vec![],
            ordered: vec![],
            hooks: Vec::with_capacity(end),
            active_callbacks: Vec::new(),
            names: EventNames::default(),
            value_sources: Default::default(),
            by_event: Arc::new(by_event),
            damage: Vec::new(),
            after_death: Vec::new(),
            turn_clock: Vec::new(),
        };
        if !mechanics.turn_ticks_on_actor.is_empty() {
            Arc::make_mut(&mut registry.by_event)[Action::END as usize].ticks_turn = true;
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
            let actor = rule.owner;
            if !scenario.is_participant(actor.index()) {
                return Err(format!("unknown persistent listener owner {actor:?}"));
            }
            let actions = &units[actor].spec.actions;
            let bind = |name: &str, kind: RequestKind, label: &str| {
                State::<F>::request_action_index(actions, actor, name, kind.action_kinds(), label)
                    .map(|id| (kind, id))
            };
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
                | PersistentResponse::AllyFollowUp { action } => {
                    bind(action, RequestKind::FollowUp, "persistent follow-up")?
                }
                PersistentResponse::ExtraTurnSkill { action } => (
                    RequestKind::ExtraTurn,
                    State::<F>::request_action_index(
                        actions,
                        actor,
                        action,
                        &[ActionKind::Skill],
                        "persistent extra-turn skill",
                    )?,
                ),
                PersistentResponse::FreeUltimate { action } => bind(
                    action,
                    RequestKind::FreeUltimate,
                    "persistent free ultimate",
                )?,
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
                            actor,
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
        // 编号和监听引用同一批具名实例。开场事件虽无自然轴，也有公开的轴名。
        for summon in &mechanics.traditional_summons {
            registry.names.bind(&summon.id);
        }
        let summons = || mechanics.traditional_summons.iter().map(|s| s.id.as_str());
        let independent = || {
            mechanics
                .scheduled_events
                .iter()
                .map(|e| e.id.as_str())
                .chain(mechanics.event_instances.iter().map(|e| e.id.as_str()))
                .chain(
                    mechanics
                        .opening_battle_event
                        .as_ref()
                        .map(|e| e.id.as_str()),
                )
                .chain(mechanics.starskiff.as_ref().map(|s| s.id.as_str()))
                .chain(mechanics.aha_moment.as_ref().map(|_| MOMENT_AXIS))
        };
        for name in mechanics.battle_event_ids.keys() {
            let matches = summons()
                .chain(independent())
                .filter(|&id| id == name)
                .count();
            if name.trim().is_empty()
                || name == "$countdown"
                || mechanics
                    .shared_phases
                    .get(name)
                    .is_some_and(|p| p.speed.is_some())
                || matches != 1
            {
                return Err(format!("unknown or ambiguous battle event axis {name:?}"));
            }
        }
        // 倒序插入链首，保持同级登记顺序。名称到数字键的转换集中在建场阶段。
        let mut sources = ValueSources::default();
        for (priority, t) in mechanics.ordered_triggers().rev() {
            for reference in std::iter::once(&t.owner).chain(&t.subject) {
                if let EventId::Axis(name) = reference {
                    registry.names.bind(name);
                }
                match reference {
                    EventId::Unit(id) if id.index() < units.len() => {}
                    EventId::Axis(name) if summons().any(|id| id == name) => {}
                    EventId::Axis(name)
                        if reference != &t.owner && independent().any(|id| id == name) => {}
                    _ => return Err(format!("unknown trigger participant {reference:?}")),
                }
            }
            if t.event.is_effect() {
                if let Some(name) = t.action.as_deref() {
                    if name == EffectKind::WithCommittedHit.name() {
                        return Err("WithCommittedHit shares the inner effect lifecycle; subscribe to the inner effect kind".into());
                    }
                    if name == EffectKind::WithResult.name() {
                        return Err("WithResult shares the inner effect lifecycle; subscribe to the inner effect kind".into());
                    }
                    if EffectKind::from_name(name).is_none() {
                        return Err(format!("unknown effect kind {name}"));
                    }
                }
            }
            let source_name = t.action.as_deref().map(|name| {
                let id = registry.names.bind(name);
                sources.insert(ValueKey::from(name), id);
                id
            });
            registry.register(Subscription::Trigger(t, source_name, priority));
        }

        for rule in mechanics.shared_phases.values() {
            for event in [
                Some(rule.gain),
                rule.exit,
                Some(BattleEvent::EnemyEntered),
                Some(BattleEvent::EnemyDefeated),
                Some(BattleEvent::Death),
                Some(BattleEvent::Revive),
            ]
            .into_iter()
            .flatten()
            {
                Arc::make_mut(&mut registry.by_event)[event as usize].reacts_phases = true;
            }
        }
        for id in mechanics.modifier_damage_snapshots.keys() {
            if !mechanics.modifier_definitions.contains_key(id) {
                return Err(format!("unknown snapshot modifier {id}"));
            }
        }
        for id in mechanics
            .modifier_triggers
            .keys()
            .chain(mechanics.modifier_target_triggers.keys())
            .chain(mechanics.priority_modifier_triggers.keys())
            .chain(mechanics.priority_modifier_target_triggers.keys())
        {
            if !mechanics.modifier_definitions.contains_key(id) {
                return Err(format!("unknown trigger modifier {id}"));
            }
        }
        for (id, rule) in mechanics.modifier_listeners() {
            if rule.event.is_global() {
                return Err(format!("modifier {id} requires a unit event"));
            }
            Arc::make_mut(&mut registry.by_event)[rule.event as usize].reacts_modifiers = true;
        }
        registry.value_sources = Arc::new(sources);
        Ok(registry)
    }

    /// 事件监听插入链首，建场时按分派顺序逆序登记。独立单位回调追加到对应列表末尾。
    pub(super) fn register(&mut self, subscription: Subscription<'a, F>) {
        match subscription {
            Subscription::ModifierClock(event) => {
                if !self.by_event[event as usize].ticks_modifiers {
                    Arc::make_mut(&mut self.by_event)[event as usize].ticks_modifiers = true;
                }
            }
            Subscription::Damage(id, f) => self.damage.push((id, f)),
            Subscription::AfterDeath(id, f) => self.after_death.push((id, f)),
            Subscription::TurnClock(id, f) => {
                Arc::make_mut(&mut self.by_event)[BattleEvent::TurnEnd as usize].ticks_turn = true;
                self.turn_clock.push((id, f));
            }
            Subscription::Trigger(t, source_name, priority) => {
                let index = self.hooks.len();
                let events = Arc::make_mut(&mut self.by_event);
                let next = std::mem::replace(&mut events[t.event as usize].first, index);
                let next_expiry = t.expires_on.map_or(usize::MAX, |event| {
                    std::mem::replace(&mut events[event as usize].expiry, index)
                });
                self.hooks.push(Hook {
                    spec: t,
                    priority,
                    source_name,
                    owner: match t.owner {
                        EventId::Unit(id) => HookOwner::Unit(id),
                        EventId::Axis(_) => HookOwner::Summon(None),
                        EventId::Timer { .. } => unreachable!("validated trigger owner"),
                    },
                    next,
                    next_expiry,
                    clock: t.into(),
                    clocks: Default::default(),
                });
            }
        }
    }

    /// 召唤轴建立后，将同名持有者的全部监听绑定到本场轴位。
    /// 运行时沿用 `HookOwner::Summon` 中的 `SummonId`，同名轴的绑定集中在这里完成。
    pub(super) fn bind_summon(&mut self, name: &str, id: SummonId) {
        let key = self.names.known(name);
        for hook in &mut self.hooks {
            if matches!(&hook.spec.owner, EventId::Axis(axis) if self.names.known(axis) == key) {
                hook.owner = HookOwner::Summon(Some(id));
            }
        }
    }

    /// 忆灵或临时形态再次入场时，规则移交新实例并重新计次。
    pub(super) fn bind_instance(&mut self, first: UnitId, current: UnitId) {
        for hook in &mut self.hooks {
            if hook.spec.owner == EventId::Unit(first) {
                hook.owner = HookOwner::Unit(current);
            }
        }
    }

    /// 退场通知可以重入召唤。只释放旧实例的时钟，保留已经移交的新绑定。
    pub(super) fn retire_instance(&mut self, id: UnitId) {
        for hook in &mut self.hooks {
            hook.clocks.remove(&id);
            if matches!(hook.owner, HookOwner::Unit(owner) if owner == id) {
                hook.owner = HookOwner::Retired;
            }
        }
    }

    /// 判断是否需要分派，包括仅用于推进寿命的事件。
    pub(super) fn observes(&self, event: BattleEvent) -> bool {
        self.by_event[event as usize].active()
    }

    /// 已订阅其他类型的同一时点也跳过分派，避免提前刷新无关的选人名单。
    pub(super) fn observes_effect(&self, event: BattleEvent, kind: EffectKind) -> bool {
        let hooks = self.by_event[event as usize];
        if hooks.has_other_work() {
            return true;
        }
        let name = self.names.effect(kind);
        let mut next = hooks.first;
        while let Some(hook) = self.hooks.get(next) {
            if hook.matches_name(name) {
                return true;
            }
            next = hook.next;
        }
        false
    }

    pub(super) fn observes_any<const N: usize>(&self, events: [BattleEvent; N]) -> bool {
        events.into_iter().any(|event| self.observes(event))
    }
}

impl<F> State<'_, F> {
    /// 按登记顺序通知独立单位。首个错误中止后续回调，先前回调写入的状态保留。
    pub(super) fn notify_calculated_damage(
        &mut self,
        charge: &mut combat::Charge<'_>,
        damage: CalculatedDamage<'_>,
    ) -> Result<bool, String>
    where
        F: DamageFormula,
    {
        for i in 0..self.listeners.damage.len() {
            let (owner, callback) = self.listeners.damage[i];
            callback(self, owner, damage)?;
            if !charge.recheck(self, damage.action)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 死亡与护盾清理后按登记顺序询问。成功复活后结束本次处理，避免重复扣款。
    pub(super) fn notify_independent_death(
        &mut self,
        target: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<bool, String> {
        for i in 0..self.listeners.after_death.len() {
            let (owner, callback) = self.listeners.after_death[i];
            if callback(self, owner, target, action)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 额外折算的回合寿命仅属于状态，监听只消费实际派发的事件。
    pub(super) fn advance_listener_clocks(&mut self, event: BattleEvent, source: Option<Source>) {
        let global = event.is_global();
        let subject = source.and_then(Source::unit);
        let mut next = self.listeners.by_event[event as usize].expiry;
        while let Some(t) = self.listeners.hooks.get_mut(next) {
            next = t.next_expiry;
            if t.disabled() {
                continue;
            }
            match t.owner {
                HookOwner::Summon(None) | HookOwner::Retired => {}
                HookOwner::Summon(Some(i)) => {
                    let axis = self.summons[i.0].axis;
                    if (global || source == Some(Source::Axis(axis)))
                        && self.axes[axis].active(&self.units)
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
    }

    pub(super) fn advance_turn_clocks(&mut self, actor: UnitId) -> Entries<TurnExpiry> {
        let mut expired = Entries::Empty;
        for i in 0..self.listeners.turn_clock.len() {
            let (owner, callback) = self.listeners.turn_clock[i];
            if let Some(change) = callback(self, owner, actor) {
                expired.push(change);
            }
        }
        expired
    }
}

/// 直接响应借用场景中的效果列表。每轮复查从第一项开始，按登记顺序执行。
#[derive(Clone, Copy)]
struct EffectWatch<'a> {
    actor: UnitId,
    condition: &'a Condition,
    id: &'a str,
    effects: &'a [Effect],
}

/// 组装时解析动作下标，执行标记随会话独立复制。
#[derive(Clone, Copy)]
pub(super) struct RequestWatch<'a> {
    pub(super) actor: UnitId,
    pub(super) action: ActionId,
    condition: &'a Condition,
    kind: RequestKind,
    /// 有序监听表中的下标。普通持续请求省略。
    pub(super) ordered: Option<usize>,
    /// 为真时要求有可选敌人，否则要求有存活敌人。具体候选另行检查。
    needs_enemy_target: bool,
    /// 当前响应执行中，阻止嵌套事件再次申请同一响应。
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
                self.record_resolution(Some(actor), id)?;
                self.apply_response_effects(actor, id.into(), effects)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 普通事件可以先申请同一动作。按执行者、动作下标和请求方式匹配同一持续监听。
    /// 终结技重放、传统召唤物和未选招的请求单独调度。
    pub(super) fn request_watch(&self, request: &Pending) -> Option<usize> {
        // 只能匹配已登记的请求种类，按动作槽和种类一起核对。
        if request.summon.is_some() || request.target_policy == state::TargetPolicy::ReplayUltimate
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

        let allowed = if w.kind == RequestKind::InsertEffects {
            self.insert_effect_ready(w.actor, w.action)?
        } else {
            let mode = if w.kind == RequestKind::FreeUltimate {
                CastMode::FreeUltimate
            } else {
                CastMode::Normal
            };
            self.can_act(w.actor) && self.affordable(w.actor, w.action, mode)?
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
    /// 若纯效果成功入队且需分派入队事件，则立即返回真，由会话重新结算清场、阶段和补位。
    /// 返回假表示本轮扫描完成，此时队列中仍可能有新增请求。
    pub(super) fn check_persistent_requests(&mut self) -> Result<bool, String> {
        self.settle_live_panel()?;
        for index in 0..self.listeners.persistent.len() {
            let w = self.listeners.persistent[index];
            let request = Pending::for_action(w.actor, w.kind, w.action, None);
            let added = self.enqueue_if_new(request, None)?;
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
