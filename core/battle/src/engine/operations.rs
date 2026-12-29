//! 合法操作、操作权与动作入口的资源结算。
mod eligibility;
mod formation;
mod inserts;
mod mind_control;
pub(super) use mind_control::ControlActions;
mod profiles;
pub(super) use profiles::{ActionProfile, ActionProfiles};
mod sequence;
mod targets;
pub(super) use targets::{
    BounceTargets, NoPrimary, PrimaryBinding, QueuedTarget, TargetPlan, TargetValidity, Targets,
};
mod values;
pub(super) use values::{HitValues, ValueContext};

use super::observation::DecisionBuffers;
use super::state::TargetPolicy;
use super::*;

/// 动作的执行方式决定实际费用；普通和额外施放共用同一份战技定义。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CastMode {
    Normal,
    /// 受控者执行动作，效果由控制者的面板结算。
    Controlled(UnitId),
    Moment,
    Prepaid(u8),
    UntargetedDeathRattle,
    ExtraTurn(Option<u8>),
    FreeUltimate,
    ExtraSkill {
        copy_can_repeat: bool,
    },
    /// 助战作为额外战技时，在标记回调前结清能量，保留额外战技身份。
    PrepaidExtraSkill,
    Copy,
}

impl CastMode {
    pub(super) fn is_extra_skill(self) -> bool {
        matches!(self, Self::ExtraSkill { .. } | Self::PrepaidExtraSkill)
    }

    pub(super) fn sp_cost(self, action: &Action) -> u8 {
        match self {
            Self::UntargetedDeathRattle
            | Self::FreeUltimate
            | Self::Copy
            | Self::ExtraSkill { .. }
            | Self::PrepaidExtraSkill
            | Self::Controlled(_) => 0,
            Self::Normal | Self::Prepaid(_) | Self::ExtraTurn(_) | Self::Moment => action.sp_cost,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CopyState {
    Original,
    Requested,
    Copied,
}

/// 复制窗口结束后的施放结果。仅在首次施放失效时保留窗口绑定的主目标。
pub(super) enum CastStart {
    Started,
    CopyOnly,
    OutOfBudget,
    Invalidated(Option<UnitId>),
}

/// 动作来自单位技能表、传统召唤轴或控制效果。控制效果提供的专用动作没有技能槽。
#[derive(Clone, Copy)]
enum CastSource {
    Slot(ActionId),
    Summon(SummonId),
    Controlled,
}

impl CastSource {
    fn slot(self) -> Option<ActionId> {
        match self {
            Self::Slot(id) => Some(id),
            _ => None,
        }
    }

    fn summon(self) -> Option<SummonId> {
        match self {
            Self::Summon(id) => Some(id),
            _ => None,
        }
    }
}

/// 嵌套攻击和监听器可以改变攻击来源，完整动作仍归原施放者。
#[derive(Clone, Copy)]
pub(super) struct ActiveAction<'a> {
    pub(super) spent_sp: bool,
    copy: CopyState,
    actor: UnitId,
    source: CastSource,
    profile: profiles::ActionProfile,
    pub(super) event_name: Option<EventNameId>,
    pub(super) kind: ActionKind,
    pub(super) mode: CastMode,
    pub(super) definition: &'a Action,
}

impl ActiveAction<'_> {
    pub(super) fn is_copy(&self) -> bool {
        self.copy == CopyState::Copied
    }

    fn payment_mode(&self) -> CastMode {
        if self.is_copy() {
            CastMode::Copy
        } else {
            self.mode
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn casting_assist(&self) -> bool {
        self.current_action.is_some_and(|a| {
            a.source
                .slot()
                .is_some_and(|id| self.assist_rule(a.actor, id).is_some())
        })
    }

    pub(super) fn in_extra_turn(&self, actor: UnitId) -> bool {
        self.current_action
            .is_some_and(|a| a.actor == actor && matches!(a.mode, CastMode::ExtraTurn(_)))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Segment {
    pub(super) actor: UnitId,
    pub(super) action: ActionId,
    offset: usize,
    pub(super) index: usize,
    pub(super) turn: Option<DecisionPoint>,
}

pub(super) enum ManualWindow {
    Await,
    Forced(BoundOperation),
    Pass,
}

/// 同一动作槽可供本人切档、队友发起助战。列候选和提交时都按选招者解释。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TurnChoice {
    Cast,
    Assist,
    Enhance,
    Cancel,
}

impl TurnChoice {
    pub(super) fn is_control(self) -> bool {
        matches!(self, Self::Enhance | Self::Cancel)
    }
}

impl Pending {
    /// 单位的已绑定动作以普通选人策略排队，特殊请求在登记时指定重选规则。
    pub(super) fn for_action(
        actor: UnitId,
        kind: RequestKind,
        action: ActionId,
        primary_target: Option<UnitId>,
    ) -> Self {
        Self {
            actor,
            kind,
            summon: None,
            action: Some(action),
            primary_target,
            target_policy: TargetPolicy::Normal,
        }
    }
}

impl Action {
    /// 一次性召唤物在动作末尾退场。开场登记、部署、恢复和事件归属共用这一声明。
    pub(super) fn is_single_use_summon(&self) -> bool {
        matches!(self.effects.last(), Some(Effect::DismissSummon))
    }
}

/// 返回回合动作下一次暂停选人的位置。此前的效果沿用本段主目标。
fn next_turn_selection(effects: &[Effect]) -> Option<usize> {
    effects.iter().position(Effect::is_turn_selection)
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn action_table(&self, actor: UnitId) -> &ActionTable<'a> {
        &self.units[actor].spec.actions
    }

    pub(super) fn action_caster(&self) -> Option<UnitId> {
        self.current_action.map(|a| a.actor)
    }

    /// 技能监听保留主人作为单位来源，按施放时的动作查询实际召唤轴。
    pub(super) fn casting_summon_axis(&self) -> Option<usize> {
        let summon = self.current_action?.source.summon()?;
        Some(self.summons[summon.0].axis)
    }

    /// 只返回该施放者的动作，联合攻击借用面板时仍以原施放者为准。
    pub(super) fn caster_action(&self, actor: UnitId) -> Option<&ActiveAction<'a>> {
        self.current_action.as_ref().filter(|a| a.actor == actor)
    }

    /// 传统召唤物借用主人索引派发事件，直到动作结束都要区分实际执行者。
    pub(super) fn acting_unit(&self) -> Option<UnitId> {
        self.current_action
            .filter(|a| !matches!(a.source, CastSource::Summon(_)))
            .map(|a| a.actor)
    }

    /// 先检查战技免耗，再计算强化普攻抵扣。返回实付点数和需要扣层的状态位置。
    pub(super) fn sp_payment(
        &self,
        actor: UnitId,
        action: &Action,
        mode: CastMode,
    ) -> (u8, Option<usize>) {
        let cost = mode.sp_cost(action);
        if cost == 0 {
            return (0, None);
        }
        let unit = &self.units[actor];
        let choices = &unit.spec.actions.choices;
        if action.kind == ActionKind::Skill
            && choices
                .free_skill
                .is_some_and(|key| unit.modifiers.contains(key))
        {
            return (0, None);
        }
        let (ActionKind::Basic, Some(id)) = (action.kind, choices.substitute) else {
            return (cost, None);
        };
        let stacks = unit
            .modifiers
            .instances
            .iter()
            .enumerate()
            .find(|(_, m)| m.link.is_none() && m.state.source == actor && m.state.id == id);
        stacks.map_or((cost, None), |(index, m)| {
            let used = m.state.stacks.min(u32::from(cost)) as u8;
            (cost - used, Some(index))
        })
    }

    /// 调用前已确认可支付。保留实付值供行动开始后的资源事件使用。
    pub(super) fn pay(
        &mut self,
        actor: UnitId,
        action: &Action,
        mode: CastMode,
    ) -> Result<u8, String> {
        self.pay_with_markers(actor, action, mode, |_| Ok(()))
    }

    /// 校验共享点数和能量后一次扣清。标记和次数在首次通知前写入，实付事件留到动作开始。
    pub(super) fn pay_with_markers(
        &mut self,
        actor: UnitId,
        action: &Action,
        mode: CastMode,
        markers: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<u8, String> {
        if action.energy_cost > self.units[actor].energy {
            return Err("insufficient energy".into());
        }
        let (spent, substitute) = self.sp_payment(actor, action, mode);
        let side = self.side(actor);
        let points = resources::ValueChange::point_payment(self.sp[side], spent)?;
        let mut exhausted = None;
        if let Some(index) = substitute {
            let book = &mut self.units[actor].modifiers;
            let marker = &mut book.instances[index];
            marker.state.stacks -= u32::from(action.sp_cost - spent);
            if marker.state.stacks == 0 {
                // 建场时已排除属性、弱点和状态链接。独立叠层只消费选中的实例。
                exhausted = Some(marker.state.id);
                book.remove_at(index, |_| {});
            }
            trace!(
                self,
                "modifier_spent",
                actor,
                actor,
                self.rules()
                    .skill_point_substitutes
                    .get(&self.rule_id(actor))
                    .map(String::as_str),
                f64::from(action.sp_cost - spent)
            );
        }
        self.sp[side] = points.after;
        let unit = &mut self.units[actor];
        let debit = match (action.kind, &mut unit.ultimate_resource) {
            (ActionKind::Ultimate, Some(balance)) => balance
                .spend()
                .map(|change| ("ultimate_resource_cost", change)),
            _ => {
                let change = resources::ValueChange::payment(unit.energy, action.energy_cost);
                unit.energy = change.after;
                Some(("energy_cost", change))
            }
        };
        markers(self)?;
        if let Some((_event, _change)) = debit {
            trace!(
                self,
                _event,
                actor,
                actor,
                action.id.as_str(),
                -_change.actual
            );
        }
        // 费用已结清。移除回调可以回能或重施标记，按新状态继续行动。
        if let Some(key) = exhausted {
            if self.modifier_index.promotion == Some(key) {
                self.sync_banger_caps();
            }
            trace!(
                self,
                "modifier_removed",
                actor,
                actor,
                self.modifier_index[key].name
            );
            self.notify_modifier_removed(actor, key, actor)?;
        }
        Ok(spent)
    }

    /// Queue an insertion, deduplicating ultimates and like-for-like counters.
    pub(super) fn enqueue(&mut self, request: Pending) -> Result<(), String> {
        self.enqueue_if_new(request, None).map(|_| ())
    }

    /// 使用当前动作的原始定义排队，监听者可以与施放者不同。
    pub(super) fn replay_ultimate_or_extra_turn(&mut self) -> Result<(), String> {
        let active = self
            .current_action
            .filter(|a| a.kind == ActionKind::Ultimate)
            .ok_or("replay requires an ultimate")?;
        let actor = active.actor;
        if !self.units[actor].alive() || self.pending.has_pending_replay(actor) {
            return Ok(());
        }
        let index = active
            .source
            .slot()
            .filter(|&id| self.action_table(actor).still_binds(id, active.definition))
            .ok_or("missing replay action")?;
        if !self.affordable(actor, index, CastMode::FreeUltimate) {
            return self.request_replay_turn(actor);
        }

        self.enqueue_if_new(
            Pending {
                target_policy: TargetPolicy::ReplayUltimate,
                ..Pending::for_action(actor, RequestKind::FreeUltimate, index, self.bound_target)
            },
            Some(InsertActionPriority::Chain),
        )
        .map(|_| ())
    }

    /// 原终结技受限时，沿用连播优先级和待执行标记。
    pub(super) fn request_replay_turn(&mut self, actor: UnitId) -> Result<(), String> {
        self.request_extra_turn(
            actor,
            InsertActionPriority::Chain,
            TargetPolicy::ReplayUltimate,
        )
        .map(|_| ())
    }

    /// 没有预选动作时，顺序由发起回合的技能或玩法明确给出。
    pub(super) fn request_extra_turn(
        &mut self,
        actor: UnitId,
        priority: InsertActionPriority,
        target_policy: TargetPolicy,
    ) -> Result<bool, String> {
        self.enqueue_if_new(
            Pending {
                actor,
                kind: RequestKind::ExtraTurn,
                summon: None,
                action: None,
                primary_target: None,
                target_policy,
            },
            Some(priority),
        )
    }

    pub(super) fn enqueue_if_new(
        &mut self,
        mut request: Pending,
        turn: Option<InsertActionPriority>,
    ) -> Result<bool, String> {
        if request.summon.is_some() && request.kind != RequestKind::FollowUp {
            return Err("traditional summons cannot request selectable turns".into());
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
            self.execution_source(actor, request.summon),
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
        self.queue_pending(request, turn);
        if let Some(id) = queued {
            self.dispatch_action_event(event, actor.into(), id.into(), target)?;
        }
        Ok(true)
    }

    fn check_pending_capacity(&self) -> Result<(), String> {
        if self.pending.len() + self.death_rattles.len() >= state::PendingQueue::LIMIT {
            return Err("pending action limit exceeded".into());
        }
        Ok(())
    }

    /// 纯效果借用不可手选的动作槽。执行时跳过动作收支，定义中也必须明确为零。
    /// 将插入效果声明绑定为唯一、无消耗的动作。后续 `can_insert_effects` 直接接收 `ActionId`。
    pub(super) fn insert_effect_index(
        actions: &ActionTable<'_>,
        id: &str,
    ) -> Result<ActionId, String> {
        match *actions.named(id) {
            [] => Err("unknown inserted effect action".into()),
            [index] if actions.get(index).valid_insert_effects() => Ok(index),
            _ => Err("inserted effects require a unique costless effect action".into()),
        }
    }

    pub(super) fn request_insert_effects(
        &mut self,
        actor: UnitId,
        requested: Option<&str>,
        target: Target,
    ) -> Result<(), String> {
        let id = requested.ok_or("missing inserted effect action")?;
        let index = Self::insert_effect_index(self.action_table(actor), id)?;
        if !self.can_insert_effects(actor, index) {
            return Ok(());
        }
        let mut targets = self.targets(actor, id.into(), target)?;
        let primary = match targets.as_mut_slice() {
            [] => return Ok(()),
            [i] => *i,
            _ => return Err("inserted effects require a single primary target".into()),
        };
        // EventTarget 等上下文引用只保证存活。允许保留后续禁选的目标，须先合法锁定。
        if target != Target::SelfUnit && !self.selectable(actor, primary) {
            return Ok(());
        }
        let request = Pending::for_action(actor, RequestKind::InsertEffects, index, Some(primary));
        self.enqueue(request)
    }

    /// 对敌额外战技继承本人当前主目标，指定队友的战技沿用本次选人结果。
    pub(super) fn request_extra_skill(
        &mut self,
        actor: UnitId,
        requested: Option<&str>,
        target: Target,
    ) -> Result<(), String> {
        if self.current_action.is_some_and(|a| {
            a.mode.is_extra_skill() && (a.actor == actor || target == Target::ContextTarget)
        }) {
            return Ok(());
        }
        let actions = self.action_table(actor);
        let (index, primary) = if target == Target::ContextTarget && self.current_summon.is_none() {
            let primary = self
                .target_context
                .target
                .ok_or("missing ally skill context")?;
            let name = requested
                .filter(|id| !id.trim().is_empty())
                .ok_or("missing ally skill action")?;
            match *actions.named(name) {
                [] => return Err("unknown ally skill".into()),
                [index]
                    if actions.get(index).kind == ActionKind::Skill
                        && actions.get(index).energy_cost == 0.
                        && self.targets_allies(actor, index)
                        && self.units[primary].ally == self.units[actor].ally
                        && self.action_targets(actor, index).selectable(primary)
                        && self.primary_rule_matches(actor, index, primary) =>
                {
                    (index, Some(primary))
                }
                _ => {
                    return Err(format!(
                        "expected a unique ally skill and valid target for {name:?}"
                    ))
                }
            }
        } else if let Some(index) = actions
            .choices
            .assist
            .filter(|&slot| requested == Some(actions.get(slot).id.as_str()))
        {
            if target != Target::SelfUnit {
                return Err("assist requires self_unit".into());
            }
            (index, None)
        } else {
            if target != Target::SelfUnit || self.current_summon.is_some() {
                return Err("extra_skill requires a unit's self_unit request".into());
            }
            if !self
                .caster_action(actor)
                .is_some_and(|a| a.kind.is_turn_action())
            {
                return Err("extra_skill requires the caster's own basic attack or skill".into());
            }
            if !self.units[actor].alive() {
                return Ok(());
            }
            let id = requested
                .filter(|id| !id.is_empty())
                .ok_or("extra_skill requires an action ID")?;
            let index = self.unique_enemy_action(actor, id, ActionKind::Skill, "extra_skill")?;
            return self.enqueue_enemy_skill(actor, index, TargetPolicy::EnemyOrRandom);
        };
        if !self.units[actor].alive() {
            return Ok(());
        }
        self.enqueue(Pending::for_action(
            actor,
            RequestKind::ExtraSkill,
            index,
            primary,
        ))
    }

    pub(super) fn request_extra_skill_from_copy(&mut self, actor: UnitId) -> Result<(), String> {
        let Some(ActiveAction {
            actor: caster,
            copy: CopyState::Copied,
            mode: CastMode::ExtraSkill { copy_can_repeat },
            source: CastSource::Slot(slot),
            definition,
            ..
        }) = &mut self.current_action
        else {
            return Ok(());
        };
        let slot = *slot;
        let unit = &self.units[actor];
        if *caster != actor
            || self.current_summon.is_some()
            || self.bound_target.is_none()
            || !*copy_can_repeat
            || !unit.alive()
            || !unit.spec.actions.still_binds(slot, definition)
        {
            return Ok(());
        }
        *copy_can_repeat = false;
        self.enqueue_enemy_skill(actor, slot, TargetPolicy::ExtraSkillFromCopy)
    }

    fn enqueue_enemy_skill(
        &mut self,
        actor: UnitId,
        index: ActionId,
        target_policy: TargetPolicy,
    ) -> Result<(), String> {
        let Some(primary) = self.bound_target else {
            return Ok(());
        };
        if self.units[primary].ally == self.units[actor].ally {
            return Err("extra_skill requires an opposing primary target".into());
        }
        self.enqueue(Pending {
            target_policy,
            ..Pending::for_action(actor, RequestKind::ExtraSkill, index, Some(primary))
        })
    }

    /// 开战监听和传统召唤物都以主人为 actor，出队时由主人施放。
    /// 全队增益和覆盖不可选队员的全队光环都无需绑定主目标。
    pub(super) fn request_area_skill(&mut self, actor: UnitId, id: &str) -> Result<(), String> {
        if !self.units[actor].alive() {
            return Ok(());
        }
        if let Some(active) = self.current_action {
            if active.mode.is_extra_skill() {
                return Ok(());
            }
            // 紧急触发的召唤物效果也可能由主人以追击执行。
            if active.actor != actor {
                return Err("area skill requires the caster's own action".into());
            }
        }
        let actions = self.action_table(actor);
        let invalid = || format!("expected a unique unbound area skill {id:?}");
        let index = match *actions.named(id) {
            [] => return Err(format!("unknown area skill {id:?}")),
            [index] if !id.is_empty() => index,
            _ => return Err(invalid()),
        };
        let skill = actions.get(index);
        if skill.kind != ActionKind::Skill
            || skill.energy_cost != 0.
            || self.targets_allies(actor, index)
            || self.selection(actor, index).targets.primary
            || !(self.selection(actor, index).targets.area
                || skill.effects.iter().any(|effect| {
                    matches!(
                        effect.semantics().added_modifier_target(),
                        Some(Target::AllAllies | Target::TeamAuraRecipients)
                    )
                }))
        {
            return Err(invalid());
        }
        let request = Pending::for_action(actor, RequestKind::ExtraSkill, index, None);
        self.enqueue(request)
    }

    pub(super) fn request_unique_follow_up(
        &mut self,
        actor: UnitId,
        id: &str,
    ) -> Result<(), String> {
        if self.current_summon.is_some() {
            return Err("traditional summons cannot request a unit's follow-up".into());
        }
        let index = Self::follow_up_index(self.action_table(actor), actor, id, "follow-up")?;
        if self.pending.has_follow_up(actor, index) {
            return Ok(());
        }
        self.enqueue_follow_up(actor, index)
    }

    /// 攻击追击继承实际命中的主目标，响应追击按配置优先攻击事件来源。
    /// 唯一追击在排队期间去重。目标有效性与随机补选留到执行前检查。
    pub(super) fn request_targeted_follow_up(
        &mut self,
        actor: UnitId,
        id: &str,
        trigger: &Effect,
    ) -> Result<(), String> {
        use Effect::*;
        let (label, unique) = match trigger {
            RequestReactiveFollowUp { .. } => ("request_reactive_follow_up", true),
            _ => {
                let own = matches!(trigger, RequestFollowUpOnOwnAttack { .. });
                if own != (self.attack.owner == Some(actor))
                    || !self.finished_attack_hit_enemy(actor)
                {
                    return Ok(());
                }
                if self.current_summon.is_some() {
                    return Err("traditional summons cannot request a unit's follow-up".into());
                }
                (
                    "request_follow_up_on_ally_attack",
                    matches!(trigger, RequestUniqueFollowUp { .. }),
                )
            }
        };
        let index = self.unique_enemy_action(actor, id, ActionKind::FollowUp, label)?;
        if unique && self.pending.has_follow_up(actor, index) {
            return Ok(());
        }
        let primary = match trigger {
            RequestReactiveFollowUp { prefer_source, .. } => self
                .event
                .source
                .and_then(Source::unit)
                .filter(|_| *prefer_source),
            // 分组继承最后命中的主目标，完整攻击继承已命中的起始主目标。
            _ => self.attack.hit_primary().filter(|&i| {
                self.attack.depth == 0
                    && self.units[i].ally != self.units[actor].ally
                    && self.current_action.is_some_and(|active| {
                        self.attack.owner == Some(active.actor) || self.attack.linked
                    })
            }),
        };
        self.enqueue(Pending {
            target_policy: TargetPolicy::EnemyOrRandom,
            ..Pending::for_action(actor, RequestKind::FollowUp, index, primary)
        })
    }

    /// 只认当前前台受击事件的攻击者。攻击者是否仍可选留到出队时判断。
    pub(super) fn request_counter_on_ally_attacked(
        &mut self,
        actor: UnitId,
        row: BattleRow,
        id: &str,
        on_invalid: CounterFallback,
    ) -> Result<bool, String> {
        let (
            Some(Reaction::FrontAttacked),
            Some(Source::Unit(attacker)),
            EventResult::Attack(attack),
        ) = (&self.reaction, self.event.source, self.event.change)
        else {
            return Ok(false);
        };
        // 同一监听器内部开启的独立攻击保留事件上下文，但已切换到自己的攻击帧。
        if self
            .attack
            .snapshot
            .is_none_or(|current| current.id != attack.id)
            || self.current_summon.is_some()
            || !self.roster_on_row(actor, row)
        {
            return Ok(false);
        }
        let request = match row {
            BattleRow::Front => "request_front_counter_on_ally_attacked",
            BattleRow::Back => "request_counter_on_ally_attacked",
        };
        let index = self.unique_enemy_action(actor, id, ActionKind::FollowUp, request)?;
        self.enqueue_if_new(
            Pending {
                target_policy: TargetPolicy::AllyCounter {
                    attack: attack.id,
                    on_invalid,
                },
                ..Pending::for_action(actor, RequestKind::FollowUp, index, Some(attacker))
            },
            None,
        )
    }

    fn unique_enemy_action(
        &self,
        actor: UnitId,
        id: &str,
        kind: ActionKind,
        request: &str,
    ) -> Result<ActionId, String> {
        let label = match kind {
            ActionKind::Skill => "skill",
            ActionKind::FollowUp => "follow-up",
            _ => unreachable!("expected a skill or follow-up"),
        };
        let actions = self.action_table(actor);
        match *actions.named(id) {
            [] => Err(format!("unknown {request} action {id:?}")),
            [index]
                if !id.is_empty()
                    && actions.get(index).kind == kind
                    && !self.targets_allies(actor, index)
                    && self.selection(actor, index).targets.primary =>
            {
                Ok(index)
            }
            _ => Err(format!(
                "{request} requires a unique enemy-targeted {label} {id:?}"
            )),
        }
    }

    /// 只允许施放者自己的效果树调用。监听器与嵌套搭档不能借用外层施放者。
    pub(super) fn linked_attacker(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        memosprite: UnitId,
        effects: &[Effect],
    ) -> Result<Option<UnitId>, String> {
        if self.event_depth != 0
            || self.current_summon.is_some()
            || self.action_caster() != Some(actor)
        {
            return Err("linked_attack_instance requires the caster's own action".into());
        }
        let partner = self.linked_partner(actor, memosprite, "linked attack")?;
        let Some(executor) = partner.active.filter(|&i| self.can_act(i)) else {
            return Ok(None);
        };
        // 搭档能出手后才为确定的首击选敌。条件和概率分支留到执行时绑定。
        if self.controlled_opening.pending()
            && effects
                .first()
                .is_some_and(|e| e.semantics().uses_primary_now())
        {
            self.bind_controlled_primary(actor, action)?;
        }
        let can_target = match self.bound_target {
            Some(target) => self.active_targets(executor).attack_target(target),
            None => self.controlled_opening.pending(),
        };
        if !can_target && ActionTargets::analyze(effects).enemy.primary {
            return Ok(None);
        }
        Ok(Some(executor))
    }

    /// 按模板核对关系和动作，再将请求绑定到当前在场的执行者实例。
    pub(super) fn request_linked_follow_up(
        &mut self,
        actor: UnitId,
        memosprite: UnitId,
        action: &str,
    ) -> Result<(), String> {
        let partner = self.linked_partner(actor, memosprite, "linked follow-up")?;
        if self.current_summon.is_some() {
            return Err("traditional summons cannot request linked follow-ups".into());
        }
        // 搭档缺席时仍按模板报告无效的追击配置。
        let table = self.action_table(partner.active.unwrap_or(partner.template));
        let index = Self::follow_up_index(table, partner.template, action, "linked follow-up")?;
        if let Some(executor) = partner.active {
            self.enqueue_follow_up(executor, index)?;
        }
        Ok(())
    }

    /// 将追击声明绑定到执行者当前动作表。通过请求条件检查后，用 `enqueue_follow_up` 传递 `ActionId`。
    pub(super) fn follow_up_index(
        actions: &ActionTable<'_>,
        owner: UnitId,
        action: &str,
        label: &str,
    ) -> Result<ActionId, String> {
        Self::request_action_index(actions, owner, action, ActionKind::FollowUp, label)
    }

    /// 持续监听和即时请求共用同一动作下标，名称重复或类型不符时拒绝绑定。
    /// 已绑定的请求保留执行者和 `ActionId`。接收者改变时，用接收者的动作表重新解析声明。
    pub(super) fn request_action_index(
        actions: &ActionTable<'_>,
        owner: UnitId,
        action: &str,
        kind: ActionKind,
        label: &str,
    ) -> Result<ActionId, String> {
        match *actions.named(action) {
            [] => Err(format!("unknown {label} {owner:?}/{action:?}")),
            [index] if !action.is_empty() && actions.get(index).kind == kind => Ok(index),
            _ => Err(format!("expected a unique {label} {owner:?}/{action:?}")),
        }
    }

    pub(super) fn enqueue_follow_up(
        &mut self,
        executor: UnitId,
        index: ActionId,
    ) -> Result<(), String> {
        let request = Pending::for_action(executor, RequestKind::FollowUp, index, None);
        self.enqueue(request)
    }

    /// 将退场追击声明解析为本动作表内的 `ActionId`，待执行请求保留该编号。
    pub(super) fn death_rattle_action_index(
        actions: &ActionTable<'_>,
        id: &str,
    ) -> Result<ActionId, String> {
        match *actions.named(id) {
            [] => Err(format!("unknown death rattle follow-up {id:?}")),
            [index] if actions.get(index).resource_free_as(ActionKind::FollowUp) => Ok(index),
            [_] => Err(format!(
                "death rattle action {id:?} must be a resource-free follow-up"
            )),
            _ => Err(format!("ambiguous death rattle action {id:?}")),
        }
    }

    /// Register a resource-free reaction for a permanently defeated unit.
    pub(super) fn enqueue_death_rattle(
        &mut self,
        owner: UnitId,
        source: Option<UnitId>,
        requested_action: &str,
    ) -> Result<(), String> {
        let action = Self::death_rattle_action_index(self.action_table(owner), requested_action)?;
        if source.is_some_and(|i| !self.is_primary_enemy(owner, i)) {
            trace!(
                self,
                "death_rattle_target_invalid",
                owner,
                source,
                requested_action
            );
            return Ok(());
        }
        if self
            .death_rattles
            .iter()
            .any(|pending| pending.owner == owner && pending.action == action)
        {
            return Ok(());
        }
        self.check_pending_capacity()?;
        trace!(self, "death_rattle_queued", owner, source, requested_action);
        self.death_rattles.push_back(PendingDeathRattle {
            owner,
            action,
            source,
        });
        Ok(())
    }

    pub(super) fn basic_enhancement(&self, actor: UnitId) -> Option<[ActionId; 2]> {
        self.action_table(actor).choices.enhancement
    }

    pub(super) fn turn_choice(&self, user: Option<UnitId>, op: BoundOperation) -> TurnChoice {
        let choices = &self.action_table(op.actor).choices;
        match choices.enhancement.filter(|_| user == Some(op.actor)) {
            Some([next, _]) if op.action == next => TurnChoice::Enhance,
            Some([_, cancel]) if op.action == cancel => TurnChoice::Cancel,
            _ if choices.assist == Some(op.action) => TurnChoice::Assist,
            _ => TurnChoice::Cast,
        }
    }

    fn turn_tier(&self, point: DecisionPoint) -> u8 {
        if point == DecisionPoint::ExtraTurn {
            self.extra_tier
        } else {
            self.normal_tier
        }
    }

    fn selectable_actions(
        &self,
        actor: UnitId,
    ) -> impl Iterator<Item = (ActionId, &'a Action)> + '_ {
        let actions = self.action_table(actor);
        actions
            .entries()
            .filter(move |(id, _)| !actions.choices.selections[id.0].request_only)
    }

    pub(super) fn turn_actions(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        self.turn_candidates(actor, point, false)
    }

    /// 强化按钮和自动选招共用下一档能直接施放的普攻。
    pub(super) fn turn_candidates(
        &self,
        actor: UnitId,
        point: DecisionPoint,
        automatic: bool,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        let rule = self.basic_enhancement(actor);
        let tier = self.turn_tier(point);
        let can_enhance = move || {
            !self.units[actor].modifiers.restricted(Permission::Skill)
                && self.selectable_actions(actor).any(|(action, a)| {
                    a.kind == ActionKind::Basic
                        && Some(a.sp_cost) == tier.checked_add(1)
                        && self.affordable(actor, action, CastMode::Normal)
                        && (!automatic
                            || self
                                .automatic_choice(Some(actor), &BoundOperation { actor, action }))
                })
        };
        let own = self
            .selectable_actions(actor)
            .filter_map(move |(action, a)| {
                let op = BoundOperation { actor, action };
                let legal = match self.turn_choice(Some(actor), op) {
                    TurnChoice::Enhance => can_enhance(),
                    TurnChoice::Cancel => tier > 0,
                    TurnChoice::Assist => false,
                    TurnChoice::Cast => {
                        a.kind.is_turn_action()
                            && (rule.is_none() || a.kind != ActionKind::Basic || a.sp_cost == tier)
                            && self.affordable(actor, action, CastMode::Normal)
                    }
                };
                legal.then_some(op)
            });
        let assist = self.assist_operations(actor, tier).filter(move |&op| {
            self.turn_choice(Some(actor), op) == TurnChoice::Assist
                && !self.selection(op.actor, op.action).request_only
        });
        assist.chain(own)
    }

    /// 内部绑定操作转为公开操作位置。
    pub(super) fn public_operation(&self, op: BoundOperation) -> Operation {
        Operation {
            actor: self.observed_actor_index(op.actor),
            action: op.action.0,
        }
    }

    /// 已校验的公开操作还原为内部实例身份。
    pub(super) fn bound_operation(&self, op: Operation) -> BoundOperation {
        BoundOperation {
            actor: self.runtime_actor_index(op.actor),
            action: ActionId(op.action),
        }
    }

    /// 回合操作在前，就绪终结技在后。内置策略和外部调用方都从这里取候选。
    pub(super) fn legal_operations(
        &self,
        point: DecisionPoint,
        actor: Option<UnitId>,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        let turns = actor
            .into_iter()
            .flat_map(move |i| self.turn_actions(i, point));
        let ultimates = (point != DecisionPoint::ExtraTurn)
            .then(|| self.legal_ultimates(self.selection_permission()));
        turns.chain(ultimates.into_iter().flatten())
    }

    /// 先按面板筛选，再分配自动和手动操作权。放弃插入后重查自动项也沿用此顺序。
    fn legal_ultimates(
        &self,
        permission: InputPermission,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        self.field.ultimates().iter().filter_map(move |op| {
            let actor = op.actor;
            (permission.allows_registration(self.rule_id(actor))
                && self.affordable(actor, op.action, CastMode::Normal)
                && self.can_act(actor)
                && !self.pending.has_ultimate(actor))
            .then_some(BoundOperation {
                actor,
                action: op.action,
            })
        })
    }

    pub(super) fn player_control(&self) -> bool {
        self.player_control
    }

    pub(super) fn is_automatic_actor(&self, actor: UnitId) -> bool {
        (self.player_control() && !self.units[actor].ally)
            || self
                .rules()
                .automatic_allies
                .contains(&self.owner_id(actor))
    }

    /// 助战的操作权归当前回合的队员，即使登记者由系统控制也能手选。
    pub(super) fn is_forced_operation(&self, op: &BoundOperation) -> bool {
        self.action_table(op.actor).choices.assist != Some(op.action)
            && self.is_automatic_actor(op.actor)
    }

    /// 同一槽位的动作可以在转阶段时更换。放弃记录绑定到原动作定义。
    pub(super) fn insert_definition(&self, op: &Operation) -> (UnitId, &'a Action) {
        let actor = self.runtime_actor_index(op.actor);
        (actor, self.action_table(actor).get(ActionId(op.action)))
    }

    fn declined_insert(&self, op: BoundOperation, declined: &[(UnitId, &Action)]) -> bool {
        declined.iter().any(|&(actor, action)| {
            actor == op.actor && self.action_table(actor).still_binds(op.action, action)
        })
    }

    /// 续选和到期回合只为可实际选择的终结技保留插入窗口。
    pub(super) fn has_insert_choice(
        &self,
        automatic: bool,
        declined: &[(UnitId, &Action)],
    ) -> bool {
        self.legal_ultimates(self.selection_permission()).any(|op| {
            !self.declined_insert(op, declined)
                && ((!automatic && !self.is_forced_operation(&op))
                    || self.automatic_choice(None, &op))
        })
    }

    /// 插入窗口仅队首的自动终结技可抢先执行。其余自动项留到手动放弃后重查。
    pub(super) fn prepare_manual_operations(
        &self,
        point: DecisionPoint,
        actor: Option<UnitId>,
        declined: &[(UnitId, &Action)],
        buffers: &mut DecisionBuffers,
    ) -> ManualWindow {
        let legal = &mut buffers.legal;
        legal.clear();
        let operations = self
            .legal_operations(point, actor)
            .filter(|op| point != DecisionPoint::Insert || !self.declined_insert(*op, declined));
        let mut skipped = false;
        let automatic = self.player_control() || !self.rules().automatic_allies.is_empty();
        for op in operations {
            if !automatic || !self.is_forced_operation(&op) {
                legal.push(self.public_operation(op));
            } else if !self.automatic_choice(actor, &op) {
                skipped = true;
            } else if point != DecisionPoint::Insert || legal.is_empty() {
                return ManualWindow::Forced(op);
            }
        }
        if point == DecisionPoint::ExtraTurn && self.player_control() && !legal.is_empty() {
            legal.extend(self.player_ultimates(self.selection_permission()));
        }
        // 通用会话保留空插入观测，玩家会话直接越过只能放弃的窗口。
        if legal.is_empty() && (self.player_control() || skipped || point != DecisionPoint::Insert)
        {
            ManualWindow::Pass
        } else {
            ManualWindow::Await
        }
    }

    /// 回合内准备动作生效后，后续选招沿用它的面板限制，直到本次行动完成。
    pub(super) fn preparation_permission(&self, actor: UnitId) -> InputPermission {
        let uses = self
            .extra_turns
            .last()
            .map_or(&self.natural_preparations, |turn| &turn.preparations);
        uses.last().map_or(InputPermission::Open, |(action, _)| {
            self.action_permission(actor, action)
        })
    }

    /// 无动作槽的施放和已使用的准备招式按当前持有人的规则编号查权限。
    pub(super) fn action_permission(&self, actor: UnitId, action: &Action) -> InputPermission {
        self.rules().input_permission(self.rule_id(actor), action)
    }

    /// 额外回合开始后使用本层面板。自然回合从准备结算到恢复选招之间，由续选记录保留面板。
    pub(super) fn selection_permission(&self) -> InputPermission {
        if !self.player_control() || self.closing_extra_turn.is_some() {
            return InputPermission::Open;
        }
        let owner = match (
            self.extra_turns.last(),
            self.continuations.last(),
            self.turn,
        ) {
            (Some(turn), _, _) => turn.owner,
            (_, Some(&(_, actor, ..)), _) => actor,
            (_, _, Some(state::NaturalTurn::Selecting(axis))) => self.axes[axis].unit(),
            _ => return InputPermission::Open,
        };
        self.preparation_permission(owner)
    }

    pub(super) fn player_ultimates(
        &self,
        permission: InputPermission,
    ) -> impl Iterator<Item = Operation> + '_ {
        self.legal_ultimates(permission)
            .filter(|op| !self.is_forced_operation(op))
            .map(|op| self.public_operation(op))
    }

    pub(super) fn forced_insert(&self) -> Option<BoundOperation> {
        if !self.player_control() && self.rules().automatic_allies.is_empty() {
            return None;
        }
        self.legal_ultimates(self.selection_permission())
            .find(|op| self.is_forced_operation(op) && self.automatic_choice(None, op))
    }

    /// 普通窗口沿用刚筛出的手动列表。分段操作独占窗口，按当前段生成选项。
    pub(super) fn prepare_options(
        &self,
        point: DecisionPoint,
        legal: &mut Vec<Operation>,
    ) -> Result<DecisionPoint, String> {
        if let Some(segment) = self.segment {
            debug_assert_eq!(point, DecisionPoint::SegmentTarget);
            legal.clear();
            let actor = segment.actor;
            let mut push = |action: ActionId| {
                legal.push(self.public_operation(BoundOperation { actor, action }))
            };
            let table = self.action_table(actor);
            if let Some(rule) = table.combo(segment.action) {
                push(rule.broken);
                push(rule.intact);
            } else if let Some(rule) = table.breath_sequence(segment.action) {
                push(self.breath_skill(actor, rule));
                if self.can_end_breath(actor, rule) {
                    push(rule.claw);
                }
            } else if let Some(rule) = table.charge_sequence(segment.action) {
                push(rule.charge);
                if self.sequence_value(actor, rule.config.resource)? > 0. {
                    push(rule.release);
                }
            } else {
                push(segment.action);
            }
        }
        // 回合操作排在终结技之前。只剩终结技时允许手动放弃插入。
        if point == DecisionPoint::NormalTurn
            && legal
                .first()
                .is_some_and(|op| self.insert_definition(op).1.kind == ActionKind::Ultimate)
        {
            Ok(DecisionPoint::Insert)
        } else {
            Ok(point)
        }
    }

    /// 执行一个完整动作，依次处理绑定、付费、效果、收益与结束事件。
    pub(super) fn act(
        &mut self,
        actor: UnitId,
        index: ActionId,
        mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<(), String> {
        self.cast_slot(actor, index, mode, primary_target)
            .map(|_| ())
    }

    /// 执行技能槽中的完整动作，向预选请求返回首次施放的结果。
    pub(super) fn cast_slot(
        &mut self,
        actor: UnitId,
        index: ActionId,
        mut mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<CastStart, String> {
        let skill = self.action_table(actor).get(index);
        if matches!(mode, CastMode::ExtraSkill { .. }) {
            if let Some(rule) = self.assist_rule(actor, index) {
                self.pay_assist(actor, actor, skill, rule, mode)?;
                mode = CastMode::PrepaidExtraSkill;
            }
        }
        self.begin_elation_borrow(actor, mode, skill.kind)?;
        let result =
            self.try_execute_action(actor, skill, CastSource::Slot(index), mode, primary_target);
        self.end_elation_borrow(actor);
        result
    }

    /// 召唤轴可随变身换主人。登记和实际执行都从轴上读取当前主人和招式。
    pub(super) fn summon_action(&self, i: SummonId) -> (UnitId, &'a Action) {
        let summon = &self.summons[i.0];
        (self.axes[summon.axis].unit(), summon.action)
    }

    pub(super) fn act_summon(&mut self, i: SummonId) -> Result<(), String> {
        let (owner, action) = self.summon_action(i);
        if self.units[owner]
            .modifiers
            .delta(Property::SummonRequiresUncontrolledOwner)?
            > 0.
            && !self.can_rescue(owner)
        {
            return Ok(());
        }
        self.execute_action(owner, action, CastSource::Summon(i), CastMode::Normal, None)
    }

    /// 召唤物和强制动作没有待清理的预选请求。
    fn execute_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        source: CastSource,
        mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<(), String> {
        self.try_execute_action(actor, action, source, mode, primary_target)
            .map(|_| ())
    }

    fn try_execute_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        source: CastSource,
        mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<CastStart, String> {
        let start = self.try_begin_action(actor, action, source, mode, primary_target)?;
        if !matches!(start, CastStart::Started) {
            return Ok(start);
        }
        match mode {
            CastMode::Controlled(_) if primary_target == Some(actor) => {}
            CastMode::Controlled(owner) => self.apply_controlled_attack(actor, owner, action)?,
            _ => self.apply_attack_effects(actor, (&action.id).into(), &action.effects)?,
        }
        self.finish_action(actor, action, source.summon())?;
        Ok(start)
    }

    /// 回合选招先处理准备输入，完整施放沿用分段和连续选招入口。
    pub(super) fn act_turn(
        &mut self,
        actor: UnitId,
        id: ActionId,
        mode: CastMode,
        primary: Option<UnitId>,
    ) -> Result<(), String> {
        let Some(preparation) = self.selection(actor, id).preparation else {
            return self.cast_turn(actor, id, mode, primary).map(|_| ());
        };
        if !matches!(mode, CastMode::Normal | CastMode::ExtraTurn(None))
            || !self.affordable(actor, id, mode)
        {
            return Err("skill preparation requires an available turn choice".into());
        }
        self.preparing = Some(actor);
        let result = self.prepare_skill(actor, id, mode, primary, preparation);
        self.preparing = None;
        result?;
        self.continue_turn = true;
        self.settle_enemy_phases()
    }

    /// 按本次输入的目标付费并执行效果，原回合继续持有选招权。
    fn prepare_skill(
        &mut self,
        actor: UnitId,
        id: ActionId,
        mode: CastMode,
        primary: Option<UnitId>,
        preparation: action::Preparation,
    ) -> Result<(), String> {
        let action = self.action_table(actor).get(id);
        let selection = self.selection(actor, id);
        let target = if preparation.needs_enemy || selection.profile.friendly_primary {
            let selected = self.action_targets(actor, id).forced_primary().or(primary);
            self.bind_primary(actor, id, selected)?
        } else {
            None
        };
        self.record_resolution(Some(actor), &action.id)?;
        let uses = self
            .extra_turns
            .last_mut()
            .map_or(&mut self.natural_preparations, |turn| {
                &mut turn.preparations
            });
        // 次数上限按动作独立计，面板沿用最近一次准备输入的权限。
        let used = uses
            .iter()
            .position(|(skill, _)| std::ptr::eq(*skill, action))
            .map_or(0, |index| uses.swap_remove(index).1);
        uses.push((action, used + 1));
        self.with_bound_target(target, |state| {
            let paid = state.pay(actor, action, mode)?;
            let spent = if preparation.count_free_sp {
                action.sp_cost
            } else {
                paid
            };
            trace!(
                state,
                "prepare_skill",
                actor,
                target,
                action.id.as_str(),
                f64::from(paid)
            );
            state.notify_payment(actor, action, paid, spent, true)?;
            state.apply_effects(actor, (&action.id).into(), &action.effects[1..])
        })
    }

    /// 现场选招和预选回合共用第一段绑定与后续选敌。预选已付款的动作沿用原支付记录。
    pub(super) fn cast_turn(
        &mut self,
        actor: UnitId,
        action: ActionId,
        mode: CastMode,
        primary: Option<UnitId>,
    ) -> Result<CastStart, String> {
        let table = self.action_table(actor);
        let skill = table.get(action);
        let breath = table.breath_sequence(action);
        if breath.is_none() && next_turn_selection(&skill.effects).is_none() {
            return self.cast_slot(actor, action, mode, primary);
        }
        let point = if matches!(mode, CastMode::ExtraTurn(_)) {
            DecisionPoint::ExtraTurn
        } else {
            DecisionPoint::NormalTurn
        };
        let start = self.try_begin_action(actor, skill, CastSource::Slot(action), mode, primary)?;
        if !matches!(start, CastStart::Started) {
            return Ok(start);
        }
        let segment = Segment {
            actor,
            action,
            offset: 0,
            index: if breath.is_some() { 1 } else { 2 },
            turn: Some(point),
        };
        if let Some(rule) = breath {
            self.advance_breath(segment, rule, Some(action))?;
        } else {
            self.advance_segments(segment, 0)?;
        }
        Ok(start)
    }

    pub(super) fn choosing_party_member(&self) -> bool {
        self.segment.is_some_and(|s| {
            if s.turn.is_none() {
                return false;
            }
            let skill = self.action_table(s.actor).get(s.action);
            matches!(
                skill.effects.get(s.offset),
                Some(Effect::ChoosePartyMember { .. })
            )
        })
    }

    pub(super) fn resume_segment(&mut self, target: Option<UnitId>) -> Result<(), String> {
        let mut segment = self.segment.take().ok_or("missing target segment")?;
        let actor = segment.actor;
        let offset = segment.offset;
        let skill = self.action_table(actor).get(segment.action);
        // 决策阶段只展示候选。提交后才进入选人节点，手动绑定与自动选择共用一次起止。
        self.script_step(
            actor,
            (&skill.id).into(),
            &skill.effects[offset],
            false,
            |state| state.apply_segment_choice(segment, skill, target),
        )?;
        segment.index += 1;
        self.advance_segments(segment, offset + 1)
    }

    fn apply_segment_choice(
        &mut self,
        segment: Segment,
        skill: &Action,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let actor = segment.actor;
        let offset = segment.offset;
        let action = segment.action;
        let origin = (&skill.id).into();
        // 点名通过校验后，开始响应仍可能使目标退场或不可选。
        // 后续主目标在读取时复查，直接选人的子任务要在进入前复查。
        if let Some(i) = target {
            let available = match skill.effects[offset] {
                Effect::ChoosePartyMember { .. } => self.has_party_choice(actor, Some(i)),
                Effect::WithScoredEnemy { .. } => self.is_primary_enemy(actor, i),
                _ => true,
            };
            if !available {
                return Ok(());
            }
        }
        match (segment.turn, &skill.effects[offset], target) {
            (None, Effect::WithScoredEnemy { key, effects, .. }, target) => {
                let selected = match target {
                    Some(i) => Some(i),
                    None => self.scored_enemy(actor, origin, key, true)?,
                };
                if let Some(i) = selected {
                    self.apply_to_context_target(actor, origin, i, 1, effects)?;
                }
            }
            (None, ..) => return Err("invalid target segment".into()),
            (_, Effect::ChoosePartyMember { effects }, Some(i)) => {
                self.apply_to_context_target(actor, origin, i, 1, effects)?;
            }
            (_, _, Some(i)) => self.bound_target = Some(i),
            (_, effect, None) => {
                let mode = self
                    .selection(actor, action)
                    .automatic
                    .and_then(|r| r.segment_target);
                if let (Effect::SelectNextEnemy { .. }, Some(mode)) = (effect, mode) {
                    self.bound_target =
                        self.select_primary(actor, action, PrimaryBinding::Segment(mode))?;
                } else {
                    // 选人节点已在恢复分段时进入，直接执行默认选择。
                    self.apply_effect_inner(actor, origin, effect)?;
                }
            }
        }
        Ok(())
    }

    fn has_party_choice(&self, actor: UnitId, selected: Option<UnitId>) -> bool {
        self.active_targets(actor)
            .candidates(true)
            .any(|i| selected.is_none_or(|id| id == i) && self.is_participating_character(i))
    }

    fn advance_segments(&mut self, mut segment: Segment, mut from: usize) -> Result<(), String> {
        let actor = segment.actor;
        let skill = self.action_table(actor).get(segment.action);
        let turn = segment.turn.is_some();
        let can_select_enemy = |state: &Self| {
            state
                .active_targets(actor)
                .enemy_candidates(true)
                .next()
                .is_some()
        };
        loop {
            let offset = if turn {
                next_turn_selection(&skill.effects[from..]).map(|n| from + n)
            } else if from == 0 {
                // 终结技在开始施放前已确定首个选敌点。
                Some(segment.offset)
            } else {
                skill.next_target_segment(from)
            };
            let Some(offset) = offset else { break };
            let (prefix, following) = skill.effects[from..].split_at(offset - from);
            self.apply_attack_chunk(actor, (&skill.id).into(), prefix, following)?;
            let available = if turn {
                // 选人点即使因无人可选而跳过，也已离开受控首段。
                self.controlled_opening = state::ControlledOpening::Closed;
                let available = if let Effect::SelectNextEnemy { target } = skill.effects[offset] {
                    TargetPlan::enemy(target, true)?;
                    can_select_enemy(self)
                } else {
                    self.has_party_choice(actor, None)
                };
                if !self.units[actor].alive() {
                    from = offset;
                    break;
                }
                available
            } else {
                self.units[actor].alive() && can_select_enemy(self)
            };
            if available {
                segment.offset = offset;
                self.segment = Some(segment);
                return Ok(());
            }
            // 只跳过当前选择。后续效果可能解除禁选或让其他目标入场。
            if turn && matches!(skill.effects[offset], Effect::SelectNextEnemy { .. }) {
                self.bound_target = None;
            }
            // 无人可选时跳过该段，仍执行后续清理和动作结束事件。
            from = offset + 1;
            segment.index += 1;
        }
        self.apply_attack_effects(actor, (&skill.id).into(), &skill.effects[from..])?;
        self.finish_action(actor, skill, None)
    }

    /// 登记一个复制请求。离开当前动作的复制窗口后调用会返回错误。
    pub(super) fn request_action_copy(&mut self) -> Result<(), String> {
        let (Some(Reaction::BeforeActionCopy), Some(active)) =
            (&self.reaction, &mut self.current_action)
        else {
            return Err("copy_action requires before_action_copy".into());
        };
        active.copy = CopyState::Requested;
        Ok(())
    }

    /// 预选回合和施放入口共用复制资格，避免在副本之前消费原动作费用。
    pub(super) fn can_copy_action(&self, actor: UnitId, id: ActionId, mode: CastMode) -> bool {
        self.listeners.observes(BattleEvent::BeforeActionCopy)
            && matches!(
                mode,
                CastMode::Normal
                    | CastMode::Prepaid(_)
                    | CastMode::ExtraTurn(_)
                    | CastMode::ExtraSkill { .. }
            )
            && self.selection(actor, id).targets.cast
            && !self.targets_allies(actor, id)
            && !self.is_opening_event(actor)
            && !self.mutual_controlled(actor)
            && self.assist_rule(actor, id).is_none()
            && self.action_targets(actor, id).opponents().next().is_some()
    }

    fn revalidate_enemy_cast(
        &mut self,
        active: &ActiveAction<'a>,
        id: ActionId,
        locked: Option<UnitId>,
    ) -> Result<bool, String> {
        let actor = active.actor;
        let action = active.definition;
        self.bound_target = None;
        self.current_action = None;
        if !self.can_act(actor)
            || !self.action_table(actor).still_binds(id, action)
            || self.action_targets(actor, id).opponents().next().is_none()
            || !self.affordable(actor, id, active.payment_mode())
        {
            return Ok(false);
        }
        // 当前动作决定默认选敌、效果目标和随机重选所在的阵列。
        self.current_action = Some(*active);
        let Some(target) = locked else {
            return Ok(true);
        };
        self.bound_target = self.select_primary(
            actor,
            id,
            PrimaryBinding::Recast {
                locked: target,
                mode: active.mode,
            },
        )?;
        if self.bound_target.is_none() {
            self.current_action = None;
        }
        Ok(self.bound_target.is_some())
    }

    /// 分段终结技只在原动作开始后进入选段流程。
    fn begin_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        source: CastSource,
        mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<bool, String> {
        Ok(matches!(
            self.try_begin_action(actor, action, source, mode, primary_target)?,
            CastStart::Started
        ))
    }

    fn try_begin_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        source: CastSource,
        mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<CastStart, String> {
        let table = self.action_table(actor);
        let choices = &table.choices;
        let slot = source.slot();
        if slot.is_some_and(|id| choices.selections[id.0].preparation.is_some()) {
            return Err("skill preparation cannot be cast".into());
        }
        if action.kind == ActionKind::FollowUp
            && (choices
                .combo
                .is_some_and(|r| slot == Some(r.broken) || slot == Some(r.intact))
                || choices
                    .charge
                    .is_some_and(|r| slot == Some(r.charge) || slot == Some(r.release)))
        {
            return Err("sequence choices require an active ultimate".into());
        }
        if (action.kind == ActionKind::Elation) != (mode == CastMode::Moment)
            || (mode == CastMode::Moment
                && self.independents.moment_damage.is_none()
                && self.independents.active_elation.is_none()
                && !self
                    .rules()
                    .elation_skills
                    .contains_key(&self.rule_id(actor)))
        {
            return Err("elation skill requires the independent moment axis".into());
        }
        // 普通选招已通过当前合法列表；排队请求在实际入口重新检查资源。
        // 群体额外战技没有主目标，跳过默认选敌。
        let defer_primary = mode == CastMode::UntargetedDeathRattle
            || self.controlled_opening.pending()
            || action.next_target_segment(0).is_some()
            || slot.is_some_and(|id| table.charge_sequence(id).is_some());
        let primary_target = if defer_primary {
            None
        } else if !matches!(mode, CastMode::Controlled(_)) {
            slot.and_then(|id| self.action_targets(actor, id).forced_primary())
                .or(primary_target)
        } else {
            primary_target
        };
        let assist = slot.is_some_and(|id| choices.assist == Some(id));
        let (profile, event_name) = self.resolve_profile(actor, action, source);
        let active = ActiveAction {
            spent_sp: false,
            copy: CopyState::Original,
            actor,
            source,
            profile,
            event_name,
            kind: action.kind,
            mode,
            definition: action,
        };
        self.current_action = (!self.is_opening_event(actor)).then_some(active);
        self.bound_target = if defer_primary
            || (mode.is_extra_skill() && primary_target.is_none())
            || (assist
                && !slot.is_some_and(|id| {
                    self.targets_allies(actor, id) || self.selection(actor, id).targets.primary
                })) {
            None
        } else if assist && primary_target.is_some() {
            // 交权时已核验。数值表达式仍可读取原对象，具体效果按当前可选性筛选受益者。
            primary_target
        } else if let Some(id) = slot {
            self.bind_primary(actor, id, primary_target)?
        } else if let Some((_, rule)) = source
            .summon()
            .and_then(|id| self.summons[id.0].designation)
            .filter(|(owner, _)| *owner == self.rule_id(actor))
        {
            self.designated_primary(actor, rule)?
        } else if profile.friendly_primary {
            primary_target.or_else(|| self.lowest_hp_target(actor, self.units[actor].ally))
        } else {
            primary_target
                .or_else(|| self.companion_target(actor, action))
                .or_else(|| self.lowest_hp_target(actor, !self.units[actor].ally))
        };
        let mut trace_target = primary_target;
        if let Some(id) = slot.filter(|&id| {
            self.can_copy_action(actor, id, mode)
                && self
                    .bound_target
                    .is_none_or(|i| self.is_primary_enemy(actor, i))
        }) {
            let mut locked = self.bound_target;
            let result = self.dispatch(
                BattleEvent::BeforeActionCopy,
                Some(actor),
                Some((&action.id).into()),
            );
            let window = self.current_action.take();
            result?;
            if !self.can_start_action() {
                self.bound_target = None;
                return Ok(CastStart::OutOfBudget);
            }
            // 首次施放前复查资格。副本已出手时，原动作失效只跳过原动作。
            let first = if window.is_some_and(|a| a.copy == CopyState::Requested) {
                ActiveAction {
                    copy: CopyState::Copied,
                    ..active
                }
            } else {
                active
            };
            if !self.revalidate_enemy_cast(&first, id, locked)? {
                return Ok(CastStart::Invalidated(locked));
            }
            if first.is_copy() {
                locked = self.bound_target;
                self.start_cast(first, locked)?;
                self.apply_attack_effects(actor, (&action.id).into(), &action.effects)?;
                self.finish_action(actor, action, None)?;
                // 原动作施放时由 start_cast 重置续选。若原动作失效，保留副本给本回合的续选。
                self.continue_turn &= matches!(mode, CastMode::Normal | CastMode::ExtraTurn(_));
                if !self.can_start_action() || !self.revalidate_enemy_cast(&active, id, locked)? {
                    return Ok(CastStart::CopyOnly);
                }
                trace_target = locked;
            }
            if self.bound_target != locked {
                trace_target = self.bound_target;
            }
        }
        self.start_cast(active, trace_target)?;
        Ok(CastStart::Started)
    }

    fn notify_payment(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        paid: u8,
        spent: u8,
        acting_unit: bool,
    ) -> Result<(), String> {
        let origin = (&action.id).into();
        let points = BattleEvent::SkillPointsSpent;
        if paid == spent {
            self.record_spent(actor, u32::from(spent));
        }
        self.notify_points(points, actor, origin, f64::from(spent), self.side(actor))?;
        if spent > 0 && acting_unit && self.units[actor].ally {
            self.unit_event(Some(origin), super::performers::Spent(spent), Some(actor))?;
        }
        self.notify_energy(
            actor,
            actor,
            origin,
            resources::EnergyChange::payment(action.energy_cost),
        )
    }

    fn start_cast(
        &mut self,
        active: ActiveAction<'a>,
        _primary_target: Option<UnitId>,
    ) -> Result<(), String> {
        let ActiveAction {
            actor,
            definition: action,
            ..
        } = active;
        let summon = active.source.summon();
        let mode = active.payment_mode();
        self.continue_turn = false;
        self.current_action = (!self.is_opening_event(actor)).then_some(active);
        self.attack.owner = Some(actor);
        let spent = match mode {
            CastMode::Prepaid(points) | CastMode::ExtraTurn(Some(points)) => points,
            CastMode::FreeUltimate
            | CastMode::Copy
            | CastMode::Controlled(_)
            | CastMode::PrepaidExtraSkill => 0,
            _ => self.pay(actor, action, mode)?,
        };
        if let Some(active) = &mut self.current_action {
            active.spent_sp = spent > 0;
        }
        // 时刻中的连续施放共享一次独立轴行动预算。
        if mode != CastMode::Moment || self.independents.moment_damage.is_none() {
            self.record_resolution(Some(actor), &action.id)?;
            self.actions += 1;
        }
        let origin = action.lifecycle_name().into();
        self.open_action_events(actor.into(), origin, |state, acting| {
            if !matches!(mode, CastMode::FreeUltimate | CastMode::Copy) {
                state.notify_payment(actor, action, spent, spent, acting)?;
            }
            Ok(())
        })?;
        #[cfg(feature = "diagnostics")]
        self.emit(
            "action",
            self.execution_source(actor, summon),
            _primary_target.map(Source::Unit),
            Some(&action.id),
            TraceData::Action(actor, action.kind),
        );
        self.current_summon = summon;
        self.character_cast(actor, action)
    }

    fn finish_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        summon: Option<SummonId>,
    ) -> Result<(), String> {
        let origin = action.lifecycle_name().into();
        if self.attack.snapshot.is_some() && !self.attack.completed {
            self.finish_attack(actor, origin)?;
        }
        self.resolve_action_targets(actor, origin)?;
        self.current_summon = None;
        if self.units[actor].alive() {
            let source = resources::ResourceOrigin::Action;
            self.change_points(
                actor,
                origin,
                f64::from(action.sp_gain),
                TargetSide::Friendly,
                source,
            )?;
            if action.energy_gain != 0.0 && self.units[actor].alive() {
                self.change_energy(actor, actor, origin, action.energy_gain, source)?;
            }
        }
        self.character_end(actor, action, summon.is_none())?;
        self.close_action_events(actor.into(), origin)?;
        trace!(
            self,
            "action_end",
            self.execution_source(actor, summon),
            None,
            action.id.as_str()
        );
        self.bound_target = None;
        self.resisted_controls.clear();
        self.protected_allies.clear();
        self.current_action = None;
        self.attack.clear_action();
        // 欢愉时刻先记录下一位施放者，再把转阶段交给战场边界。
        if self.independents.moment_damage.is_some() {
            return Ok(());
        }
        self.settle_enemy_phases()
    }
}
