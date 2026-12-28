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
pub(super) use targets::{EnemyTargets, Targets};
mod values;
pub(super) use values::ValueContext;

use super::observation::DecisionBuffers;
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
    Copy,
}

impl CastMode {
    pub(super) fn is_extra_skill(self) -> bool {
        matches!(self, Self::ExtraSkill { .. })
    }

    pub(super) fn sp_cost(self, action: &Action) -> u8 {
        match self {
            Self::UntargetedDeathRattle
            | Self::FreeUltimate
            | Self::Copy
            | Self::ExtraSkill { .. }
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

/// 嵌套攻击和监听器可以改变攻击来源，完整动作仍归原施放者。
#[derive(Clone, Copy)]
pub(super) struct ActiveAction<'a> {
    pub(super) spent_sp: bool,
    copy: CopyState,
    actor: UnitId,
    by_summon: bool,
    profile: profiles::ActionProfile,
    slot: Option<ActionId>,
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
            !a.by_summon
                && a.slot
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

impl Segment {
    pub(super) fn operation(self, actor: UnitId) -> BoundOperation {
        BoundOperation {
            actor,
            action: self.action,
        }
    }
}

pub(super) enum ManualWindow {
    Await,
    Forced(BoundOperation),
    Pass,
}

impl Action {
    /// 强制标记只约束施放时绑定的敌方主目标。分段重选由各自的窗口处理。
    pub(crate) fn binds_enemy_at_cast(&self) -> bool {
        matches!(
            self.kind,
            ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
        ) && next_turn_selection(&self.effects).is_none()
            && !self
                .effects
                .iter()
                .any(|effect| matches!(effect, Effect::WithScoredEnemy { manual: true, .. }))
            && targets::has_bound_enemy_hit(&self.effects, 0)
    }
}

/// 返回回合动作下一次暂停选人的位置。此前的效果沿用本段主目标。
fn next_turn_selection(effects: &[Effect]) -> Option<usize> {
    effects.iter().position(|effect| {
        matches!(
            effect,
            Effect::SelectNextEnemy { .. } | Effect::ChoosePartyMember { .. }
        )
    })
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn action_caster(&self) -> Option<UnitId> {
        self.current_action.map(|a| a.actor)
    }

    /// 传统召唤物借用主人索引派发事件，直到动作结束都要区分实际执行者。
    pub(super) fn acting_unit(&self) -> Option<UnitId> {
        self.current_action
            .filter(|a| !a.by_summon)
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
        if cost > 0 && action.kind == ActionKind::Skill {
            let unit = &self.units[actor.index()];
            if unit
                .spec
                .actions
                .choices
                .free_skill
                .is_some_and(|key| unit.modifiers.contains(key))
            {
                return (0, None);
            }
        }
        if cost == 0 || action.kind != ActionKind::Basic {
            return (cost, None);
        }
        let unit = &self.units[actor.index()];
        let Some(id) = unit.spec.actions.choices.substitute else {
            return (cost, None);
        };
        let stacks = unit
            .modifiers
            .instances
            .iter()
            .enumerate()
            .find(|(_, m)| m.link.is_none() && m.state.source == actor && m.state.id == id);
        match stacks {
            Some((index, m)) => {
                let used = m.state.stacks.min(u32::from(cost)) as u8;
                (cost - used, Some(index))
            }
            None => (cost, None),
        }
    }

    /// 调用前已确认可支付。保留实付值供行动开始后的资源事件使用。
    pub(super) fn pay(
        &mut self,
        actor: UnitId,
        action: &Action,
        mode: CastMode,
    ) -> Result<u8, String> {
        let (spent, substitute) = self.sp_payment(actor, action, mode);
        let mut exhausted = None;
        if let Some(index) = substitute {
            let book = &mut self.units[actor.index()].modifiers;
            let instances = &mut book.instances;
            let remaining = instances[index].state.stacks - u32::from(action.sp_cost - spent);
            instances[index].state.stacks = remaining;
            if remaining == 0 {
                // 建场时已排除属性、弱点和状态链接。独立叠层只消费选中的实例。
                let marker = &instances[index];
                exhausted = Some(marker.state.id);
                let serial = marker.serial;
                book.remove_local(serial, |_| {});
            }
            trace!(
                self,
                "modifier_spent",
                actor,
                Some(actor),
                self.input
                    .mechanics
                    .skill_point_substitutes
                    .get(&self.units[actor.index()].spec.rule_id)
                    .map(String::as_str),
                Some(f64::from(action.sp_cost - spent)),
                None
            );
        }
        let side = self.side(actor);
        self.sp[side] -= spent;
        if action.kind == ActionKind::Ultimate {
            if let Some(balance) = &mut self.units[actor.index()].ultimate_resource {
                let Some(_cost) = balance.spend() else {
                    return Ok(spent);
                };
                trace!(
                    self,
                    "ultimate_resource_cost",
                    actor,
                    Some(actor),
                    Some(&action.id),
                    Some(_cost),
                    None
                );
                return Ok(spent);
            }
        }
        self.units[actor.index()].energy -= action.energy_cost;
        trace!(
            self,
            "energy_cost",
            actor,
            Some(actor),
            Some(&action.id),
            Some(action.energy_cost),
            None,
        );
        // 费用已结清。移除回调可以回能或重施标记，按新状态继续行动。
        if let Some(key) = exhausted {
            if self.modifier_index.promotion == Some(key) {
                self.sync_banger_caps();
            }
            trace!(
                self,
                "modifier_removed",
                actor,
                Some(actor),
                Some(self.modifier_index[key].name),
                None,
                None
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
        if !self.units[actor.index()].alive() || self.pending.has_pending_replay(actor) {
            return Ok(());
        }
        let index = active
            .slot
            .filter(|&id| {
                self.units[actor.index()]
                    .spec
                    .actions
                    .still_binds(id, active.definition)
            })
            .ok_or("missing replay action")?;
        if !self.affordable(actor, index, CastMode::FreeUltimate) {
            return self.request_replay_turn(actor);
        }

        self.enqueue_if_new(
            Pending {
                actor,
                kind: RequestKind::FreeUltimate,
                summon: None,
                action: Some(index),
                primary_target: self.bound_target,
                target_policy: state::TargetPolicy::ReplayUltimate,
            },
            Some(InsertActionPriority::Chain),
        )?;
        Ok(())
    }

    /// 原终结技受限时，沿用连播优先级和待执行标记。
    pub(super) fn request_replay_turn(&mut self, actor: UnitId) -> Result<(), String> {
        self.enqueue_if_new(
            Pending {
                actor,
                kind: RequestKind::ExtraTurn,
                summon: None,
                action: None,
                primary_target: None,
                target_policy: state::TargetPolicy::ReplayUltimate,
            },
            Some(InsertActionPriority::Chain),
        )
        .map(|_| ())
    }

    /// 没有预选动作时，顺序由发起回合的技能或玩法明确给出。
    pub(super) fn request_extra_turn(
        &mut self,
        actor: UnitId,
        priority: InsertActionPriority,
    ) -> Result<(), String> {
        self.request_turn_with_policy(actor, priority, state::TargetPolicy::Normal)
    }

    pub(super) fn request_turn_with_policy(
        &mut self,
        actor: UnitId,
        priority: InsertActionPriority,
        target_policy: state::TargetPolicy,
    ) -> Result<(), String> {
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
        .map(|_| ())
    }

    pub(super) fn enqueue_if_new(
        &mut self,
        mut request: Pending,
        turn: Option<InsertActionPriority>,
    ) -> Result<bool, String> {
        if request.summon.is_some() && request.kind != RequestKind::FollowUp {
            return Err("traditional summons cannot request selectable turns".into());
        }
        if request.kind == RequestKind::InsertEffects
            && self.event_depth > 0
            && request
                .action
                .is_some_and(|id| self.pending.active_effect == Some((request.actor, id)))
        {
            return Ok(false);
        }
        if self.pending.duplicate(&request) {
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
        if self.pending.len() + self.death_rattles.len() >= state::PendingQueue::LIMIT {
            return Err("pending action limit exceeded".into());
        }
        trace!(
            self,
            "request_queued",
            self.trace_actor(request.actor, request.summon),
            None,
            None,
            Some(self.units[request.actor.index()].request_balance(request.kind)),
            None,
        );
        let queued = if request.kind == RequestKind::InsertEffects
            && self.listeners.observes(BattleEvent::InsertEffectsQueued)
        {
            let id = request.action.ok_or("missing inserted effect action")?;
            Some((
                request.actor,
                &self.units[request.actor.index()].spec.actions.get(id).id,
                request.primary_target,
            ))
        } else {
            None
        };
        self.queue_pending(request, turn);
        if let Some((actor, id, target)) = queued {
            self.notify_insert_effect(BattleEvent::InsertEffectsQueued, actor, id, target)?;
        }
        Ok(true)
    }

    /// 纯效果借用不可手选的动作槽。执行时跳过动作收支，定义中也必须明确为零。
    /// 将插入效果声明绑定为唯一、无消耗的动作。后续 `can_insert_effects` 直接接收 `ActionId`。
    pub(super) fn insert_effect_index(
        actions: &ActionTable<'_>,
        id: &str,
    ) -> Result<ActionId, String> {
        let mut actions = actions.named(id);
        let (index, skill) = actions.next().ok_or("unknown inserted effect action")?;
        if actions.next().is_some() || !skill.valid_insert_effects() {
            return Err("inserted effects require a unique costless effect action".into());
        }
        Ok(index)
    }

    pub(super) fn request_insert_effects(
        &mut self,
        actor: UnitId,
        requested: Option<&str>,
        target: Target,
    ) -> Result<(), String> {
        let id = requested.ok_or("missing inserted effect action")?;
        let index = Self::insert_effect_index(&self.units[actor.index()].spec.actions, id)?;
        if !self.can_insert_effects(actor, index) {
            return Ok(());
        }
        let self_cast = target == Target::SelfUnit;
        let mut targets = self.targets(actor, id.into(), target)?;
        let Some(target) = targets.next() else {
            return Ok(());
        };
        if targets.next().is_some() {
            return Err("inserted effects require a single primary target".into());
        }
        // EventTarget 等上下文引用只保证存活。允许保留后续禁选的目标，须先合法锁定。
        if !self_cast && !self.selectable(actor, target) {
            return Ok(());
        }
        self.enqueue(Pending {
            actor,
            kind: RequestKind::InsertEffects,
            summon: None,
            action: Some(index),
            primary_target: Some(target),
            target_policy: state::TargetPolicy::Normal,
        })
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
        let actions = &self.units[actor.index()].spec.actions;
        if target == Target::ContextTarget && self.current_summon.is_none() {
            let primary = self
                .target_context
                .target
                .ok_or("missing ally skill context")?;
            let name = requested
                .filter(|id| !id.trim().is_empty())
                .ok_or("missing ally skill action")?;
            let mut candidates = actions.named(name);
            let (index, skill) = candidates.next().ok_or("unknown ally skill")?;
            if candidates.count() != 0
                || skill.kind != ActionKind::Skill
                || skill.energy_cost != 0.
                || !self.targets_allies(actor, index)
                || !self.units[primary.index()].ally
                || !self.selectable_for_action(actor, index, primary)
                || !self.accepts_primary(actor, index, primary)
            {
                return Err(format!(
                    "expected a unique ally skill and valid target for {name:?}"
                ));
            }
            if !self.units[actor.index()].alive() {
                return Ok(());
            }
            return self.enqueue(Pending {
                actor,
                kind: RequestKind::ExtraSkill,
                summon: None,
                action: Some(index),
                primary_target: Some(primary),
                target_policy: state::TargetPolicy::Normal,
            });
        }
        if let Some(index) = actions.choices.assist.filter(|&slot| {
            requested.is_some_and(|name| actions.named(name).any(|(id, _)| id == slot))
        }) {
            if target != Target::SelfUnit {
                return Err("assist requires self_unit".into());
            }
            if !self.units[actor.index()].alive() {
                return Ok(());
            }

            return self.enqueue(Pending {
                actor,
                kind: RequestKind::ExtraSkill,
                summon: None,
                action: Some(index),
                primary_target: None,
                target_policy: state::TargetPolicy::Normal,
            });
        }
        if target != Target::SelfUnit || self.current_summon.is_some() {
            return Err("extra_skill requires a unit's self_unit request".into());
        }
        if !self.current_action.is_some_and(|a| {
            a.actor == actor && matches!(a.kind, ActionKind::Basic | ActionKind::Skill)
        }) {
            return Err("extra_skill requires the caster's own basic attack or skill".into());
        }
        if !self.units[actor.index()].alive() {
            return Ok(());
        }
        let id = requested
            .filter(|id| !id.is_empty())
            .ok_or("extra_skill requires an action ID")?;
        let index = self.unique_enemy_action(actor, id, ActionKind::Skill, "extra_skill")?;
        self.enqueue_enemy_skill(actor, index, state::TargetPolicy::EnemyOrRandom)
    }

    pub(super) fn request_extra_skill_from_copy(&mut self, actor: UnitId) -> Result<(), String> {
        let Some(active) = self.current_action.as_mut() else {
            return Ok(());
        };
        if active.actor != actor
            || !active.is_copy()
            || self.current_summon.is_some()
            || self.bound_target.is_none()
        {
            return Ok(());
        }
        let (CastMode::ExtraSkill { copy_can_repeat }, Some(slot)) =
            (&mut active.mode, active.slot)
        else {
            return Ok(());
        };
        let unit = &self.units[actor.index()];
        if !*copy_can_repeat
            || !unit.alive()
            || !unit.spec.actions.still_binds(slot, active.definition)
        {
            return Ok(());
        }
        *copy_can_repeat = false;
        self.enqueue_enemy_skill(actor, slot, state::TargetPolicy::ExtraSkillFromCopy)
    }

    fn enqueue_enemy_skill(
        &mut self,
        actor: UnitId,
        index: ActionId,
        target_policy: state::TargetPolicy,
    ) -> Result<(), String> {
        let Some(primary) = self.bound_target else {
            return Ok(());
        };
        if self.units[primary.index()].ally == self.units[actor.index()].ally {
            return Err("extra_skill requires an opposing primary target".into());
        }
        self.enqueue(Pending {
            actor,
            kind: RequestKind::ExtraSkill,
            summon: None,
            action: Some(index),
            primary_target: Some(primary),
            target_policy,
        })
    }

    /// 开战监听和传统召唤物都以主人为 actor，出队时由主人施放。
    /// 全队增益和覆盖不可选队员的全队光环都无需绑定主目标。
    pub(super) fn request_area_skill(&mut self, actor: UnitId, id: &str) -> Result<(), String> {
        if !self.units[actor.index()].alive() {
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
        let mut actions = self.units[actor.index()].spec.actions.named(id);
        let (index, skill) = actions
            .next()
            .ok_or_else(|| format!("unknown area skill {id:?}"))?;
        let ambiguous = actions.count() != 0;
        if id.is_empty()
            || ambiguous
            || skill.kind != ActionKind::Skill
            || skill.energy_cost != 0.
            || self.targets_allies(actor, index)
            || self.selection(actor, index).targets.primary
            || !(self.selection(actor, index).targets.area
                || skill.effects.iter().any(|effect| {
                    matches!(
                        effect,
                        Effect::AddModifier {
                            target: Target::AllAllies | Target::TeamAuraRecipients,
                            ..
                        }
                    )
                }))
        {
            return Err(format!("expected a unique unbound area skill {id:?}"));
        }
        self.enqueue(Pending {
            actor,
            kind: RequestKind::ExtraSkill,
            summon: None,
            action: Some(index),
            primary_target: None,
            target_policy: state::TargetPolicy::Normal,
        })
    }

    pub(super) fn request_unique_follow_up(
        &mut self,
        actor: UnitId,
        id: &str,
    ) -> Result<(), String> {
        if self.current_summon.is_some() {
            return Err("traditional summons cannot request a unit's follow-up".into());
        }
        let unit = &self.units[actor.index()].spec;
        let index = Self::follow_up_index(&unit.actions, actor, id, "follow-up")?;
        if self.pending.has_follow_up(actor, index) {
            return Ok(());
        }
        self.enqueue_follow_up(actor, index)
    }

    /// 分组继承本组最后命中的主目标，完整攻击继承已命中的起始主目标。
    /// 群攻、纯随机攻击和监听器内的独立攻击没有可继承的主目标。
    pub(super) fn request_follow_up_on_ally_attack(
        &mut self,
        actor: UnitId,
        id: &str,
        unique: bool,
    ) -> Result<(), String> {
        if self.current_summon.is_some() {
            return Err("traditional summons cannot request a unit's follow-up".into());
        }
        let index = self.unique_enemy_action(
            actor,
            id,
            ActionKind::FollowUp,
            "request_follow_up_on_ally_attack",
        )?;
        if unique && self.pending.has_follow_up(actor, index) {
            return Ok(());
        }
        // 追击只继承实际命中的主目标。队友可能执行子动作，外层技能不一定声明选敌。
        let primary_target = self.attack.hit_primary().filter(|&i| {
            self.attack.depth == 0
                && self.units[i.index()].ally != self.units[actor.index()].ally
                && self.current_action.is_some_and(|active| {
                    self.attack.owner == Some(active.actor) || self.attack.linked
                })
        });
        self.enqueue(Pending {
            actor,
            kind: RequestKind::FollowUp,
            summon: None,
            action: Some(index),
            primary_target,
            target_policy: state::TargetPolicy::EnemyOrRandom,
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
            || !self.is_participating_character(actor)
            || !self.units[actor.index()].alive()
            || !self.units[actor.index()].on_row(row)
        {
            return Ok(false);
        }
        let index = self.unique_enemy_action(
            actor,
            id,
            ActionKind::FollowUp,
            match row {
                BattleRow::Front => "request_front_counter_on_ally_attacked",
                BattleRow::Back => "request_counter_on_ally_attacked",
            },
        )?;
        self.enqueue_if_new(
            Pending {
                actor,
                kind: RequestKind::FollowUp,
                summon: None,
                action: Some(index),
                primary_target: Some(attacker),
                target_policy: state::TargetPolicy::AllyCounter {
                    attack: attack.id,
                    on_invalid,
                },
            },
            None,
        )
    }

    /// 同一动作等待期间合并重复请求。目标有效性和随机抽取留到执行资格检查之后。
    pub(super) fn request_reactive_follow_up(
        &mut self,
        actor: UnitId,
        id: &str,
        prefer_source: bool,
    ) -> Result<(), String> {
        let index = self.unique_enemy_action(
            actor,
            id,
            ActionKind::FollowUp,
            "request_reactive_follow_up",
        )?;
        if self.pending.has_follow_up(actor, index) {
            return Ok(());
        }
        self.enqueue(Pending {
            actor,
            summon: None,
            kind: RequestKind::FollowUp,
            action: Some(index),
            primary_target: (self
                .event
                .source
                .and_then(Source::unit)
                .filter(|_| prefer_source)),
            target_policy: state::TargetPolicy::EnemyOrRandom,
        })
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
        let mut matches = self.units[actor.index()].spec.actions.named(id);
        let (index, skill) = matches
            .next()
            .ok_or_else(|| format!("unknown {request} action {id:?}"))?;
        if id.is_empty()
            || matches.next().is_some()
            || skill.kind != kind
            || self.targets_allies(actor, index)
            || !self.selection(actor, index).targets.primary
        {
            return Err(format!(
                "{request} requires a unique enemy-targeted {label} {id:?}"
            ));
        }
        Ok(index)
    }

    /// 由模板核对主人与忆灵的双向关系。两种联动都以实际出手者的在场实例结算。
    fn linked_partner(
        &self,
        actor: UnitId,
        memosprite: UnitId,
        operation: &str,
    ) -> Result<&'a Unit, String> {
        let sprite = self
            .input
            .mechanics
            .memosprites
            .iter()
            .find(|s| s.unit.id == memosprite)
            .ok_or_else(|| format!("unknown memosprite {memosprite:?} for {operation}"))?;
        let requester = &self.units[actor.index()];
        let partner =
            if actor.index() < self.input.allies.len() && requester.spec.rule_id == sprite.owner {
                &sprite.unit
            } else if requester.ally && requester.spec.rule_id == memosprite {
                &self.input.allies[sprite.owner.index()]
            } else {
                return Err(format!(
                    "invalid {operation} requester {:?} for memosprite {memosprite:?}",
                    requester.spec.rule_id
                ));
            };
        Ok(partner)
    }

    fn active_partner(&self, actor: UnitId, partner: &Unit) -> Option<UnitId> {
        let requester = &self.units[actor.index()];
        if !requester.alive() || requester.position.is_none() {
            return None;
        }
        self.living_allies()
            .find(|&id| self.units[id.index()].spec.rule_id == partner.id)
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
        let Some(executor) = self.active_partner(actor, partner) else {
            return Ok(None);
        };
        if !self.can_act(executor) {
            return Ok(None);
        }
        // 搭档能出手后才为确定的首击选敌。条件和概率分支留到执行时绑定。
        if self.controlled_opening_pending && effects.first().is_some_and(targets::uses_primary_now)
        {
            self.bind_controlled_primary(actor, action)?;
        }
        let can_target = match self.bound_target {
            Some(target) => self.selectable(executor, target),
            None => self.controlled_opening_pending,
        };
        if !can_target && targets::has_bound_enemy_hit(effects, 0) {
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
        let Some(executor) = self.active_partner(actor, partner) else {
            // 搭档缺席时仍按模板报告无效的追击配置。
            let actions = &self.units[partner.id.index()].spec.actions;
            Self::follow_up_index(actions, partner.id, action, "linked follow-up")?;
            return Ok(());
        };
        let spec = &self.units[executor.index()].spec;
        let index = Self::follow_up_index(&spec.actions, spec.rule_id, action, "linked follow-up")?;
        self.enqueue_follow_up(executor, index)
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
        let mut matches = actions.named(action);
        let (index, skill) = matches
            .next()
            .ok_or_else(|| format!("unknown {label} {owner:?}/{action:?}"))?;
        if action.is_empty() || matches.next().is_some() || skill.kind != kind {
            return Err(format!("expected a unique {label} {owner:?}/{action:?}"));
        }
        Ok(index)
    }

    pub(super) fn enqueue_follow_up(
        &mut self,
        executor: UnitId,
        index: ActionId,
    ) -> Result<(), String> {
        self.enqueue(Pending {
            actor: executor,
            summon: None,
            kind: RequestKind::FollowUp,
            action: Some(index),
            primary_target: None,
            target_policy: state::TargetPolicy::Normal,
        })
    }

    /// Resolve a unique resource-free follow-up.
    /// 将退场追击声明解析为本动作表内的 `ActionId`，待执行请求保留该编号。
    pub(super) fn death_rattle_action_index(
        actions: &ActionTable<'_>,
        requested_action: &str,
    ) -> Result<ActionId, String> {
        let mut matches = actions.named(requested_action);
        let (action, skill) = matches
            .next()
            .ok_or_else(|| format!("unknown death rattle follow-up {requested_action:?}"))?;
        if matches.next().is_some() {
            return Err(format!(
                "ambiguous death rattle action {requested_action:?}"
            ));
        }
        if skill.kind != ActionKind::FollowUp
            || skill.sp_cost != 0
            || skill.sp_gain != 0
            || skill.energy_cost != 0.0
            || skill.energy_gain != 0.0
        {
            return Err(format!(
                "death rattle action {requested_action:?} must be a resource-free follow-up"
            ));
        }
        Ok(action)
    }

    /// Register a resource-free reaction for a permanently defeated unit.
    pub(super) fn enqueue_death_rattle(
        &mut self,
        owner: UnitId,
        source: Option<UnitId>,
        requested_action: &str,
    ) -> Result<(), String> {
        let action = Self::death_rattle_action_index(
            &self.units[owner.index()].spec.actions,
            requested_action,
        )?;
        if source.is_some_and(|i| !self.is_primary_enemy(owner, i)) {
            trace!(
                self,
                "death_rattle_target_invalid",
                owner,
                source,
                Some(requested_action),
                None,
                None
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
        if self.pending.len() + self.death_rattles.len() >= state::PendingQueue::LIMIT {
            return Err("pending action limit exceeded".into());
        }
        trace!(
            self,
            "death_rattle_queued",
            owner,
            source,
            Some(requested_action),
            None,
            None
        );
        self.death_rattles.push_back(PendingDeathRattle {
            owner,
            action,
            source,
        });
        Ok(())
    }

    pub(super) fn basic_enhancement(&self, actor: UnitId) -> Option<[ActionId; 2]> {
        self.units[actor.index()].spec.actions.choices.enhancement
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
        let unit = &self.units[actor.index()];
        let actions = &unit.spec.actions;
        actions.entries().filter(move |(id, _)| {
            !actions.choices.selections[id.0].request_only && actions.choices.assist != Some(*id)
        })
    }

    /// 下一档能直接施放的普攻。强化按钮和自动选招共用这份候选。
    pub(super) fn enhanced_basics(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        let tier = self.turn_tier(point).checked_add(1);
        self.selectable_actions(actor)
            .filter_map(move |(action, a)| {
                (a.kind == ActionKind::Basic
                    && Some(a.sp_cost) == tier
                    && self.affordable(actor, action, CastMode::Normal))
                .then_some(BoundOperation { actor, action })
            })
    }

    pub(super) fn turn_actions(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        let rule = self.basic_enhancement(actor);
        let tier = self.turn_tier(point);
        let can_enhance = rule.is_some()
            && !self.units[actor.index()]
                .modifiers
                .restricted(Permission::Skill)
            && self.enhanced_basics(actor, point).next().is_some();
        let own = self
            .selectable_actions(actor)
            .filter_map(move |(action, a)| {
                let legal = match rule {
                    Some([enhance, _]) if action == enhance => can_enhance,
                    Some([_, cancel]) if action == cancel => tier > 0,
                    Some(_) if a.kind == ActionKind::Basic && a.sp_cost != tier => false,
                    _ => {
                        matches!(a.kind, ActionKind::Basic | ActionKind::Skill)
                            && self.affordable(actor, action, CastMode::Normal)
                    }
                };
                legal.then_some(BoundOperation { actor, action })
            });
        self.assist_operations(actor, tier).chain(own)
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
            let i = op.actor;
            if !permission.allows_registration(self.units[i.index()].spec.rule_id)
                || !self.affordable(i, op.action, CastMode::Normal)
                || !self.can_act(i)
                || self.pending.has_ultimate(i)
            {
                return None;
            }
            Some(BoundOperation {
                actor: i,
                action: op.action,
            })
        })
    }

    pub(super) fn player_control(&self) -> bool {
        self.player_control
    }

    pub(super) fn is_automatic_actor(&self, actor: UnitId) -> bool {
        if self.player_control() && !self.units[actor.index()].ally {
            return true;
        }
        self.input
            .mechanics
            .automatic_allies
            .contains(&self.owner_id(actor))
    }

    /// 助战的操作权归当前回合的队员，即使登记者由系统控制也能手选。
    pub(super) fn is_forced_operation(&self, op: &BoundOperation) -> bool {
        let actor = op.actor;
        self.units[actor.index()].spec.actions.choices.assist != Some(op.action)
            && self.is_automatic_actor(actor)
    }

    /// 同一槽位的动作可以在转阶段时更换。放弃记录绑定到原动作定义。
    pub(super) fn insert_definition(&self, op: &Operation) -> (UnitId, &'a Action) {
        let actor = self.runtime_actor_index(op.actor);
        (
            actor,
            self.units[actor.index()]
                .spec
                .actions
                .get(ActionId(op.action)),
        )
    }

    fn declined_insert(&self, op: BoundOperation, declined: &[(UnitId, &Action)]) -> bool {
        let actor = op.actor;
        declined.iter().any(|&(i, action)| {
            i == actor
                && self.units[actor.index()]
                    .spec
                    .actions
                    .still_binds(op.action, action)
        })
    }

    /// 续选和到期回合只为可实际选择的终结技保留插入窗口。
    pub(super) fn has_insert_choice(
        &self,
        automatic: bool,
        declined: &[(UnitId, &Action)],
    ) -> bool {
        self.legal_operations(DecisionPoint::Insert, None)
            .any(|op| {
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
        if !self.player_control() && self.input.mechanics.automatic_allies.is_empty() {
            legal.extend(operations.map(|op| self.public_operation(op)));
        } else {
            for op in operations {
                if !self.is_forced_operation(&op) {
                    legal.push(self.public_operation(op));
                } else if !self.automatic_choice(actor, &op) {
                    skipped = true;
                } else if point != DecisionPoint::Insert || legal.is_empty() {
                    return ManualWindow::Forced(op);
                }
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
        self.input
            .mechanics
            .input_permission(self.units[actor.index()].spec.rule_id, action)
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
        if !self.player_control() && self.input.mechanics.automatic_allies.is_empty() {
            return None;
        }
        self.legal_operations(DecisionPoint::Insert, None)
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
            if let Some(rule) = self.combo(segment.actor, segment.action) {
                for id in [rule.broken, rule.intact] {
                    legal.push(Operation {
                        actor: self.observed_actor_index(segment.actor),
                        action: id.0,
                    });
                }
            } else if let Some(rule) = self.breath_sequence(segment.actor, segment.action) {
                let claw = self
                    .can_end_breath(segment.actor, rule)
                    .then_some(rule.claw);
                for id in std::iter::once(self.breath_skill(segment.actor, rule)).chain(claw) {
                    legal.push(Operation {
                        actor: self.observed_actor_index(segment.actor),
                        action: id.0,
                    });
                }
            } else if let Some(rule) = self.charge_sequence(segment.actor, segment.action) {
                self.sequence_choices(segment, rule, legal)?;
            } else {
                legal.push(self.public_operation(segment.operation(segment.actor)));
            }
        }
        // 回合操作排在终结技之前。只剩终结技时允许手动放弃插入。
        if point == DecisionPoint::NormalTurn
            && legal.first().is_some_and(|op| {
                let actor = self.runtime_actor_index(op.actor);
                self.units[actor.index()]
                    .spec
                    .actions
                    .get(ActionId(op.action))
                    .kind
                    == ActionKind::Ultimate
            })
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
        if mode.is_extra_skill() {
            if let Some(rule) = self.assist_rule(actor, index) {
                self.mark_assist(actor, actor, rule)?;
            }
        }
        self.begin_elation_borrow(
            actor,
            mode,
            self.units[actor.index()].spec.actions.get(index).kind,
        )?;
        let result = self.execute_action(
            actor,
            self.units[actor.index()].spec.actions.get(index),
            Some(index),
            None,
            mode,
            primary_target,
        );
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
        if self.units[owner.index()]
            .modifiers
            .delta(Property::SummonRequiresUncontrolledOwner)?
            > 0.
            && !self.can_rescue(owner)
        {
            return Ok(());
        }
        self.execute_action(owner, action, None, Some(i), CastMode::Normal, None)
    }
    fn execute_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        slot: Option<ActionId>,
        summon: Option<SummonId>,
        mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<(), String> {
        if !self.begin_action(actor, action, slot, summon, mode, primary_target)? {
            return Ok(());
        }
        match mode {
            CastMode::Controlled(_) if primary_target == Some(actor) => {}
            CastMode::Controlled(owner) => self.apply_controlled_attack(actor, owner, action)?,
            _ => self.apply_attack_effects(actor, (&action.id).into(), &action.effects)?,
        }
        self.finish_action(actor, action, summon)
    }

    /// 与普通施放共用一次付费、事件与攻击帧。续行只推进效果下标。
    pub(super) fn start_segments(
        &mut self,
        actor: UnitId,
        action: ActionId,
        mode: CastMode,
        first: usize,
    ) -> Result<(), String> {
        let skill = self.units[actor.index()].spec.actions.get(action);
        if !self.begin_action(actor, skill, Some(action), None, mode, None)? {
            return Ok(());
        }
        self.advance_segments(
            Segment {
                actor,
                action,
                offset: first,
                index: 1,
                turn: None,
            },
            0,
        )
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
            return self.cast_turn(actor, id, mode, primary);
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
        let action = self.units[actor.index()].spec.actions.get(id);
        let selection = self.selection(actor, id);
        let target = if preparation.needs_enemy || selection.friendly {
            let selected = self.forced_action_primary(actor, id).or(primary);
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
                Some(&action.id),
                Some(f64::from(paid)),
                None
            );
            state.notify_payment(actor, action, mode, paid, spent, true)?;
            state.apply_effects(actor, (&action.id).into(), &action.effects[1..])
        })
    }

    /// 现场选招和预选回合共用第一段绑定与后续选敌。预选已付款的动作沿用原支付记录。
    fn cast_turn(
        &mut self,
        actor: UnitId,
        action: ActionId,
        mode: CastMode,
        primary: Option<UnitId>,
    ) -> Result<(), String> {
        let skill = self.units[actor.index()].spec.actions.get(action);
        let breath = self.breath_sequence(actor, action);
        if breath.is_none() && next_turn_selection(&skill.effects).is_none() {
            return self.act(actor, action, mode, primary);
        }
        let point = if matches!(mode, CastMode::ExtraTurn(_)) {
            DecisionPoint::ExtraTurn
        } else {
            DecisionPoint::NormalTurn
        };
        if !self.begin_action(actor, skill, Some(action), None, mode, primary)? {
            return Ok(());
        }
        if let Some(rule) = breath {
            let segment = Segment {
                actor,
                action,
                offset: 0,
                index: 1,
                turn: Some(point),
            };
            return self.advance_breath(segment, rule, Some(action));
        }
        self.advance_turn_segments(
            Segment {
                actor,
                action,
                offset: 0,
                index: 2,
                turn: Some(point),
            },
            0,
        )
    }

    pub(super) fn choosing_party_member(&self) -> bool {
        self.segment.is_some_and(|s| {
            s.turn.is_some()
                && matches!(
                    self.units[s.actor.index()]
                        .spec
                        .actions
                        .get(s.action)
                        .effects
                        .get(s.offset),
                    Some(Effect::ChoosePartyMember { .. })
                )
        })
    }

    fn advance_turn_segments(&mut self, mut segment: Segment, from: usize) -> Result<(), String> {
        let actor = segment.actor;
        let skill = self.units[actor.index()].spec.actions.get(segment.action);
        let mut from = from;
        while let Some(next) = next_turn_selection(&skill.effects[from..]) {
            let offset = from + next;
            let (prefix, following) = skill.effects[from..].split_at(next);
            self.apply_attack_chunk(actor, (&skill.id).into(), prefix, following)?;
            // 选人点即使因无人可选而跳过，也已离开受控首段。
            self.controlled_opening_pending = false;
            let available = if let Effect::SelectNextEnemy { target } = skill.effects[offset] {
                target.validate_segment_selector()?;
                self.has_segment_target(actor)
            } else {
                self.candidates(actor, true)
                    .any(|i| self.is_participating_character(i))
            };
            if self.units[actor.index()].alive() && available {
                segment.offset = offset;
                self.segment = Some(segment);
                return Ok(());
            }
            // 只跳过当前选择。后续效果可能解除禁选或让其他目标入场。
            if !self.units[actor.index()].alive() {
                from = offset;
                break;
            }
            if matches!(skill.effects[offset], Effect::SelectNextEnemy { .. }) {
                self.bound_target = None;
            }
            from = offset + 1;
            segment.index += 1;
        }
        self.apply_attack_effects(actor, (&skill.id).into(), &skill.effects[from..])?;
        self.finish_action(actor, skill, None)
    }

    pub(super) fn resume_segment(&mut self, target: Option<UnitId>) -> Result<(), String> {
        let segment = self.segment.take().ok_or("missing target segment")?;
        let Segment {
            actor,
            action,
            offset,
            index,
            turn,
        } = segment;
        let skill = self.units[actor.index()].spec.actions.get(action);
        if turn.is_some() {
            if let Some(i) = target {
                if let Effect::ChoosePartyMember { effects } = &skill.effects[offset] {
                    self.apply_to_context_target(actor, (&skill.id).into(), i, 1, effects)?;
                } else {
                    self.bound_target = Some(i);
                }
            } else if let (Effect::SelectNextEnemy { .. }, Some(mode)) = (
                &skill.effects[offset],
                self.selection(actor, action)
                    .automatic
                    .and_then(|rule| rule.segment_target),
            ) {
                self.bound_target = self.automatic_segment_target(actor, action, mode)?;
            } else {
                self.apply_effects(actor, (&skill.id).into(), &skill.effects[offset..=offset])?;
            }
            return self.advance_turn_segments(
                Segment {
                    index: index + 1,
                    ..segment
                },
                offset + 1,
            );
        }
        let Effect::WithScoredEnemy { key, effects, .. } = &skill.effects[offset] else {
            return Err("invalid target segment".into());
        };
        let selected = match target {
            Some(i) => Some(i),
            None => self.scored_enemy(actor, (&skill.id).into(), key, true)?,
        };
        if let Some(i) = selected {
            self.apply_to_context_target(actor, (&skill.id).into(), i, 1, effects)?;
        }
        let from = offset + 1;
        let next = skill
            .next_target_segment(from)
            .unwrap_or(skill.effects.len());
        self.advance_segments(
            Segment {
                offset: next,
                index: index + 1,
                ..segment
            },
            from,
        )
    }

    fn advance_segments(&mut self, mut segment: Segment, mut from: usize) -> Result<(), String> {
        let actor = segment.actor;
        let skill = self.units[actor.index()].spec.actions.get(segment.action);
        while segment.offset < skill.effects.len() {
            let (prefix, following) = skill.effects[from..].split_at(segment.offset - from);
            self.apply_attack_chunk(actor, (&skill.id).into(), prefix, following)?;
            if self.units[actor.index()].alive() && self.has_segment_target(actor) {
                self.segment = Some(segment);
                return Ok(());
            }
            // 无人可选时跳过该段，仍执行后续清理和动作结束事件。
            from = segment.offset + 1;
            segment.offset = skill
                .next_target_segment(from)
                .unwrap_or(skill.effects.len());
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
            && self.action_opponents(actor, id).next().is_some()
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
        if !self.can_start_action()
            || !self.can_act(actor)
            || !self.units[actor.index()]
                .spec
                .actions
                .still_binds(id, action)
            || self.action_opponents(actor, id).next().is_none()
            || !self.affordable(actor, id, active.payment_mode())
        {
            return Ok(false);
        }
        // 当前动作决定默认选敌、效果目标和随机重选所在的阵列。
        self.current_action = Some(*active);
        let Some(target) = locked else {
            return Ok(true);
        };
        self.bound_target = if let Some(forced) = self.forced_action_primary(actor, id) {
            Some(forced)
        } else if self.is_primary_enemy(actor, target) && self.accepts_primary(actor, id, target) {
            Some(target)
        } else if active.mode.is_extra_skill()
            && self.selection(actor, id).required_enemy_mark.is_none()
        {
            self.random_enemy(actor, (&action.id).into(), Target::EnemyRandomUniform)?
        } else {
            self.bind_primary(actor, id, None)?
        };
        if self.bound_target.is_none() {
            self.current_action = None;
        }
        Ok(self.bound_target.is_some())
    }

    fn begin_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        slot: Option<ActionId>,
        summon: Option<SummonId>,
        mode: CastMode,
        primary_target: Option<UnitId>,
    ) -> Result<bool, String> {
        let table = &self.units[actor.index()].spec.actions;
        if slot.is_some_and(|id| table.choices.selections[id.0].preparation.is_some()) {
            return Err("skill preparation cannot be cast".into());
        }
        if action.kind == ActionKind::FollowUp
            && (table
                .choices
                .combo
                .is_some_and(|r| slot == Some(r.broken) || slot == Some(r.intact))
                || table
                    .choices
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
                    .input
                    .mechanics
                    .elation_skills
                    .contains_key(&self.units[actor.index()].spec.rule_id))
        {
            return Err("elation skill requires the independent moment axis".into());
        }
        // 普通选招已通过当前合法列表；排队请求在实际入口重新检查资源。
        // 群体额外战技没有主目标，跳过默认选敌。
        let defer_primary = self.controlled_opening_pending
            || action.next_target_segment(0).is_some()
            || slot.is_some_and(|id| self.charge_sequence(actor, id).is_some());
        let primary_target = if defer_primary || mode == CastMode::UntargetedDeathRattle {
            None
        } else if summon.is_none() && !matches!(mode, CastMode::Controlled(_)) {
            slot.and_then(|id| self.forced_action_primary(actor, id))
                .or(primary_target)
        } else {
            primary_target
        };
        let assist = slot.is_some_and(|id| table.choices.assist == Some(id));
        let (profile, event_name) = self.action_profiles.resolve(
            action,
            &self.units[actor.index()],
            slot,
            summon.map(|id| self.summons[id.0].declaration),
        );
        // The event uses the follow-up queue without becoming a character follow-up.
        let active = ActiveAction {
            spent_sp: false,
            copy: CopyState::Original,
            actor,
            by_summon: summon.is_some(),
            profile,
            slot,
            event_name,
            kind: action.kind,
            mode,
            definition: action,
        };
        self.current_action = (!self.is_opening_event(actor)).then_some(active);
        self.bound_target = if defer_primary
            || mode == CastMode::UntargetedDeathRattle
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
        } else if let Some((_, rule)) = summon
            .and_then(|id| self.summons[id.0].designation)
            .filter(|(owner, _)| *owner == self.units[actor.index()].spec.rule_id)
        {
            self.designated_primary(actor, rule)?
        } else {
            primary_target
                .or_else(|| self.companion_target(actor, action))
                .or_else(|| self.lowest_hp_target(actor, !self.units[actor.index()].ally))
        };
        let mut trace_target = primary_target;
        if let Some(id) = slot.filter(|&id| {
            summon.is_none()
                && self.can_copy_action(actor, id, mode)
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
            if window.is_some_and(|a| a.copy == CopyState::Requested) {
                let copy = ActiveAction {
                    copy: CopyState::Copied,
                    ..active
                };
                if !self.revalidate_enemy_cast(&copy, id, locked)? {
                    return Ok(false);
                }
                locked = self.bound_target;
                self.start_cast(copy, None, locked)?;
                self.apply_attack_effects(actor, (&action.id).into(), &action.effects)?;
                self.finish_action(actor, action, None)?;
                // 原动作施放时由 start_cast 重置续选。若原动作失效，保留副本给本回合的续选。
                self.continue_turn &= matches!(mode, CastMode::Normal | CastMode::ExtraTurn(_));
                trace_target = locked;
            }
            if !self.revalidate_enemy_cast(&active, id, locked)? {
                return Ok(false);
            }
            if self.bound_target != locked {
                trace_target = self.bound_target;
            }
        }
        self.start_cast(active, summon, trace_target)?;
        Ok(true)
    }

    fn notify_payment(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        mode: CastMode,
        paid: u8,
        spent: u8,
        acting_unit: bool,
    ) -> Result<(), String> {
        if paid == spent {
            self.resource_event(
                BattleEvent::SkillPointsSpent,
                actor,
                actor,
                (&action.id).into(),
                f64::from(spent),
            )?;
        } else {
            self.notify_resource(
                BattleEvent::SkillPointsSpent,
                actor,
                actor,
                (&action.id).into(),
                f64::from(spent),
                self.side(actor),
            )?;
        }
        if spent > 0 && acting_unit && self.units[actor.index()].ally {
            self.unit_event(
                Some((&action.id).into()),
                super::performers::Spent(spent),
                Some(actor),
            )?;
        }
        if !matches!(mode, CastMode::FreeUltimate | CastMode::Copy) {
            self.resource_event(
                BattleEvent::EnergySpent,
                actor,
                actor,
                (&action.id).into(),
                action.energy_cost,
            )?;
        }
        Ok(())
    }

    fn start_cast(
        &mut self,
        active: ActiveAction<'a>,
        summon: Option<SummonId>,
        _primary_target: Option<UnitId>,
    ) -> Result<(), String> {
        let ActiveAction {
            actor,
            definition: action,
            ..
        } = active;
        let mode = active.payment_mode();
        self.continue_turn = false;
        self.current_action = (!self.is_opening_event(actor)).then_some(active);
        self.attack.owner = Some(actor);
        let spent = match mode {
            CastMode::Prepaid(points) | CastMode::ExtraTurn(Some(points)) => points,
            CastMode::FreeUltimate | CastMode::Copy | CastMode::Controlled(_) => 0,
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
        let acting_unit = self.acting_unit();
        self.character_before(acting_unit, self.units[actor.index()].ally);
        self.dispatch(
            BattleEvent::ActionStart,
            Some(actor),
            Some((&action.id).into()),
        )?;
        self.notify_payment(actor, action, mode, spent, spent, acting_unit.is_some())?;
        self.dispatch(
            BattleEvent::BeforeSkillUse,
            Some(actor),
            Some((&action.id).into()),
        )?;
        #[cfg(feature = "diagnostics")]
        self.emit_source(
            "action",
            (self.trace_actor(actor, summon), Some((actor, action.kind))),
            _primary_target.map(Source::Unit),
            Some(&action.id),
            None,
            None,
        );
        self.current_summon = summon;
        self.character_cast(actor, action)?;
        Ok(())
    }

    fn finish_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        summon: Option<SummonId>,
    ) -> Result<(), String> {
        if self.attack.snapshot.is_some() && !self.attack.completed {
            self.finish_attack(actor, (&action.id).into())?;
        }
        self.resolve_action_targets(actor, (&action.id).into())?;
        self.current_summon = None;
        if self.units[actor.index()].alive() {
            self.change_points(
                actor,
                (&action.id).into(),
                f64::from(action.sp_gain),
                TargetSide::Friendly,
                resources::ResourceOrigin::Action,
            )?;
            if action.energy_gain != 0.0 && self.units[actor.index()].alive() {
                self.change_energy(
                    actor,
                    actor,
                    (&action.id).into(),
                    action.energy_gain,
                    resources::ResourceOrigin::Action,
                )?;
            }
        }
        self.character_end(Some((actor, action, summon.is_none())))?;
        self.dispatch(
            BattleEvent::ActionEnd,
            Some(actor),
            Some((&action.id).into()),
        )?;
        trace!(
            self,
            "action_end",
            self.trace_actor(actor, summon),
            None,
            Some(&action.id),
            None,
            None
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
