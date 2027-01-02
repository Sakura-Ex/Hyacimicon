//! 合法操作、操作权与动作入口的资源结算。
mod completion;
mod eligibility;
use completion::CastProgress;

/// 只有动作授权与选人模块能提交主目标。未选中也是本次选择的正式结果。
pub(super) struct PrimaryChoice(Option<UnitId>);

impl PrimaryChoice {
    pub(super) fn into_target(self) -> Option<UnitId> {
        self.0
    }
}

pub(super) use eligibility::SelectionRole;
mod formation;
mod inserts;
mod mind_control;
pub(super) use mind_control::{ControlActions, ControlledAction, ControlledHits};
mod profiles;
pub(super) use profiles::{ActionProfile, ActionProfiles};
mod overrides;
pub(super) use overrides::BoundOverride;
mod payment;
mod sequence;
mod submission;
use submission::{Admission, AuthorizedCast, CastOpening};
pub(super) use submission::{Delivery, PlannedAction};
mod targets;
pub(super) use targets::{
    BounceTargets, NoPrimary, PrimaryBinding, QueuedTarget, TargetPlan, TargetValidity, Targets,
};
mod values;
pub(super) use values::{HitValues, ValueContext};

use super::action::RequestError;
use super::observation::DecisionBuffers;
use super::state::TargetPolicy;
use super::*;

/// 操作表内的位置只能由本模块列举，或从本次决策已校验的菜单项还原。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct BoundOperation {
    actor: UnitId,
    action: ActionId,
}

impl BoundOperation {
    pub(super) fn actor(self) -> UnitId {
        self.actor
    }
    pub(super) fn action(self) -> ActionId {
        self.action
    }

    /// 过滤临时不可选的操作。保留求值错误，由消费候选的窗口立即返回。
    fn eligible(self, allowed: Result<bool, String>) -> Option<Result<Self, String>> {
        allowed.map(|yes| yes.then_some(self)).transpose()
    }

    /// 按原顺序挑选首个符合策略的合法操作。选中或出错后都停止读取后续候选。
    pub(super) fn first_matching(
        operations: impl Iterator<Item = Result<Self, String>>,
        mut accepts: impl FnMut(&Self) -> Result<bool, String>,
    ) -> Result<Option<Self>, String> {
        for op in operations {
            let op = op?;
            if accepts(&op)? {
                return Ok(Some(op));
            }
        }
        Ok(None)
    }
}

/// 施放方式决定费用规则。复制窗口结束后才为本次施放扣费。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CastMode {
    Normal,
    /// 受控者执行动作，效果由控制者的面板结算。
    Controlled(UnitId),
    Moment,
    DeathRattle,
    ExtraTurn,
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

    pub(super) fn sp_cost(self, price: u8) -> u8 {
        match self {
            Self::DeathRattle
            | Self::FreeUltimate
            | Self::Copy
            | Self::ExtraSkill { .. }
            | Self::Controlled(_) => 0,
            Self::Normal | Self::ExtraTurn | Self::Moment => price,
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
    Summon(timeline::SummonCast),
    Controlled,
}

impl CastSource {
    fn slot(self) -> Option<ActionId> {
        match self {
            Self::Slot(id) => Some(id),
            _ => None,
        }
    }

    fn summon_cast(self) -> Option<timeline::SummonCast> {
        match self {
            Self::Summon(cast) => Some(cast),
            _ => None,
        }
    }

    fn summon(self) -> Option<SummonId> {
        self.summon_cast().map(timeline::SummonCast::id)
    }
}

/// 嵌套攻击和监听器可以改变攻击来源，完整动作仍归原施放者。
#[derive(Clone, Copy)]
pub(super) struct ActiveAction<'a> {
    pub(super) spent_sp: bool,
    copy: CopyState,
    pub(super) executor: effects::ExecutionActor,
    source: CastSource,
    profile: profiles::ActionProfile,
    pub(super) event_name: Option<EventNameId>,
    pub(super) kind: ActionKind,
    pub(super) mode: CastMode,
    pub(super) definition: &'a Action,
}

impl ActiveAction<'_> {
    fn actor(self) -> UnitId {
        self.executor.id()
    }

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
                .is_some_and(|id| self.assist_rule(a.actor(), id).is_some())
        })
    }

    pub(super) fn in_extra_turn(&self, actor: UnitId) -> bool {
        self.current_action
            .is_some_and(|a| a.actor() == actor && a.mode == CastMode::ExtraTurn)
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

/// 决策提交后交给当前段的第一个节点。开始响应结束后才使用这次输入。
pub(super) struct SegmentInput {
    slot: ActionId,
    submitted: Option<UnitId>,
}

/// 开始响应后决定的落点。失效的指定对象仍是一项决定，不能改走脚本默认选择。
pub(super) struct SegmentDecision(Option<UnitId>);

impl SegmentDecision {
    pub(super) fn target(self) -> Option<UnitId> {
        self.0
    }
}

impl SegmentInput {
    pub(super) fn resolve<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        effect: &Effect,
    ) -> Result<Option<SegmentDecision>, String> {
        if let Some(target) = self.submitted {
            let valid = state
                .segment_window(actor, self.slot, effect)
                .contains(target);
            return Ok(Some(SegmentDecision(valid.then_some(target))));
        }
        if matches!(effect, Effect::SelectNextEnemy { .. }) {
            if let Some(mode) = state
                .selection(actor, self.slot)
                .automatic
                .and_then(|r| r.segment_target)
            {
                let target =
                    state.select_primary(actor, self.slot, PrimaryBinding::Segment(mode))?;
                return Ok(Some(SegmentDecision(target)));
            }
        }
        Ok(None)
    }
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
            origin: None,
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
        self.current_action.map(|a| a.actor())
    }

    /// 复制窗口、付款、技能主体和选段共享最初的执行者。已倒下的原生命仍可完成亡语。
    pub(super) fn cast_is_current(&self) -> bool {
        self.current_action
            .is_none_or(|active| active.executor.same_instance(self))
    }

    /// 技能监听保留主人作为单位来源，按施放时的动作查询实际召唤轴。
    pub(super) fn casting_summon_axis(&self) -> Option<usize> {
        let summon = self.current_action?.source.summon()?;
        Some(self.summons[summon.0].axis)
    }

    /// 只返回该施放者的动作，联合攻击借用面板时仍以原施放者为准。
    pub(super) fn caster_action(&self, actor: UnitId) -> Option<&ActiveAction<'a>> {
        self.current_action.as_ref().filter(|a| a.actor() == actor)
    }

    /// 传统召唤物借用主人索引派发事件，直到动作结束都要区分实际执行者。
    pub(super) fn acting_unit(&self) -> Option<UnitId> {
        self.current_action
            .filter(|a| !matches!(a.source, CastSource::Summon(_)))
            .map(|a| a.actor())
    }

    /// 使用当前动作的原始定义排队，监听者可以与施放者不同。
    pub(super) fn replay_ultimate_or_extra_turn(&mut self) -> Result<(), String> {
        let active = self
            .current_action
            .filter(|a| a.kind == ActionKind::Ultimate)
            .ok_or("replay requires an ultimate")?;
        let actor = active.actor();
        if !active.executor.living(self) || self.pending.has_pending_replay(actor) {
            return Ok(());
        }
        let index = active
            .source
            .slot()
            .filter(|&id| self.action_table(actor).still_binds(id, active.definition))
            .ok_or("missing replay action")?;
        if !self.affordable(actor, index, CastMode::FreeUltimate)? {
            return self.request_replay_turn(actor);
        }

        self.enqueue_if_new(
            Pending {
                target_policy: TargetPolicy::ReplayUltimate,
                ..Pending::for_action(actor, RequestKind::FreeUltimate, index, self.bound_target())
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
                origin: None,
                primary_target: None,
                target_policy,
            },
            Some(priority),
        )
    }

    /// 纯效果借用不可手选的动作槽。执行时跳过动作收支，定义中也必须明确为零。
    /// 将插入效果声明绑定为唯一、无消耗的动作。后续 `can_insert_effects` 直接接收 `ActionId`。
    pub(super) fn insert_effect_index(
        actions: &ActionTable<'_>,
        id: &str,
    ) -> Result<ActionId, String> {
        match *actions.named(id) {
            [] => Err(format!("unknown inserted effect action {id:?}")),
            [index] if actions.get(index).valid_insert_effects() => Ok(index),
            _ => Err(format!(
                "inserted effects require a unique costless effect action {id:?}"
            )),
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
        if !self.can_insert_effects(actor, index)? {
            return Ok(());
        }
        if self.rescue_ability(actor, index) {
            let primary =
                self.effect_values(actor, id.into())
                    .unit_binding(actor, target, Some("rescue"))?;
            return self.enqueue(Pending::for_action(
                actor,
                RequestKind::InsertEffects,
                index,
                primary,
            ));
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
            a.mode.is_extra_skill() && (a.actor() == actor || target == Target::ContextTarget)
        }) {
            return Ok(());
        }
        let actions = self.action_table(actor);
        let (index, primary) = if target == Target::ContextTarget && self.current_summon.is_none() {
            let primary = self
                .target_context()
                .target
                .ok_or("missing ally skill context")?;
            let name = requested
                .filter(|id| !self.listeners.names.blank(id))
                .ok_or("missing ally skill action")?;
            match actions
                .unique_request(name, RequestKind::ExtraSkill.action_kinds())
                .map(|id| self.units[actor].mapped_slot(id))
            {
                Err(RequestError::Unknown) => return Err(format!("unknown ally skill {name:?}")),
                Ok(index)
                    if self.units[actor].price(actions.get(index)).energy == 0.
                        && self.targets_allies(actor, index)
                        && self.opening_window(actor, index).contains(primary) =>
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
            .filter(|&slot| requested.is_some_and(|name| actions.named(name).contains(&slot)))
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
            let index =
                self.unique_enemy_action(actor, id, RequestKind::ExtraSkill, "extra_skill")?;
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
        if self.bound_target().is_none() {
            return Ok(());
        }
        let Some(ActiveAction {
            executor,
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
        if executor.id() != actor
            || self.current_summon.is_some()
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
        let Some(primary) = self.bound_target() else {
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
            if active.actor() != actor {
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
        let index = self.units[actor].mapped_slot(index);
        let skill = actions.get(index);
        if !RequestKind::ExtraSkill.action_kinds().contains(&skill.kind)
            || self.units[actor].price(skill).energy != 0.
            || !matches!(
                self.selection(actor, index).opening,
                action::Opening::Unbound | action::Opening::ImplicitEnemy
            )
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
                if own != (self.attack.owner() == Some(actor))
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
        let index = self.unique_enemy_action(actor, id, RequestKind::FollowUp, label)?;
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
                self.attack.depth() == 0
                    && self.units[i].ally != self.units[actor].ally
                    && self.current_action.is_some_and(|active| {
                        self.attack.owner() == Some(active.actor()) || self.attack.linked()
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
            .snapshot()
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
        let index = self.unique_enemy_action(actor, id, RequestKind::FollowUp, request)?;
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
        kind: RequestKind,
        request: &str,
    ) -> Result<ActionId, String> {
        let actions = self.action_table(actor);
        match actions
            .unique_request(id, kind.action_kinds())
            .map(|id| self.units[actor].mapped_slot(id))
        {
            Err(RequestError::Unknown) => Err(format!("unknown {request} action {id:?}")),
            Ok(index) if !id.is_empty() && self.selection(actor, index).opening.accepts_enemy() => {
                Ok(index)
            }
            _ => {
                let label = match kind {
                    RequestKind::ExtraSkill => "skill",
                    RequestKind::FollowUp => "follow-up",
                    _ => unreachable!("expected a skill or follow-up"),
                };
                Err(format!(
                    "{request} requires a unique enemy-targeted {label} {id:?}"
                ))
            }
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
        if self.controlled_opening().pending()
            && effects
                .first()
                .is_some_and(|e| e.semantics().uses_primary_now())
        {
            self.bind_controlled_primary(actor, action)?;
        }
        let can_target = match self.bound_target() {
            Some(target) => self.active_targets(executor).attack_target(target),
            None => self.controlled_opening().pending(),
        };
        if !can_target && ActionTargets::analyze(effects).enemy.requires_primary() {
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
        Self::request_action_index(
            actions,
            owner,
            action,
            RequestKind::FollowUp.action_kinds(),
            label,
        )
    }

    /// 持续监听和即时请求共用同一动作下标。同类动作重名时拒绝绑定。
    /// 已绑定的请求保留执行者和 `ActionId`。接收者改变时，用接收者的动作表重新解析声明。
    pub(super) fn request_action_index(
        actions: &ActionTable<'_>,
        owner: UnitId,
        action: &str,
        kinds: &[ActionKind],
        label: &str,
    ) -> Result<ActionId, String> {
        match actions.unique_request(action, kinds) {
            Err(RequestError::Unknown) => Err(format!("unknown {label} {owner:?}/{action:?}")),
            Ok(index) if !action.is_empty() => Ok(index),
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
        match actions.unique_request(id, RequestKind::FollowUp.action_kinds()) {
            Err(RequestError::Unknown) => Err(format!("unknown death rattle follow-up {id:?}")),
            Err(RequestError::Ambiguous) => Err(format!("ambiguous death rattle action {id:?}")),
            Ok(index) if actions.get(index).resource_free_as(ActionKind::FollowUp) => Ok(index),
            _ => Err(format!(
                "death rattle action {id:?} must be a resource-free follow-up"
            )),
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
        self.turns.tier(point)
    }

    fn selectable_actions(
        &self,
        actor: UnitId,
    ) -> impl Iterator<Item = (ActionId, &'a Action)> + '_ {
        let actions = self.action_table(actor);
        actions
            .entries()
            .filter(move |(id, _)| !actions.choices.selections[id.0].request_only)
            .filter_map(move |(id, _)| {
                let selected = self.units[actor].menu_slot(id)?;
                Some((selected, actions.get(selected)))
            })
    }

    /// 按交权、本人招式的顺序列出本档动作槽。恢复已选动作时先按槽位定位，再复查资格。
    fn turn_slots(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        let rule = self.basic_enhancement(actor);
        let tier = self.turn_tier(point);
        let assist = self
            .assist_slots(actor, tier)
            .map(|(actor, action)| BoundOperation { actor, action })
            .filter(move |&op| {
                self.turn_choice(Some(actor), op) == TurnChoice::Assist
                    && !self.selection(op.actor, op.action).request_only
            });
        let own = self
            .selectable_actions(actor)
            .filter_map(move |(action, a)| {
                let op = BoundOperation { actor, action };
                let listed = match self.turn_choice(Some(actor), op) {
                    TurnChoice::Enhance => {
                        !self.units[actor].modifiers.restricted(Permission::Skill)
                    }
                    TurnChoice::Cancel => tier > 0,
                    TurnChoice::Assist => false,
                    TurnChoice::Cast => {
                        a.kind.is_turn_action()
                            && (rule.is_none() || a.kind != ActionKind::Basic || a.sp_cost == tier)
                    }
                };
                listed.then_some(op)
            });
        assist.chain(own)
    }

    /// 强化按钮按下一档普攻的实际资格开放。自动切档还要求策略愿意使用该普攻。
    fn turn_slot_available(
        &self,
        user: UnitId,
        point: DecisionPoint,
        op: BoundOperation,
        automatic: bool,
    ) -> Result<bool, String> {
        match self.turn_choice(Some(user), op) {
            TurnChoice::Cast | TurnChoice::Assist => {
                self.affordable_for(op.actor, op.action, user, CastMode::for_turn(point))
            }
            TurnChoice::Cancel => Ok(true),
            TurnChoice::Enhance => {
                let next = self.turn_tier(point).checked_add(1);
                for (action, basic) in self.selectable_actions(user) {
                    if basic.kind != ActionKind::Basic || Some(basic.sp_cost) != next {
                        continue;
                    }
                    let candidate = BoundOperation {
                        actor: user,
                        action,
                    };
                    if self.affordable(user, action, CastMode::for_turn(point))?
                        && (!automatic || self.automatic_choice(Some(user), &candidate)?)
                    {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    pub(super) fn turn_candidates(
        &self,
        actor: UnitId,
        point: DecisionPoint,
        automatic: bool,
    ) -> impl Iterator<Item = Result<BoundOperation, String>> + '_ {
        self.turn_slots(actor, point).filter_map(move |op| {
            op.eligible(self.turn_slot_available(actor, point, op, automatic))
        })
    }

    /// 暂无可选动作时，调度器可以先处理补充资源的请求。
    pub(super) fn has_turn_action(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Result<bool, String> {
        Ok(self
            .turn_candidates(actor, point, false)
            .next()
            .transpose()?
            .is_some())
    }

    /// 内部绑定操作转为公开操作位置。
    pub(super) fn public_operation(&self, op: BoundOperation) -> Operation {
        Operation {
            actor: self.observed_actor_index(op.actor),
            action: op.action.0,
        }
    }

    /// 公开操作来自本次决策的菜单，转换前已核对决策号、行动者和槽位。
    pub(super) fn bound_operation(&self, choice: session::CheckedOperation<'_>) -> BoundOperation {
        let op = choice.operation();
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
    ) -> impl Iterator<Item = Result<BoundOperation, String>> + '_ {
        let turns = actor
            .into_iter()
            .flat_map(move |i| self.turn_candidates(i, point, false));
        let ultimates = (point != DecisionPoint::ExtraTurn)
            .then(|| self.legal_ultimates(self.selection_permission()));
        turns.chain(ultimates.into_iter().flatten())
    }

    /// 先按面板筛选，再分配自动和手动操作权。放弃插入后重查自动项也沿用此顺序。
    fn legal_ultimates(
        &self,
        permission: InputPermission,
    ) -> impl Iterator<Item = Result<BoundOperation, String>> + '_ {
        self.field.ultimates().iter().filter_map(move |op| {
            let actor = op.actor;
            if !permission.allows_registration(self.rule_id(actor))
                || !self.can_act(actor)
                || self.pending.has_ultimate(actor)
            {
                return None;
            }
            let op = BoundOperation {
                actor,
                action: self.units[actor].menu_slot(op.action)?,
            };
            op.eligible(self.affordable(actor, op.action, CastMode::Normal))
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
    ) -> Result<bool, String> {
        let ultimates = self.legal_ultimates(self.selection_permission());
        Ok(BoundOperation::first_matching(ultimates, |op| {
            Ok(!self.declined_insert(*op, declined)
                && ((!automatic && !self.is_forced_operation(op))
                    || self.automatic_choice(None, op)?))
        })?
        .is_some())
    }

    /// 插入窗口仅队首的自动终结技可抢先执行。其余自动项留到手动放弃后重查。
    pub(super) fn prepare_manual_operations(
        &self,
        point: DecisionPoint,
        actor: Option<UnitId>,
        declined: &[(UnitId, &Action)],
        buffers: &mut DecisionBuffers,
    ) -> Result<ManualWindow, String> {
        let legal = &mut buffers.legal;
        legal.clear();
        let mut skipped = false;
        let automatic = self.player_control() || !self.rules().automatic_allies.is_empty();
        for op in self.legal_operations(point, actor) {
            let op = op?;
            if point == DecisionPoint::Insert && self.declined_insert(op, declined) {
                continue;
            }
            if !automatic || !self.is_forced_operation(&op) {
                legal.push(self.public_operation(op));
            } else if !self.automatic_choice(actor, &op)? {
                skipped = true;
            } else if point != DecisionPoint::Insert || legal.is_empty() {
                return Ok(ManualWindow::Forced(op));
            }
        }
        if point == DecisionPoint::ExtraTurn && self.player_control() && !legal.is_empty() {
            self.add_player_ultimates(legal, self.selection_permission(), |_| true)?;
        }
        // 通用会话保留空插入观测，玩家会话直接越过只能放弃的窗口。
        if legal.is_empty() && (self.player_control() || skipped || point != DecisionPoint::Insert)
        {
            Ok(ManualWindow::Pass)
        } else {
            Ok(ManualWindow::Await)
        }
    }

    /// 回合内准备动作生效后，后续选招沿用它的面板限制，直到本次行动完成。
    pub(super) fn preparation_permission(&self, actor: UnitId) -> InputPermission {
        let uses = self.turns.preparations();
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
        if !self.player_control() {
            return InputPermission::Open;
        }
        self.turns
            .selection_owner()
            .map_or(InputPermission::Open, |owner| {
                self.preparation_permission(owner)
            })
    }

    /// 额外回合与登记窗口共用玩家可选的终结技。登记时还要排除已选动作的执行者。
    pub(super) fn add_player_ultimates(
        &self,
        legal: &mut Vec<Operation>,
        permission: InputPermission,
        allowed: impl Fn(UnitId) -> bool,
    ) -> Result<(), String> {
        for op in self.legal_ultimates(permission) {
            let op = op?;
            if !self.is_forced_operation(&op) && allowed(op.actor) {
                legal.push(self.public_operation(op));
            }
        }
        Ok(())
    }

    pub(super) fn forced_insert(&self) -> Result<Option<BoundOperation>, String> {
        if !self.player_control() && self.rules().automatic_allies.is_empty() {
            return Ok(None);
        }
        let ultimates = self.legal_ultimates(self.selection_permission());
        BoundOperation::first_matching(ultimates, |op| {
            Ok(self.is_forced_operation(op) && self.automatic_choice(None, op)?)
        })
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
            if let Some(choices) = self.sequence_options(segment)? {
                choices.actions().for_each(push);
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

    /// 执行已授权的动作。挂起时仅保留意图，实付记录不能随会话分叉重放。
    fn cast_slot(&mut self, cast: AuthorizedCast<'a>) -> Result<CastStart, String> {
        let actor = cast.actor;
        self.begin_elation_borrow(actor, cast.mode, cast.definition.kind)?;
        let result = self.try_execute_action(cast);
        self.end_elation_borrow(actor);
        result
    }

    fn try_execute_action(&mut self, cast: AuthorizedCast<'a>) -> Result<CastStart, String> {
        let (actor, action, mode, target) = (cast.actor, cast.definition, cast.mode, cast.primary);
        self.run_cast(cast, |state| {
            match mode {
                CastMode::Controlled(_) if target == Some(actor) => {}
                CastMode::Controlled(owner) => {
                    state.apply_controlled_attack(actor, owner, action)?
                }
                _ => state.apply_attack_effects(actor, (&action.id).into(), &action.effects)?,
            }
            Ok(CastProgress::Complete)
        })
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
        let executor = self.execution_actor(actor);
        let (target, _) = self.bind_opening(actor, id, primary)?;
        self.record_resolution(Some(actor), &action.id)?;
        self.turns.record_preparation(action);
        self.with_bound_target(target, |state| {
            let receipt = state.settle_payment(actor, action, mode, None)?;
            trace!(
                state,
                "prepare_skill",
                actor,
                target,
                action.id.as_str(),
                f64::from(receipt.points)
            );
            receipt.notify(state, true, preparation.count_free_sp)?;
            if executor.same_instance(state) {
                state.apply_effects(actor, (&action.id).into(), &action.effects[1..])?;
            }
            Ok(())
        })
    }

    /// 现场选招和预选回合共用目标绑定、付款和分段选敌。
    fn cast_turn(&mut self, cast: AuthorizedCast<'a>) -> Result<CastStart, String> {
        let actor = cast.actor;
        let action = cast.source.slot().ok_or("missing turn action")?;
        let skill = cast.definition;
        let breath = self.action_table(actor).breath_sequence(action);
        if breath.is_none() && next_turn_selection(&skill.effects).is_none() {
            return self.cast_slot(cast);
        }
        let point = if cast.mode == CastMode::ExtraTurn {
            DecisionPoint::ExtraTurn
        } else {
            DecisionPoint::NormalTurn
        };
        let segment = Segment {
            actor,
            action,
            offset: 0,
            index: if breath.is_some() { 1 } else { 2 },
            turn: Some(point),
        };
        self.run_cast(cast, |state| {
            if breath.is_some() {
                state.advance_breath(segment, action)
            } else {
                state.advance_segments(segment, None)
            }
        })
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
        self.resume_cast(|state, mut segment| {
            let input = SegmentInput {
                slot: segment.action,
                submitted: target,
            };
            segment.index += 1;
            state.advance_segments(segment, Some(input))
        })
    }

    /// 一次遍历包括已提交的选人节点及其后缀。下一决策点只参与攻击收尾判定。
    fn advance_segments(
        &mut self,
        mut segment: Segment,
        mut input: Option<SegmentInput>,
    ) -> Result<CastProgress, String> {
        let actor = segment.actor;
        let skill = self.action_table(actor).get(segment.action);
        let turn = segment.turn.is_some();
        let mut from = if input.is_some() { segment.offset } else { 0 };
        loop {
            let search = from + usize::from(input.is_some());
            let next = if turn {
                next_turn_selection(&skill.effects[search..]).map(|n| search + n)
            } else {
                skill.next_target_segment(search)
            };
            let offset = next.unwrap_or(skill.effects.len());
            let (prefix, following) = skill.effects[from..].split_at(offset - from);
            self.apply_attack_chunk(actor, (&skill.id).into(), prefix, following, input.take())?;
            if following.is_empty() || !self.cast_is_current() {
                return Ok(CastProgress::Complete);
            }
            let effect = &skill.effects[offset];
            if turn {
                if let Effect::SelectNextEnemy { target } = *effect {
                    // 重选即使无人可选也结束首段。选队员只临时绑定接收者。
                    self.close_opening();
                    TargetPlan::enemy(target, true)?;
                }
                if !self.units[actor].alive() {
                    self.apply_attack_effects(actor, (&skill.id).into(), following)?;
                    return Ok(CastProgress::Complete);
                }
            }
            if self.units[actor].alive()
                && self
                    .segment_window(actor, segment.action, effect)
                    .candidates()
                    .next()
                    .is_some()
            {
                segment.offset = offset;
                return Ok(CastProgress::Waiting(segment));
            }
            // 只跳过当前选择。后续效果可能解除禁选或让其他目标入场。
            if matches!(effect, Effect::SelectNextEnemy { .. }) {
                self.commit_primary(PrimaryChoice(None));
            }
            // 无人可选时跳过该段，仍执行后续清理和动作结束事件。
            from = offset + 1;
            segment.index += 1;
        }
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

    /// 复制窗口先于付款。助战由交权者和登记者共同确定本次施放。
    fn can_copy_action(&self, actor: UnitId, id: ActionId, mode: CastMode) -> bool {
        self.listeners.observes(BattleEvent::BeforeActionCopy)
            && matches!(
                mode,
                CastMode::Normal | CastMode::ExtraTurn | CastMode::ExtraSkill { .. }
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
        let actor = active.actor();
        let action = active.definition;
        self.commit_primary(PrimaryChoice(None));
        self.current_action = None;
        if !active.executor.living(self)
            || !self.can_use_slot(
                BoundOperation { actor, action: id },
                action,
                Admission::Recast(active.payment_mode()),
            )?
        {
            return Ok(false);
        }
        // 当前动作决定默认选敌、效果目标和随机重选所在的阵列。
        self.current_action = Some(*active);
        let Some(target) = locked else {
            return Ok(true);
        };
        let chosen = self.select_primary(
            actor,
            id,
            PrimaryBinding::Recast {
                locked: target,
                mode: active.mode,
            },
        )?;
        self.commit_primary(PrimaryChoice(chosen));
        // 复制窗口和副本都可能使原目标失效。后段才用到的中心留给对应选人点。
        if self.bound_target().is_none() && self.selection(actor, id).opening.required() {
            self.current_action = None;
            return Ok(false);
        }
        Ok(true)
    }

    /// 分段终结技只在原动作开始后进入选段流程。
    fn try_begin_action(&mut self, cast: AuthorizedCast<'a>) -> Result<CastStart, String> {
        let actor = cast.actor;
        let action = cast.definition;
        let source = cast.source;
        let mode = cast.mode;
        let slot = source.slot();
        let (profile, event_name) = self.resolve_profile(actor, action, source);
        let active = ActiveAction {
            spent_sp: false,
            copy: CopyState::Original,
            executor: self.cast_executor(actor, source.summon_cast()),
            source,
            profile,
            event_name,
            kind: action.kind,
            mode,
            definition: action,
        };
        self.current_action = (!self.is_opening_event(actor)).then_some(active);
        self.commit_primary(PrimaryChoice(cast.primary));
        let mut trace_target = cast.trace_target;
        let mut opening = cast.opening;
        if let Some(id) = slot.filter(|&id| {
            self.can_copy_action(actor, id, mode)
                && self
                    .bound_target()
                    .is_none_or(|i| self.is_primary_enemy(actor, i))
        }) {
            let mut locked = self.bound_target();
            let result = self.dispatch(
                BattleEvent::BeforeActionCopy,
                Some(actor),
                Some((&action.id).into()),
            );
            let window = self.current_action.take();
            result?;
            // 首次施放前复查资格。副本已出手时，原动作失效只跳过原动作。
            let first = if window.is_some_and(|a| a.copy == CopyState::Requested) {
                ActiveAction {
                    copy: CopyState::Copied,
                    ..active
                }
            } else {
                active
            };
            let cancelled = if !self.can_start_action() {
                self.commit_primary(PrimaryChoice(None));
                Some(CastStart::OutOfBudget)
            } else if !self.revalidate_enemy_cast(&first, id, locked)? {
                Some(CastStart::Invalidated(locked))
            } else {
                None
            };
            if let Some(reason) = cancelled {
                opening.record_start(self, actor);
                return Ok(reason);
            }
            if first.is_copy() {
                locked = self.bound_target();
                let copied = std::mem::take(&mut opening);
                opening.origin = copied.origin.clone();
                self.start_cast(first, locked, copied)?;
                self.run_cast_part(actor, action, None, |state| {
                    state.apply_attack_effects(actor, (&action.id).into(), &action.effects)?;
                    Ok(CastProgress::Complete)
                })?;
                // 原动作施放时由 start_cast 重置续选。若原动作失效，保留副本给本回合的续选。
                if !matches!(mode, CastMode::Normal | CastMode::ExtraTurn) {
                    self.turns.clear_reselection();
                }
                if !self.can_start_action() || !self.revalidate_enemy_cast(&active, id, locked)? {
                    return Ok(CastStart::CopyOnly);
                }
                trace_target = locked;
            }
            if self.bound_target() != locked {
                trace_target = self.bound_target();
            }
        }
        self.start_cast(active, trace_target, opening)?;
        Ok(CastStart::Started)
    }

    fn start_cast(
        &mut self,
        active: ActiveAction<'a>,
        _primary_target: Option<UnitId>,
        opening: CastOpening<'a>,
    ) -> Result<(), String> {
        let actor = active.actor();
        let action = active.definition;
        let mode = active.payment_mode();
        self.turns.clear_reselection();
        self.current_action = (!self.is_opening_event(actor)).then_some(active);
        self.cast_serial += 1;
        self.open_skill_snapshot(actor, opening.origin.clone());
        self.attack.begin_cast(actor);
        if let Some(selection) = action.preselection {
            let (targets, frame) =
                self.select_group(actor, action.lifecycle_name().into(), selection)?;
            self.freeze_group(targets.as_slice(), frame);
        }
        let receipt = self.settle_payment(actor, action, mode, opening.assist)?;
        opening.record_start(self, actor);
        if let Some(active) = &mut self.current_action {
            active.spent_sp = receipt.points > 0;
        }
        // 时刻中的连续施放共享一次独立轴行动预算。
        if mode != CastMode::Moment || self.independents.moment_damage.is_none() {
            self.record_resolution(Some(actor), &action.id)?;
            self.actions += 1;
        }
        let origin = action.lifecycle_name().into();
        self.open_action_events(actor.into(), origin, |state, acting| {
            receipt.notify(state, acting, false)
        })?;
        #[cfg(feature = "diagnostics")]
        self.emit(
            "action",
            self.execution_source(actor, active.source.summon()),
            _primary_target.map(Source::Unit),
            Some(&action.id),
            TraceData::Action(actor, action.kind),
        );
        self.current_summon = active.source.summon_cast();
        self.character_cast(actor, action)
    }
}
