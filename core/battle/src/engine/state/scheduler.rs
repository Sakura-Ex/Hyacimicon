//! 插入请求在入队时固定所在队列和次序。窗口决定可执行的队首，执行时再复查资格。
use super::*;
use std::collections::VecDeque;

/// 核对声明使用的实际动作表。敌人可以到后续阶段才解锁动作，忆灵和变身有自己的表。
pub(super) fn validate_priorities(s: &Scenario) -> Result<(), String> {
    let m = &s.mechanics;
    let has_action =
        |owner: &UnitId, id: &str, request: Option<RequestKind>, effects_only: bool| {
            let accepts = |action: &Action| {
                action.id == id
                    && (!effects_only || action.kind == ActionKind::InsertEffects)
                    && match request {
                        Some(RequestKind::Ultimate | RequestKind::FreeUltimate) => {
                            action.kind == ActionKind::Ultimate
                        }
                        Some(RequestKind::ExtraSkill) => action.kind == ActionKind::Skill,
                        Some(RequestKind::ExtraTurn) => {
                            matches!(action.kind, ActionKind::Basic | ActionKind::Skill)
                        }
                        Some(RequestKind::FollowUp | RequestKind::InsertEffects) => false,
                        None => matches!(
                            action.kind,
                            ActionKind::InsertEffects | ActionKind::FollowUp | ActionKind::Skill
                        ),
                    }
            };
            !id.trim().is_empty()
                && s.allies
                    .iter()
                    .chain(s.waves.iter().flatten())
                    .chain(m.memosprites.iter().map(|sprite| &sprite.unit))
                    .filter(|u| u.id == *owner)
                    .map(|u| u.actions.as_slice())
                    .chain(
                        m.transformations
                            .values()
                            .filter(|f| f.entity_id == *owner)
                            .map(|f| f.entity_actions.as_slice()),
                    )
                    .chain(
                        m.enemy_phases
                            .get(owner)
                            .into_iter()
                            .flatten()
                            .filter_map(|phase| phase.actions.as_deref()),
                    )
                    .flatten()
                    .any(accepts)
        };
    for (&owner, rules) in &m.insert_action_priorities {
        for (index, rule) in rules.iter().enumerate() {
            if !has_action(&owner, &rule.action, Some(rule.kind), false)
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
            if !has_action(&owner, id, None, rule.condition.is_some()) {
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
    fn effect(&self) -> bool {
        self.unit()
            .is_none_or(|p| p.kind == RequestKind::InsertEffects)
    }
}
impl PendingQueue {
    fn retain_units(&mut self, keep: impl Fn(&Pending) -> bool) {
        self.abilities.retain(|(_, p)| p.unit().is_none_or(&keep))
    }
    fn push_ability(&mut self, priority: InsertAbilityPriority, request: Ability) {
        let at = self.abilities.partition_point(|(key, _)| *key <= priority);
        self.abilities.insert(at, (priority, request));
    }
    pub(in crate::engine) fn cancel_phase(&mut self, index: usize) {
        self.abilities
            .retain(|(_, p)| !matches!(p,Ability::Phase(i) if *i==index));
    }
    pub(in crate::engine) fn queue_phase(
        &mut self,
        index: usize,
        priority: InsertAbilityPriority,
    ) -> Result<(), String> {
        if self
            .abilities
            .iter()
            .any(|(_, p)| matches!(p,Ability::Phase(i) if *i==index))
        {
            return Ok(());
        }
        if self.len() >= Self::LIMIT {
            return Err("pending queue full".into());
        }
        self.push_ability(priority, Ability::Phase(index));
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
        self.clear_inserts(actor);
        self.turns.retain(|(_, p)| p.actor != actor);
        self.retain_units(|p| p.actor != actor);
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
        self.retain_units(|p| {
            p.actor != actor || p.summon.is_some() || p.action != Some(action) || p.kind != kind
        });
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

    pub(in crate::engine) fn clear_inserts(&mut self, actor: UnitId) {
        // 死亡或退场结束本次绑定。复活后可重新申请，不能继承原队列位置。
        if self.starting_target == Some(actor)
            || self.active_effect.is_some_and(|(owner, _)| owner == actor)
        {
            self.active_effect = None;
        }
        self.retain_units(|p| {
            p.kind != RequestKind::InsertEffects
                || (p.actor != actor && p.primary_target != Some(actor))
        });
    }

    /// 重放排队至出队期间占用同一个连播名额，额外回合替代项也算在内。
    pub(in crate::engine) fn has_pending_replay(&self, actor: UnitId) -> bool {
        self.turns
            .iter()
            .any(|(_, p)| p.actor == actor && p.target_policy == TargetPolicy::ReplayUltimate)
    }

    pub(in crate::engine) fn has_ultimate(&self, actor: UnitId) -> bool {
        self.turns
            .iter()
            .any(|(_, p)| p.actor == actor && p.kind == RequestKind::Ultimate)
    }
    /// 统计本人同一动作尚未执行的追击，排除召唤物和其他插入行动。
    pub(in crate::engine) fn follow_ups(
        &self,
        actor: UnitId,
        action: ActionId,
    ) -> impl Iterator<Item = &Pending> {
        self.abilities
            .iter()
            .filter_map(|(_, p)| p.unit())
            .filter(move |p| {
                p.kind == RequestKind::FollowUp
                    && p.actor == actor
                    && p.summon.is_none()
                    && p.action == Some(action)
            })
    }

    pub(in crate::engine) fn has_follow_up(&self, actor: UnitId, action: ActionId) -> bool {
        self.follow_ups(actor, action).next().is_some()
    }

    /// 持续监听的预选回合按招式去重，其他来源的额外回合仍可独立排队。
    pub(in crate::engine) fn has_extra_skill_turn(&self, actor: UnitId, action: ActionId) -> bool {
        self.turns.iter().any(|(_, p)| {
            p.kind == RequestKind::ExtraTurn && p.actor == actor && p.action == Some(action)
        })
    }

    pub(in crate::engine) fn duplicate(&self, request: &Pending) -> bool {
        use TargetPolicy::{AllyCounter, Counter};
        match request.target_policy {
            TargetPolicy::ResumeTurn => self.turns.iter().any(|(_, p)| {
                p.actor == request.actor && p.target_policy == TargetPolicy::ResumeTurn
            }),
            TargetPolicy::ResumeSummon => {
                self.abilities
                    .iter()
                    .filter_map(|(_, p)| p.unit())
                    .any(|p| {
                        p.summon == request.summon && p.target_policy == TargetPolicy::ResumeSummon
                    })
            }
            _ if request.kind == RequestKind::InsertEffects => self
                .abilities
                .iter()
                .filter_map(|(_, p)| p.unit())
                .any(|p| {
                    p.kind == request.kind && p.actor == request.actor && p.action == request.action
                }),
            Counter | AllyCounter { .. } => self
                .abilities
                .iter()
                .filter_map(|(_, p)| p.unit())
                .any(|p| {
                    p.actor == request.actor
                        && p.action == request.action
                        && match (p.target_policy, request.target_policy) {
                            (Counter, Counter) => true,
                            (AllyCounter { attack: a, .. }, AllyCounter { attack: b, .. }) => {
                                a == b
                            }
                            _ => false,
                        }
                }),
            _ if request.kind == RequestKind::FreeUltimate => self.turns.iter().any(|(_, p)| {
                p.kind == RequestKind::FreeUltimate
                    && p.actor == request.actor
                    && p.action == request.action
            }),
            _ => request.kind == RequestKind::Ultimate && self.has_ultimate(request.actor),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 插入行动和零收支效果共用同一轮的截止时点，包括复活罚时造成的同刻到期。
    pub(in crate::engine) fn cycle_allows_insert(&self) -> bool {
        !self.exhausted && (self.cycle_av() > 0. || self.input.mechanics.unit_before_cycle)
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

    /// 动作下标绑定当前执行者的动作表。换阶段时先撤销旧请求，召唤轴不借用主人的动作下标。
    fn ability_priority(&self, request: &Pending) -> InsertAbilityPriority {
        let caster = &self.units[request.actor.index()];
        if let (None, Some(action)) = (request.summon, request.action) {
            if let Some(rule) = self.selection(request.actor, action).ability {
                return rule.priority;
            }
        }
        if request.kind == RequestKind::InsertEffects {
            InsertAbilityPriority::Unspecified
        } else if caster.ally {
            InsertAbilityPriority::Attack
        } else {
            InsertAbilityPriority::EnemyAttack
        }
    }

    /// 额外战技可以是助战行动，也可以是普通插入能力。按申请方式区分同一招式的不同用途。
    fn action_priority(&self, request: &Pending) -> Option<InsertActionPriority> {
        let default = match request.kind {
            RequestKind::Ultimate | RequestKind::FreeUltimate | RequestKind::ExtraTurn => {
                Some(InsertActionPriority::Normal)
            }
            RequestKind::ExtraSkill => None,
            RequestKind::FollowUp | RequestKind::InsertEffects => return None,
        };
        let Some(action) = request.action else {
            return default;
        };
        self.selection(request.actor, action)
            .priorities
            .iter()
            .find(|r| r.kind == request.kind)
            .map(|r| r.priority)
            .or(default)
    }

    /// 在入队时固定优先级，同级按成功入队的次序结算。未选招的回合由发起方标明来源。
    pub(in crate::engine) fn queue_pending(
        &mut self,
        request: Pending,
        turn: Option<InsertActionPriority>,
    ) {
        if let Some(priority) = turn.or_else(|| self.action_priority(&request)) {
            let turns = &mut self.pending.turns;
            let at = turns.partition_point(|(key, _)| *key <= priority);
            turns.insert(at, (priority, request));
        } else {
            let priority = self.ability_priority(&request);
            self.pending.push_ability(priority, Ability::Unit(request));
        }
    }

    /// 优先额外回合及排在它之前的终结技共用队列，返回本次实际轮到的请求。
    pub(in crate::engine) fn priority_request(&self) -> Option<usize> {
        let ids = &self.input.mechanics.uninterruptible_extra_turns;
        if ids.is_empty() {
            return None;
        }
        let turns = &self.pending.turns;
        let index = turns.iter().position(|(_, p)| {
            p.kind == RequestKind::ExtraTurn
                && ids.contains(&self.units[p.actor.index()].spec.rule_id)
                && (self.units[p.actor.index()].ally || !self.enemy_timeline_suspension.active())
        })?;
        // 选人必须先完成。已指定动作的额外回合仍可打断自然选招，但保留排在它之前的终结技。
        if turns[index].1.action.is_some() {
            if let Some(earlier) = turns.iter().take(index).position(|(_, p)| {
                matches!(p.kind, RequestKind::Ultimate | RequestKind::FreeUltimate)
                    && (self.units[p.actor.index()].ally
                        || !self.enemy_timeline_suspension.active())
            }) {
                return Some(earlier);
            }
        }
        Some(index)
    }

    /// 锁定期间保留敌方主动回合。队首普通额外回合须等自然回合收尾。
    fn ready_request(&self) -> Option<ReadyRequest> {
        if let Some(i) = self.priority_request() {
            return Some(ReadyRequest::Turn(i));
        }
        let turns = &self.pending.turns;
        // 同回合续选前可以插入终结技和追击，普通额外回合等本回合结束。
        let index = if !self.continuations.is_empty() {
            turns.iter().position(|(_, p)| {
                p.kind != RequestKind::ExtraTurn
                    && (!self.enemy_timeline_suspension.active()
                        || self.units[p.actor.index()].ally
                        || !self.units[p.actor.index()].alive())
            })
        } else if self.enemy_timeline_suspension.active() {
            turns.iter().position(|(_, p)| {
                self.units[p.actor.index()].ally || !self.units[p.actor.index()].alive()
            })
        } else {
            (!turns.is_empty()).then_some(0)
        };
        if let Some(i) = index {
            if self.turn.is_none() || turns[i].1.kind != RequestKind::ExtraTurn {
                return Some(ReadyRequest::Turn(i));
            }
            if !matches!(self.turn, Some(NaturalTurn::Selecting(_))) {
                return None;
            }
        }
        // 选招前先结清形态、结界和治疗。普通追击、额外战技等原回合选招后才可执行。
        if self.continuations.is_empty() && matches!(self.turn, Some(NaturalTurn::Selecting(_))) {
            return self
                .pending
                .abilities
                .iter()
                .position(|(_, p)| p.effect())
                .map(ReadyRequest::Ability);
        }
        (!self.pending.abilities.is_empty()).then_some(ReadyRequest::Ability(0))
    }
    pub(in crate::engine) fn has_ready_request(&self) -> bool {
        self.ready_request().is_some()
    }

    pub(in crate::engine) fn take_ending_extra_turn(&mut self) -> Option<UnitId> {
        let actor = self.closing_extra_turn?;
        if let Some(ReadyRequest::Turn(i)) = self.ready_request() {
            if matches!(
                self.pending.turns[i].1.kind,
                RequestKind::Ultimate | RequestKind::FreeUltimate
            ) {
                return None;
            }
        }
        self.closing_extra_turn = None;
        Some(actor)
    }

    /// 续选期间只有优先额外回合能打断受保护的选招。排在它前面的终结技仍须等原回合让出操作权。
    pub(in crate::engine) fn pop_ready_request(
        &mut self,
        protect_selection: bool,
    ) -> Option<Ability> {
        match self.ready_request()? {
            ReadyRequest::Turn(i)
                if !protect_selection || self.pending.turns[i].1.kind == RequestKind::ExtraTurn =>
            {
                self.pending.turns.remove(i).map(|(_, p)| Ability::Unit(p))
            }
            ReadyRequest::Ability(i) if !protect_selection => {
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
