//! 插入请求在入队时固定所在队列和次序。窗口决定可执行的队首，执行时再复查资格。
use super::*;
use std::collections::VecDeque;

/// 核对声明使用的实际动作表。敌人可以到后续阶段才解锁动作，忆灵和变身有自己的表。
pub(super) fn validate_priorities(s: &Scenario) -> Result<(), String> {
    use ActionKind::{Basic, FollowUp, InsertEffects, Skill, Ultimate};
    let m = &s.mechanics;
    let has_action = |owner: UnitId, id: &str, kinds: &[ActionKind]| {
        let base = s
            .allies
            .get(owner.index())
            .or_else(|| s.enemy(owner))
            .or_else(|| memosprites::template(m, owner).map(|(_, s)| &s.unit))
            .map(|u| &u.actions)
            .or_else(|| {
                m.transformations
                    .values()
                    .find(|f| f.entity_id == owner)
                    .map(|f| &f.entity_actions)
            });
        let phases = m
            .enemy_phases
            .get(&owner)
            .into_iter()
            .flatten()
            .filter_map(|p| p.actions.as_ref());
        !id.trim().is_empty()
            && base
                .into_iter()
                .chain(phases)
                .flatten()
                .any(|a| a.id == id && kinds.contains(&a.kind))
    };
    for (&owner, rules) in &m.insert_action_priorities {
        for (index, rule) in rules.iter().enumerate() {
            let kinds: &[ActionKind] = match rule.kind {
                RequestKind::Ultimate | RequestKind::FreeUltimate => &[Ultimate],
                RequestKind::ExtraSkill => &[Skill],
                RequestKind::ExtraTurn => &[Basic, Skill],
                RequestKind::FollowUp | RequestKind::InsertEffects => &[],
            };
            if !has_action(owner, &rule.action, kinds)
                || rules[..index]
                    .iter()
                    .any(|r| r.kind == rule.kind && r.action == rule.action)
            {
                return Err(format!("invalid or duplicate insert_action_priorities[{owner:?}][{index}] for {:?} {:?}", rule.kind, rule.action));
            }
        }
    }
    for (&owner, rules) in &m.insert_abilities {
        for (id, rule) in rules {
            let kinds: &[ActionKind] = if rule.condition.is_some() {
                &[InsertEffects]
            } else {
                &[InsertEffects, FollowUp, Skill]
            };
            if !has_action(owner, id, kinds) {
                return Err(format!("invalid insert_abilities[{owner:?}][{id:?}]"));
            }
        }
    }
    Ok(())
}

enum ReadyRequest {
    Turn(usize),
    Ability(usize),
}

/// 插入行动与插入能力分别排队。出队时由 [State::ready_request] 判断当前可用的窗口。
#[derive(Clone, Default)]
pub(in crate::engine) struct PendingQueue {
    /// 一次纯效果内部的嵌套通知仍能看到该请求占用的位置。
    pub(in crate::engine) active_effect: Option<(UnitId, ActionId)>,
    /// 开始通知期间单独保留原目标。嵌套监听可以临时切换选人上下文。
    pub(in crate::engine) starting_target: Option<UnitId>,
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
                && (p.kind != RequestKind::InsertEffects || p.primary_target != Some(actor))
        });
    }

    pub(in crate::engine) fn cancel_deployment(&mut self, deployment: axis::Deployment) {
        self.retain_units(|p| !p.summon.is_some_and(|s| s.bound_to(deployment)));
    }

    pub(in crate::engine) fn transfer_summon(&mut self, id: SummonId, owner: UnitId) {
        for (_, ability) in &mut self.abilities {
            if let Ability::Unit(request) = ability {
                if request.summon.is_some_and(|summon| summon.id() == id) {
                    request.actor = owner;
                }
            }
        }
    }

    pub(in crate::engine) fn remove_summons(&mut self, owner: UnitId) {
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
                || (p.actor != actor && p.primary_target != Some(actor))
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

    pub(in crate::engine) fn duplicate(&self, request: &Pending) -> bool {
        use TargetPolicy::{AllyCounter, Counter, ResumeSummon, ResumeTurn};
        let same_action = |p: &Pending| p.actor == request.actor && p.action == request.action;
        match request.target_policy {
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
    pub(in crate::engine) fn bind_request_owner(&self, request: &mut Pending) -> bool {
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
    pub(in crate::engine) fn clear_wave_requests(&mut self) {
        self.pending.turns.clear();
        while let Some((_, ability)) = self.pending.abilities.pop_front() {
            if let Ability::Phase(i) = ability {
                self.discard_phase_request(i);
            }
        }
        self.independents.requested_elation.clear();
        self.independents.extra_moments.clear();
    }

    /// 在入队时固定队列和优先级，同级按成功入队的次序结算。未选招的回合由发起方标明来源。
    pub(in crate::engine) fn queue_pending(
        &mut self,
        request: Pending,
        turn: Option<InsertActionPriority>,
    ) {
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

    /// 优先额外回合及排在它之前的终结技共用队列，返回本次实际轮到的请求。
    pub(in crate::engine) fn priority_request(&self) -> Option<usize> {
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
    fn ready_request(&self) -> Option<ReadyRequest> {
        if let Some(i) = self.priority_request() {
            return Some(ReadyRequest::Turn(i));
        }
        let continuing = !self.continuations.is_empty();
        let selecting = self
            .timeline
            .natural_turn()
            .is_some_and(timeline::NaturalTurn::selecting);
        let locked = self.enemy_timeline_suspension.active();
        let turns = &self.pending.turns;
        // 同回合续选前可以插入终结技和追击，普通额外回合等本回合结束。
        if let Some(i) = turns.iter().position(|(_, p)| {
            (!continuing || p.kind != RequestKind::ExtraTurn)
                && (!locked || self.units[p.actor].ally || !self.units[p.actor].alive())
        }) {
            if self.timeline.natural_turn().is_none() || turns[i].1.kind != RequestKind::ExtraTurn {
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
    pub(in crate::engine) fn has_ready_request(&self) -> bool {
        self.ready_request().is_some()
    }

    /// 额外回合收尾前只让队首终结技先行。受保护的续选只允许优先额外回合打断，
    /// 排在它前面的终结技仍须等原回合让出操作权。
    pub(in crate::engine) fn pop_ready_request(
        &mut self,
        protect_selection: bool,
    ) -> Option<Ability> {
        let closing = self.closing_extra_turn.is_some();
        match self.ready_request()? {
            ReadyRequest::Turn(i) => {
                let request = &self.pending.turns[i].1;
                if (closing && !request.is_ultimate())
                    || (protect_selection && request.kind != RequestKind::ExtraTurn)
                {
                    return None;
                }
                self.pending.turns.remove(i).map(|(_, p)| Ability::Unit(p))
            }
            ReadyRequest::Ability(i) if !closing && !protect_selection => {
                self.pending.abilities.remove(i).map(|(_, p)| p)
            }
            _ => None,
        }
    }

    /// 动作额度耗尽时也遵守正常队首。纯效果可以收尾，不能越过一次待执行的行动。
    pub(in crate::engine) fn pop_finishing_effect(&mut self) -> Option<Ability> {
        let ReadyRequest::Ability(i) = self.ready_request()? else {
            return None;
        };
        if self.closing_extra_turn.is_some() || !self.pending.abilities[i].1.effect() {
            return None;
        }
        self.pending.abilities.remove(i).map(|(_, p)| p)
    }
}
