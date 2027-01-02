//! 插入行动与能力分别排队。查询和出队读取同一个窗口决定，只有调度器能交付可执行请求。
use crate::engine::state::TargetPolicy;
use crate::engine::*;
use std::collections::VecDeque;

enum ReadyRequest {
    Turn(usize),
    Ability(usize),
}

/// 调度位置不离开此模块。会话只能查询是否有请求，并将本次取出的请求交给执行入口。
pub(in crate::engine) struct ScheduledRequest(Ability);

impl ScheduledRequest {
    pub(in crate::engine) fn resolve<F: DamageFormula>(
        self,
        state: &State<'_, F>,
    ) -> Option<Ability> {
        let mut ability = self.0;
        if let Ability::Unit(request) = &mut ability {
            if !state.bind_request_owner(request) {
                return None;
            }
        }
        Some(ability)
    }
}

#[derive(Clone, Copy)]
enum SelectionPolicy {
    Respect,
    Stalled,
}

#[derive(Default)]
pub(in crate::engine) struct RequestWindow {
    ready: Option<ReadyRequest>,
    protected: bool,
    priority: bool,
}

impl RequestWindow {
    pub(in crate::engine) fn ready(&self) -> bool {
        self.ready.is_some()
    }
    pub(in crate::engine) fn protected(&self) -> bool {
        self.protected
    }
    pub(in crate::engine) fn skips_registration(&self) -> bool {
        self.protected || self.priority
    }
}

/// 插入行动与插入能力分别排队。出队时由 [State::request_window] 判断当前可用的窗口。
#[derive(Clone, Default)]
pub(in crate::engine) struct PendingQueue {
    /// 一次纯效果内部的嵌套通知仍能看到该请求占用的位置。
    active_effect: Option<(UnitId, ActionId)>,
    /// 开始通知期间单独保留原目标。嵌套监听可以临时切换选人上下文。
    starting_target: Option<UnitId>,
    // 续射入队后会写资源。回调可能立即撤销该请求，不能靠队列长度推断是否执行过。
    queued_resume: bool,
    turns: VecDeque<(InsertActionPriority, Pending)>,
    abilities: VecDeque<(InsertAbilityPriority, Ability)>,
}

#[derive(Clone)]
pub(in crate::engine) enum Ability {
    Unit(Pending),
    Phase(usize),
}
impl Ability {
    fn unit(&self) -> Option<&Pending> {
        match self {
            Self::Unit(p) => Some(p),
            Self::Phase(_) => None,
        }
    }
    fn is_phase(&self, index: usize) -> bool {
        matches!(self, Self::Phase(i) if *i == index)
    }
    fn effect(&self) -> bool {
        self.unit()
            .is_none_or(|p| p.kind == RequestKind::InsertEffects)
    }
}
impl Pending {
    fn is_ultimate(&self) -> bool {
        matches!(self.kind, RequestKind::Ultimate | RequestKind::FreeUltimate)
    }
    fn is_unit_action(&self, actor: UnitId, action: ActionId, kind: RequestKind) -> bool {
        self.actor == actor
            && self.summon.is_none()
            && self.action == Some(action)
            && self.kind == kind
    }
}

impl PendingQueue {
    /// 只交付在本次施放内登记、允许在动作中间结算的能力。其余窗口保留原排位。
    pub(in crate::engine) fn pop_for_cast(
        &mut self,
        cast: u64,
        can_start: bool,
    ) -> Option<Pending> {
        let index = self.abilities.iter().position(|(_, ability)| {
            ability.unit().is_some_and(|p| {
                p.target_policy == TargetPolicy::FromAttack
                    && p.origin.as_ref().is_some_and(|o| o.resume == Some(cast))
            })
        })?;
        if !can_start && !self.abilities[index].1.effect() {
            return None;
        }
        let Ability::Unit(request) = self.abilities.remove(index)?.1 else {
            unreachable!("matched a unit request")
        };
        Some(request)
    }

    fn retain_units(&mut self, keep: impl Fn(&Pending) -> bool) {
        self.abilities.retain(|(_, p)| p.unit().is_none_or(&keep))
    }
    /// 两类请求各自按优先级排队，同级请求排在已有请求之后。
    fn push<K: Ord, T>(queue: &mut VecDeque<(K, T)>, priority: K, request: T) {
        let at = queue.partition_point(|(key, _)| key <= &priority);
        queue.insert(at, (priority, request));
    }
    pub(in crate::engine) fn cancel_phase(&mut self, index: usize) {
        self.abilities.retain(|(_, p)| !p.is_phase(index));
    }
    pub(in crate::engine) fn queue_phase(
        &mut self,
        index: usize,
        priority: InsertAbilityPriority,
    ) -> Result<(), String> {
        if self.abilities.iter().any(|(_, p)| p.is_phase(index)) {
            return Ok(());
        }
        if self.len() >= Self::LIMIT {
            return Err("pending queue full".into());
        }
        Self::push(&mut self.abilities, priority, Ability::Phase(index));
        Ok(())
    }

    pub(in crate::engine) const LIMIT: usize = 10_000;

    pub(in crate::engine) fn len(&self) -> usize {
        self.turns.len() + self.abilities.len()
    }

    /// 换阶段后动作下标失效。未选招的回合和独立召唤物仍沿用自己的请求。
    pub(in crate::engine) fn replace_actions(&mut self, actor: UnitId) {
        self.turns
            .retain(|(_, p)| p.actor != actor || p.action.is_none());
        self.retain_units(|p| p.actor != actor || p.summon.is_some() || p.action.is_none());
    }

    pub(in crate::engine) fn remove_actor(&mut self, actor: UnitId) {
        self.turns.retain(|(_, p)| p.actor != actor);
        self.clear_active_effect(actor);
        self.retain_units(|p| {
            p.actor != actor
                && (p.kind != RequestKind::InsertEffects
                    || p.target_policy == TargetPolicy::FromAttack
                    || p.primary_target != Some(actor))
        });
    }

    pub(super) fn cancel_deployment(&mut self, deployment: axis::Deployment) {
        self.retain_units(|p| !p.summon.is_some_and(|s| s.bound_to(deployment)));
    }

    pub(super) fn transfer_summon(&mut self, id: SummonId, owner: UnitId) {
        for (_, ability) in &mut self.abilities {
            if let Ability::Unit(request) = ability {
                if request.summon.is_some_and(|summon| summon.id() == id) {
                    request.actor = owner;
                }
            }
        }
    }

    pub(super) fn remove_summons(&mut self, owner: UnitId) {
        self.retain_units(|p| p.actor != owner || p.summon.is_none());
    }

    /// 只撤销指定监听的插入位置，保持其他请求的相对顺序。
    pub(in crate::engine) fn cancel_ordered(
        &mut self,
        actor: UnitId,
        action: ActionId,
        kind: RequestKind,
    ) {
        self.retain_units(|p| !p.is_unit_action(actor, action, kind));
    }

    pub(in crate::engine) fn revoke_elation_bonus(
        &mut self,
        actor: UnitId,
        source: Option<UnitId>,
    ) {
        for (_, request) in &mut self.turns {
            if let TargetPolicy::ElationTurn { source: giver, .. } = request.target_policy {
                if request.actor == actor && source.is_none_or(|id| id == giver) {
                    request.target_policy = TargetPolicy::Normal;
                }
            }
        }
    }

    fn clear_active_effect(&mut self, actor: UnitId) {
        // 死亡或退场结束本次绑定。复活后可重新申请，不能继承原队列位置。
        if self.starting_target == Some(actor)
            || self.active_effect.is_some_and(|(owner, _)| owner == actor)
        {
            self.active_effect = None;
        }
    }

    pub(in crate::engine) fn clear_inserts(&mut self, actor: UnitId) {
        self.clear_active_effect(actor);
        self.retain_units(|p| {
            p.kind != RequestKind::InsertEffects
                || (p.actor != actor
                    && (p.target_policy == TargetPolicy::FromAttack
                        || p.primary_target != Some(actor)))
        });
    }

    fn has_turn(&self, actor: UnitId, matches: impl Fn(&Pending) -> bool) -> bool {
        self.turns
            .iter()
            .any(|(_, p)| p.actor == actor && matches(p))
    }

    /// 重放排队至出队期间占用同一个连播名额，额外回合替代项也算在内。
    pub(in crate::engine) fn has_pending_replay(&self, actor: UnitId) -> bool {
        self.has_turn(actor, |p| p.target_policy == TargetPolicy::ReplayUltimate)
    }

    pub(in crate::engine) fn has_ultimate(&self, actor: UnitId) -> bool {
        self.has_turn(actor, |p| p.kind == RequestKind::Ultimate)
    }

    pub(in crate::engine) fn take_ultimate(&mut self, actor: UnitId) -> Option<Pending> {
        let i = self
            .turns
            .iter()
            .position(|(_, p)| p.actor == actor && p.kind == RequestKind::Ultimate)?;
        self.turns.remove(i).map(|(_, p)| p)
    }

    fn unit_abilities(&self) -> impl Iterator<Item = &Pending> {
        self.abilities.iter().filter_map(|(_, p)| p.unit())
    }

    /// 统计本人同一动作尚未执行的追击，排除召唤物和其他插入行动。
    pub(in crate::engine) fn follow_ups(
        &self,
        actor: UnitId,
        action: ActionId,
    ) -> impl Iterator<Item = &Pending> {
        self.unit_abilities()
            .filter(move |p| p.is_unit_action(actor, action, RequestKind::FollowUp))
    }

    pub(in crate::engine) fn has_follow_up(&self, actor: UnitId, action: ActionId) -> bool {
        self.follow_ups(actor, action).next().is_some()
    }

    /// 持续监听的预选回合按招式去重，其他来源的额外回合仍可独立排队。
    pub(in crate::engine) fn has_extra_skill_turn(&self, actor: UnitId, action: ActionId) -> bool {
        self.has_turn(actor, |p| {
            p.kind == RequestKind::ExtraTurn && p.action == Some(action)
        })
    }

    fn duplicate(&self, request: &Pending) -> bool {
        use TargetPolicy::{AllyCounter, Counter, ResumeSummon, ResumeTurn};
        let same_action = |p: &Pending| p.actor == request.actor && p.action == request.action;
        match request.target_policy {
            TargetPolicy::FromAttack => false,
            ResumeTurn => self.has_turn(request.actor, |p| p.target_policy == ResumeTurn),
            ResumeSummon => self
                .unit_abilities()
                .any(|p| p.summon == request.summon && p.target_policy == ResumeSummon),
            _ if request.kind == RequestKind::InsertEffects => self
                .unit_abilities()
                .any(|p| p.kind == request.kind && same_action(p)),
            Counter | AllyCounter { .. } => self.unit_abilities().any(|p| {
                same_action(p)
                    && match (p.target_policy, request.target_policy) {
                        (Counter, Counter) => true,
                        (AllyCounter { attack: a, .. }, AllyCounter { attack: b, .. }) => a == b,
                        _ => false,
                    }
            }),
            _ if request.kind == RequestKind::FreeUltimate => self.has_turn(request.actor, |p| {
                p.kind == request.kind && p.action == request.action
            }),
            _ => request.kind == RequestKind::Ultimate && self.has_ultimate(request.actor),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 登记与恢复共用部署校验。召唤轴可随变身转移，单位请求保持原执行者。
    fn bind_request_owner(&self, request: &mut Pending) -> bool {
        if let Some(summon) = request.summon {
            let Some(owner) = summon.owner(self) else {
                return false;
            };
            request.actor = owner;
        }
        true
    }

    /// 插入行动和零收支效果共用同一轮的截止时点，包括复活罚时造成的同刻到期。
    pub(in crate::engine) fn cycle_allows_insert(&self) -> bool {
        !self.exhausted && (self.cycle_av() > 0. || self.rules().unit_before_cycle)
    }

    /// 每次独立施放共用动作数和同刻优先级。已经开始的分段施放沿用原额度。
    pub(in crate::engine) fn can_start_action(&self) -> bool {
        self.actions < self.input.max_actions && self.cycle_allows_insert()
    }

    /// 亡语结清后撤销旧波次所有尚未开始的请求，新波次的入场监听从空队列开始。
    pub(in crate::engine) fn clear_wave_requests(&mut self) -> Result<(), String> {
        self.pending.turns.clear();
        while let Some((_, ability)) = self.pending.abilities.pop_front() {
            if let Ability::Phase(i) = ability {
                self.discard_phase_request(i)?;
            }
        }
        self.independents.requested_elation.clear();
        self.independents.extra_moments.clear();
        Ok(())
    }

    /// 在入队时固定队列和优先级，同级按成功入队的次序结算。未选招的回合由发起方标明来源。
    fn queue_pending(&mut self, request: Pending, turn: Option<InsertActionPriority>) {
        // 换阶段时撤销旧动作表上的请求。召唤轴使用自己的动作，不查询主人的动作槽。
        let selection = match (turn, request.summon, request.action) {
            (None, None, Some(id)) => Some(self.selection(request.actor, id)),
            _ => None,
        };
        // 额外战技可以是助战行动，也可以是普通插入能力。按申请方式区分同一招式的不同用途。
        let turn = turn.or_else(|| {
            let default = match request.kind {
                RequestKind::Ultimate | RequestKind::FreeUltimate | RequestKind::ExtraTurn => {
                    Some(InsertActionPriority::Normal)
                }
                RequestKind::ExtraSkill => None,
                RequestKind::FollowUp | RequestKind::InsertEffects => return None,
            };
            selection
                .and_then(|s| s.priorities.iter().find(|r| r.kind == request.kind))
                .map(|r| r.priority)
                .or(default)
        });
        if let Some(priority) = turn {
            self.pending.queued_resume |= request.target_policy == TargetPolicy::ResumeTurn;
            PendingQueue::push(&mut self.pending.turns, priority, request);
        } else {
            let priority = match selection.and_then(|s| s.ability) {
                Some(rule) => rule.priority,
                None if request.kind == RequestKind::InsertEffects => {
                    InsertAbilityPriority::Unspecified
                }
                None if self.units[request.actor].ally => InsertAbilityPriority::Attack,
                None => InsertAbilityPriority::EnemyAttack,
            };
            PendingQueue::push(
                &mut self.pending.abilities,
                priority,
                Ability::Unit(request),
            );
        }
    }

    /// 续射登记成功时交回战场结算。没有新登记时不重复补控或抽取目标。
    pub(in crate::engine) fn queue_resumptions(&mut self) -> Result<bool, String> {
        self.resume_unit_actions()?;
        Ok(std::mem::take(&mut self.pending.queued_resume))
    }

    /// 优先额外回合及排在它之前的终结技共用队列，返回本次实际轮到的请求。
    fn priority_request(&self) -> Option<usize> {
        let ids = &self.rules().uninterruptible_extra_turns;
        if ids.is_empty() {
            return None;
        }
        let mut earlier = None;
        let locked = self.enemy_timeline_suspension.active();
        for (index, (_, p)) in self.pending.turns.iter().enumerate() {
            let unit = &self.units[p.actor];
            if locked && !unit.ally {
                continue;
            }
            // 选人必须先完成。已指定动作的额外回合仍可打断自然选招，但保留排在它之前的终结技。
            if p.kind == RequestKind::ExtraTurn && ids.contains(&unit.spec.rule_id) {
                return Some(if p.action.is_some() {
                    earlier.unwrap_or(index)
                } else {
                    index
                });
            }
            if earlier.is_none() && p.is_ultimate() {
                earlier = Some(index);
            }
        }
        None
    }

    /// 锁定期间保留敌方主动回合。队首普通额外回合须等自然回合收尾。
    fn ordinary_request(&self) -> Option<ReadyRequest> {
        // 等待收尾时按完整队列判定队首。外层续选的插队规则要等当前层弹出后才恢复。
        let continuing = !self.turns.closing() && self.turns.has_continuation();
        let selecting = self
            .turns
            .natural_turn()
            .is_some_and(timeline::NaturalTurn::selecting);
        let locked = self.enemy_timeline_suspension.active();
        let turns = &self.pending.turns;
        // 同回合续选前可以插入终结技和追击，普通额外回合等本回合结束。
        if let Some(i) = turns.iter().position(|(_, p)| {
            (!continuing || p.kind != RequestKind::ExtraTurn)
                && (!locked || self.units[p.actor].ally || !self.units[p.actor].alive())
        }) {
            if self.turns.natural_turn().is_none() || turns[i].1.kind != RequestKind::ExtraTurn {
                return Some(ReadyRequest::Turn(i));
            }
            if !selecting {
                return None;
            }
        }
        // 选招前先结清形态、结界和治疗。普通追击、额外战技等原回合选招后才可执行。
        self.pending
            .abilities
            .iter()
            .position(|(_, p)| continuing || !selecting || p.effect())
            .map(ReadyRequest::Ability)
    }

    /// 先按原优先级选出一条请求，再检查该位置能否在当前窗口执行。不能越过暂缓的队首。
    fn decide_request(&self, policy: SelectionPolicy) -> RequestWindow {
        if !self.cycle_allows_insert() {
            return RequestWindow::default();
        }
        let can_start = self.can_start_action();
        let closing = self.turns.closing();
        let protected = can_start
            && matches!(policy, SelectionPolicy::Respect)
            && self.turns.has_continuation()
            && self.selection_permission() != InputPermission::Open;
        let priority = self.priority_request();
        let candidate = priority
            .map(ReadyRequest::Turn)
            .or_else(|| self.ordinary_request());
        let ready = candidate.filter(|entry| match *entry {
            ReadyRequest::Turn(i) => {
                let request = &self.pending.turns[i].1;
                can_start
                    && (!closing || request.is_ultimate())
                    && (!protected || request.kind == RequestKind::ExtraTurn)
            }
            ReadyRequest::Ability(i) => {
                !closing && !protected && (can_start || self.pending.abilities[i].1.effect())
            }
        });
        RequestWindow {
            protected,
            priority: priority.is_some() && ready.is_some(),
            ready,
        }
    }

    pub(in crate::engine) fn request_window(&self) -> RequestWindow {
        self.decide_request(SelectionPolicy::Respect)
    }

    fn consume_request(&mut self, decision: RequestWindow) -> Option<ScheduledRequest> {
        let ability = match decision.ready? {
            ReadyRequest::Turn(i) => Ability::Unit(self.pending.turns.remove(i)?.1),
            ReadyRequest::Ability(i) => self.pending.abilities.remove(i)?.1,
        };
        Some(ScheduledRequest(ability))
    }

    pub(in crate::engine) fn pop_ready_request(&mut self) -> Option<ScheduledRequest> {
        self.consume_request(self.request_window())
    }

    /// 准备面板已没有可选操作时，允许队首请求补回资源。原回合仍持有续选记录。
    pub(in crate::engine) fn pop_for_stalled_selection(&mut self) -> Option<ScheduledRequest> {
        self.consume_request(self.decide_request(SelectionPolicy::Stalled))
    }
}

impl PendingQueue {
    pub(in crate::engine) fn active_effect(&self) -> Option<(UnitId, ActionId)> {
        self.active_effect
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 直接效果出队后到结算结束期间继续占用请求名额，包括执行失败路径。
    pub(in crate::engine) fn with_active_effect<T>(
        &mut self,
        actor: UnitId,
        action: ActionId,
        primary: Option<UnitId>,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        self.pending.active_effect = Some((actor, action));
        let result = self.with_bound_target(primary, run);
        self.pending.active_effect = None;
        result
    }

    /// 开始回调中原目标退场时，由队列作废这次绑定。通知结束立即释放目标。
    pub(in crate::engine) fn notify_insert_start(
        &mut self,
        actor: UnitId,
        action: ActionId,
        origin: EffectOrigin<'_>,
        primary: Option<UnitId>,
    ) -> Result<bool, String> {
        self.pending.starting_target = primary;
        let notified = self.dispatch_action_event(
            BattleEvent::InsertEffectsStart,
            actor.into(),
            origin,
            primary,
        );
        self.pending.starting_target = None;
        notified?;
        Ok(self.pending.active_effect == Some((actor, action)))
    }

    /// 召唤部署、去重和队列容量在此统一检查。动作资格沿用声明的监听策略。
    pub(in crate::engine) fn enqueue(&mut self, request: Pending) -> Result<(), String> {
        self.enqueue_if_new(request, None).map(|_| ())
    }

    pub(in crate::engine) fn enqueue_if_new(
        &mut self,
        mut request: Pending,
        turn: Option<InsertActionPriority>,
    ) -> Result<bool, String> {
        if request.summon.is_some() && request.kind != RequestKind::FollowUp {
            return Err("traditional summons cannot request selectable turns".into());
        }
        if !self.bind_request_owner(&mut request) {
            return Ok(false);
        }
        let unit = &self.units[request.actor];
        if request.kind == RequestKind::Ultimate
            && unit
                .ultimate_resource
                .is_some_and(|balance| !balance.charged(unit))
        {
            return Ok(false);
        }
        if (request.kind == RequestKind::InsertEffects
            && self.event_depth > 0
            && request
                .action
                .is_some_and(|id| self.pending.active_effect == Some((request.actor, id))))
            || self.pending.duplicate(&request)
        {
            return Ok(false);
        }
        if let Some(index) = self.request_watch(&request) {
            let w = self.listeners.persistent[index];
            if (request.kind == RequestKind::FollowUp
                && self.pending.has_follow_up(w.actor, w.action))
                || (request.kind == RequestKind::ExtraTurn
                    && self.pending.has_extra_skill_turn(w.actor, w.action))
                || !self.watch_can_cast(index)?
            {
                return Ok(false);
            }
            if let Some(i) = w.ordered {
                if !self.prepare_ordered(i, &mut request)? {
                    return Ok(false);
                }
            }
        }
        self.check_pending_capacity()?;
        let actor = request.actor;
        trace!(
            self,
            "request_queued",
            self.execution_source(actor, request.summon.map(timeline::SummonRequest::id)),
            None,
            None,
            self.units[actor].request_balance(request.kind)
        );
        let event = BattleEvent::InsertEffectsQueued;
        let target = request.primary_target;
        let queued = if request.kind == RequestKind::InsertEffects && self.listeners.observes(event)
        {
            let id = request.action.ok_or("missing inserted effect action")?;
            Some(&self.action_table(actor).get(id).id)
        } else {
            None
        };
        if request.origin.is_none() {
            request.origin = Some(self.capture_insert(actor, target));
        }
        if request.kind == RequestKind::InsertEffects
            && request
                .action
                .is_some_and(|id| self.rescue_ability(actor, id))
            && !self.bind_rescue(&mut request)
        {
            return Ok(false);
        }
        self.queue_pending(request, turn);
        if let Some(id) = queued {
            self.dispatch_action_event(event, actor.into(), id.into(), target)?;
        }
        Ok(true)
    }

    pub(in crate::engine) fn check_pending_capacity(&self) -> Result<(), String> {
        if self.pending.len() + self.death_rattles.len() >= PendingQueue::LIMIT {
            return Err("pending action limit exceeded".into());
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;

    #[test]
    fn closing_defers_the_same_request_for_polling_and_consumption() {
        for priority in [false, true] {
            let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
                "../../../examples/duel.json"
            ))
            .unwrap()
            .battle;
            let actor = UnitId(0);
            if priority {
                scene.mechanics.uninterruptible_extra_turns.insert(actor);
            }
            let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
            state.open_extra_turn(actor, TargetPolicy::Normal).unwrap();
            state
                .enqueue(Pending {
                    actor,
                    kind: RequestKind::ExtraTurn,
                    summon: None,
                    action: None,
                    primary_target: None,
                    origin: None,
                    target_policy: TargetPolicy::Normal,
                })
                .unwrap();
            state.turns.request_close().unwrap();
            let window = state.request_window();
            assert!(!window.ready());
            assert!(!window.skips_registration());
            assert!(state.pop_ready_request().is_none());
            assert!(state.finish_closing_turn().unwrap());
            let window = state.request_window();
            assert!(window.ready());
            assert_eq!(window.skips_registration(), priority);
            let command = state.pop_ready_request().unwrap();
            assert!(matches!(command.resolve(&state), Some(Ability::Unit(p)) if p.actor == actor));
            assert!(!state.request_window().ready());
        }
    }
}
