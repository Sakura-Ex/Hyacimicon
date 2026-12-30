//! 按输入顺序执行效果树并限制递归和工作量。
mod ability;
mod advance;
mod after_hit;
pub(super) use after_hit::HitTask;
mod attack;
mod breaks;
pub(super) use breaks::status_id as break_status_id;
use breaks::Reduction;
mod context;
mod control;
mod death;
pub(super) use control::DeathProtection;
pub(super) use death::{DeathRecord, DeferredDeaths};
mod health;
mod hits;
#[cfg(all(test, feature = "diagnostics"))]
mod identity_tests;
mod participants;
mod status;
use context::AttackIdentity;
pub(super) use context::{
    DamageReport, EventContext, EventLimits, EventResult, HitType, Source, SourceScope,
};
mod events;
mod expiry;
mod notifications;
mod removal;
pub(super) use removal::StatusBatch;
mod unit_actions;
pub(super) use unit_actions::SkillAttack;
mod values;
mod weakness;

use super::combat::{DamageRoll, DamageSequence, DotTrigger};
use super::operations::{BounceTargets, TargetPlan, TargetValidity, Targets};
use super::resolution_batch::ResolutionBatch;
use super::*;
use hits::ElationHit;
pub(super) use participants::Participants;

/// 在进入节点时固定来源和目标。批次内每次执行各有自己的事件身份。
struct ScriptEvent {
    identity: AttackIdentity,
    target: Option<UnitId>,
    kind: EffectKind,
}

impl ScriptEvent {
    fn dispatch<F: DamageFormula>(
        &self,
        state: &mut State<'_, F>,
        action: EffectOrigin<'_>,
        event: BattleEvent,
    ) -> Result<(), String> {
        let context = EventContext {
            source: Some(self.identity.source),
            target: self.target,
            change: EventResult::Effect(self.kind),
        };
        state.dispatch_event(
            event,
            Some(self.identity.subject),
            Some(action),
            None,
            context,
        )
    }
}

const MAX_REPEATS: u32 = 10_000;
const ONE_STACK: &crate::expression::Expression =
    &crate::expression::Expression::Constant { value: 1. };

impl<'a, F: DamageFormula> State<'a, F> {
    fn deploy_single_use_summon(
        &mut self,
        owner: UnitId,
        action: EffectOrigin<'_>,
        immediate: bool,
    ) -> Result<(), String> {
        let mut template = None;
        for (index, summon) in self.summons.iter().enumerate() {
            let axis = summon.axis;
            if self.axes[axis].unit() != owner
                || Some(summon.action.id.as_str()) != action.action()
                || !summon.action.is_single_use_summon()
            {
                continue;
            }
            template = Some(SummonId(index));
            if immediate {
                break;
            }
            if self.axes[axis].dormant {
                self.set_summon_active(index, owner, true);
                return Ok(());
            }
        }
        let summon = template.ok_or_else(|| format!("missing single-use summon {action:?}"))?;
        self.enqueue_summon(owner, summon, state::TargetPolicy::Normal)
    }

    fn enqueue_summon(
        &mut self,
        owner: UnitId,
        summon: SummonId,
        target_policy: state::TargetPolicy,
    ) -> Result<(), String> {
        self.enqueue(Pending {
            actor: owner,
            summon: Some(summon),
            kind: RequestKind::FollowUp,
            action: Some(ActionId(0)),
            primary_target: None,
            target_policy,
        })
    }

    pub(super) fn accepts_advance(&self, unit: UnitId) -> bool {
        let holder = &self.units[unit];
        holder.axis.is_none_or(|i| self.axes[i].speed > 0.)
            && !holder.modifiers.restricted(Permission::ReceiveAdvance)
    }

    pub(in crate::engine) fn allows_advance(&self, actor: UnitId, target: Option<UnitId>) -> bool {
        if let Some(i) = target {
            let unit = &self.units[i];
            if !self.accepts_advance(i)
                || (actor != i && unit.modifiers.restricted(Permission::ExternalAdvance))
            {
                return false;
            }
            if actor == i || self.units[actor].ally != unit.ally {
                return true;
            }
        }
        let owner = self.memosprite_owner_or_self(actor);
        !self.units[owner]
            .modifiers
            .restricted(Permission::AdvanceOthers)
            || target.is_some_and(|i| owner == self.memosprite_owner_or_self(i))
    }

    fn set_summon_active(&mut self, index: usize, owner: UnitId, active: bool) {
        let axis = self.summons[index].axis;
        if self.axes[axis].dormant != active {
            return;
        }
        self.axes[axis].remaining = DISTANCE;
        self.axes[axis].next_shift = 0.;
        if active {
            self.axes[axis].dormant = false;
            trace!(self, "summon_spawn", TraceAxis(axis), owner);
        } else {
            self.dismiss_summon(index, owner);
        }
    }

    /// 休眠模板只清除本次召唤获得的加速和同刻排期。自然退场保留行动条的结算进度。
    fn dismiss_summon(&mut self, index: usize, _owner: UnitId) {
        let summon = &mut self.summons[index];
        let axis = summon.axis;
        summon.speed_links.clear();
        self.axes[axis].dormant = true;
        self.axes[axis].speed = summon.base_speed;
        self.ready_group.retain(|&i| i != axis);
        trace!(self, "summon_despawn", TraceAxis(axis), _owner);
    }

    fn self_summon(&self, target: Target) -> Option<SummonId> {
        self.current_summon.filter(|_| target == Target::SelfUnit)
    }
    fn is_turn_axis(&self, axis: usize) -> bool {
        self.turn.map(state::NaturalTurn::axis) == Some(axis)
    }
    fn effect_axis(&self, recipient: UnitId, target: Target) -> Option<usize> {
        self.self_summon(target)
            .map(|i| self.summons[i.0].axis)
            .or(self.units[recipient].axis)
    }
    /// 独立响应从触发处读取目标。响应内的重选只供这一组效果使用。
    pub(in crate::engine) fn apply_response_effects(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.with_callback_targets(|state| state.apply_effects(actor, action, effects))
    }

    /// 顺序执行每个子效果，保留单效果入口的计数和递归限制。
    pub(super) fn apply_effects(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        let mut paired = false;
        self.for_each_active(actor, effects.iter().enumerate(), |state, (i, effect)| {
            if std::mem::take(&mut paired) {
                return Ok(());
            }
            if matches!(effect, Effect::AttackInstance { .. })
                && matches!(
                    effects.get(i + 1),
                    Some(Effect::LinkedAttackInstance { .. })
                )
            {
                paired = true;
                return state.joint_attack(actor, action, &effects[i..i + 2]);
            }
            state.apply_effect(actor, action, effect)
        })
    }

    fn joint_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        let saved = self.joint_damage.replace((self.event_depth, Vec::new()));
        let result = self.for_each_active(actor, effects, |state, effect| {
            state.apply_effect(actor, action, effect)
        });
        self.joint_damage = saved;
        result
    }

    pub(in crate::engine) fn target_scope(
        &self,
        primary: Option<UnitId>,
        target_index: usize,
    ) -> state::TargetFrame {
        state::TargetFrame {
            primary,
            awaiting_opening: primary.is_none()
                && self.controlled_opening.pending()
                && self.event_depth == 0,
            from_primary: false,
            include_pending_death: false,
            anchor: primary.and_then(|i| self.units[i].position),
            target_index,
            selection_count: None,
            hit_index: None,
            bounce: None,
        }
    }

    /// 显式引用当前目标时沿用选人序号和中心。重新选人时独立编号。
    fn selected_frame(
        &self,
        selector: Target,
        primary: Option<UnitId>,
        target_index: usize,
    ) -> state::TargetFrame {
        let mut frame = self
            .target_context
            .frame
            .filter(|_| selector == Target::ContextTarget)
            .unwrap_or_else(|| self.target_scope(primary, target_index));
        frame.from_primary |= selector == Target::AbilityTarget;
        frame
    }

    /// 队友仅在本次攻击的直接收尾回调中共享名单。嵌套附伤也可能携带原攻击编号。
    fn attack_recipients(&self, actor: UnitId, effect: &Effect) -> Result<&[UnitId], String> {
        let frame = &self.attack;
        let finished = frame.finished_len.map(|len| &frame.targets[..len]);
        if frame.owner == Some(actor) {
            // 攻击者随机改选时可选中收尾回调追加命中的单位。
            return Ok(match effect {
                Effect::RetargetAttackRandom { .. } => &frame.targets,
                _ => finished.unwrap_or(&frame.targets),
            });
        }
        self.finished_attack_recipients(actor)
            .ok_or_else(|| "attack target list does not belong to callback owner".into())
    }

    pub(super) fn finished_attack_hit_enemy(&self, actor: UnitId) -> bool {
        self.finished_attack_recipients(actor)
            .is_some_and(|targets| {
                targets
                    .iter()
                    .any(|&i| self.units[i].ally != self.units[actor].ally)
            })
    }

    fn ally_attack_hit_enemy(&self, actor: UnitId) -> bool {
        self.attack.owner != Some(actor) && self.finished_attack_hit_enemy(actor)
    }

    /// 攻击者和同侧监听者共用直接收尾时冻结的前缀，排除回调内临时追加的命中。
    pub(super) fn finished_attack_recipients(&self, actor: UnitId) -> Option<&[UnitId]> {
        let source = self.event.source.and_then(Source::unit)?;
        if self.attack.owner != Some(source) || self.units[source].ally != self.units[actor].ally {
            return None;
        }
        self.finished_hit_list()
    }

    fn finished_hit_list(&self) -> Option<&[UnitId]> {
        let frame = &self.attack;
        let len = frame.finished_len?;
        let EventResult::Attack(attack) = self.event.change else {
            return None;
        };
        (self.event_depth == frame.depth + 1
            && frame
                .snapshot
                .is_some_and(|current| current.id == attack.id))
        .then_some(&frame.targets[..len])
    }

    /// 真伤按已选名单逐人结算，先前的回调可能让后续目标退场。
    fn resolve_true_damage_targets(
        &mut self,
        source: Source,
        action: EffectOrigin<'_>,
        targets: Targets,
        amount: f64,
    ) -> Result<(), String> {
        for victim in targets {
            if self.can_hit(victim) {
                self.resolve_true_damage(source, victim, action, amount)?;
            }
        }
        Ok(())
    }

    /// 逐人结算可能触发回调的效果。名单在入口固定，目标存活与搭档资格按轮次检查。
    pub(in crate::engine) fn for_each_effect_target(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        mut run: impl FnMut(&mut Self, UnitId) -> Result<(), String>,
    ) -> Result<(), String> {
        let targets = self.targets(actor, action, target)?;
        self.for_each_active(actor, targets, |state, i| {
            if state.units[i].alive() {
                run(state, i)?;
            }
            Ok(())
        })
    }

    fn apply_selected_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        mut targets: Targets,
        frame: state::TargetFrame,
        effects: &[Effect],
    ) -> Result<(), String> {
        let mut advance = advance::selected_advance(effects)
            .map(|effect| self.advance_batch(effect, self.advance_order(effect)))
            .transpose()?;
        let mut ends = ResolutionBatch::default();
        let validity = if advance.is_some() {
            TargetValidity::Living
        } else if frame.include_pending_death {
            TargetValidity::IncludingPending
        } else {
            TargetValidity::Impact
        };
        let saved = self.attack.guard_candidate;
        self.attack.guard_candidate =
            self.guard_candidate(actor, Target::AllEnemies, targets.as_mut_slice());
        let occurrences = targets.occurrences(frame);
        let result = self.for_each_active(actor, occurrences, |state, occurrence| {
            let target = occurrence.target;
            if validity.accepts(state, target) {
                let frame = occurrence.frame;
                occurrence.apply(state, |state| {
                    if let Some(batch) = &mut advance {
                        state.with_script_step(actor, action, &effects[0], |s, end| {
                            // 开始回调可能撤下当前接收者，跳过的命中没有结束通知。
                            if !s.units[target].alive() {
                                return Ok(());
                            }
                            s.advance_recipient(actor, action, target, frame.target_index, batch)?;
                            s.finish_effect(false)?;
                            if let Some(event) = end {
                                ends.record((occurrence, event));
                            }
                            Ok(())
                        })
                    } else {
                        state.apply_effects(actor, action, effects)
                    }
                })?;
            }
            Ok(())
        });
        let result = result.and_then(|()| {
            let Some(batch) = advance else { return Ok(()) };
            // 先提交全批排期和后置状态。结束回调各自使用原来的选人位置，另起的拉条独立生效。
            self.finish_advance_batch(actor, action, batch)?;
            ends.commit(self, |state, pending| {
                for (occurrence, event) in pending {
                    occurrence.apply(state, |s| event.dispatch(s, action, Effect::END))?;
                }
                Ok(())
            })
        });
        self.attack.guard_candidate = saved;
        result
    }

    /// 空名单分支能读取外层目标和序号，分支内重选与逐人子效果一样只在本次执行中生效。
    fn apply_empty_selection(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.with_target_context(self.target_context, |state| {
            state.apply_effects(actor, action, effects)
        })
    }

    /// 为新选中的目标建立独立序号。
    pub(in crate::engine) fn apply_to_context_target(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: UnitId,
        target_index: usize,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.with_target_scope(
            target,
            self.target_scope(self.bound_target, target_index),
            |state| state.apply_effects(actor, action, effects),
        )
    }

    /// 执行一个效果节点并维护当前递归深度和执行量。
    pub(super) fn apply_effect(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        let affects_speed = matches!(
            effect,
            Effect::AddModifier { .. }
                | Effect::ApplyModifier { .. }
                | Effect::ImplantRandomWeakness { .. }
                | Effect::TransferModifier { .. }
                | Effect::RedistributeModifier { .. }
                | Effect::AddModifierStacks { .. }
                | Effect::RemoveModifier { .. }
                | Effect::RemoveDots { .. }
                | Effect::RevokeModifier { .. }
                | Effect::SetHpFraction { .. }
                | Effect::ResetHpLoss { .. }
                | Effect::Speed { .. }
                | Effect::SetLocalVariable { .. }
                | Effect::SetDynamicValue { .. }
                | Effect::DispelMatching {
                    count_key: Some(_),
                    ..
                }
                | Effect::DispelWith {
                    count_key: Some(_),
                    ..
                }
                | Effect::SetModifierDynamicValue { .. }
                | Effect::SetModifierDynamicValueIfDefined { .. }
                | Effect::SpendPunchlines { .. }
                | Effect::RandomInteger { .. }
                | Effect::SetScopedDynamicValue { .. }
                | Effect::AddAbility { .. }
                | Effect::RemoveAbility { .. }
                | Effect::WithAttachedAbility { .. }
                | Effect::WithDynamicScope { .. }
        );
        if self.controlled_opening.pending() && self.event_depth == 0 {
            self.bind_controlled_opening(actor, action, effect)?;
        }
        let advance_order = self.advance_order(effect);
        self.script_step(actor, action, effect, affects_speed, |state| {
            // 即时持续伤害和引爆沿用父攻击的累计值，命中别名从本次监听器开始。
            if state.attack.depth != state.event_depth
                && matches!(
                    effect,
                    Effect::InstantDot { .. }
                        | Effect::DynamicInstantDot { .. }
                        | Effect::FormulaDamage {
                            attack_type: AttackType::Dot,
                            ..
                        }
                        | Effect::Detonate { .. }
                        | Effect::DetonateRandom { .. }
                )
            {
                return state.with_damage_context(Default::default(), |state| {
                    state.damage_context.begin_attack();
                    state.resolve_effect(actor, action, effect, advance_order)
                });
            }
            state.resolve_effect(actor, action, effect, advance_order)
        })
    }

    /// 已绑定的控制或额外回合状态同样触发监听和速度同步。
    pub(super) fn apply_bound_modifier(
        &mut self,
        owner: UnitId,
        key: ModifierId,
        target: Target,
    ) -> Result<(), String> {
        self.effect_step(true, |state| {
            state.add_modifier(
                owner,
                state.modifier_index[key].name.into(),
                key,
                ONE_STACK,
                target,
            )
        })
    }

    /// 一个脚本节点包住自己的同步子任务。内部切换攻击帧沿用本次执行。
    pub(super) fn script_step(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        affects_speed: bool,
        apply: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.with_script_step(actor, action, effect, |state, end| {
            apply(state)?;
            state.finish_effect(affects_speed)?;
            if let Some(event) = end {
                event.dispatch(state, action, Effect::END)?;
            }
            Ok(())
        })
    }

    /// 开始响应可以中断连携。进入执行后，调用方在同步工作成功提交时发布结束通知。
    fn with_script_step(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        run: impl FnOnce(&mut Self, Option<ScriptEvent>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.counted_effect(|state| {
            if !state.listeners.observes_any([Effect::START, Effect::END]) {
                return run(state, None);
            }
            let event = ScriptEvent {
                identity: state.attack_identity(actor),
                target: state
                    .target_context
                    .target
                    .or(state.event.target)
                    .or(state.bound_target),
                kind: effect.kind(),
            };
            if state.listeners.observes_effect(Effect::START, event.kind) {
                event.dispatch(state, action, Effect::START)?;
                if state.is_linked_actor(actor) && !state.can_act(actor) {
                    return Ok(());
                }
            }
            let end = state
                .listeners
                .observes_effect(Effect::END, event.kind)
                .then_some(event);
            run(state, end)
        })
    }

    pub(super) fn effect_step(
        &mut self,
        affects_speed: bool,
        apply: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.counted_effect(apply)?;
        self.finish_effect(affects_speed)
    }

    fn counted_effect(
        &mut self,
        apply: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.effect_depth == 0 {
            self.effect_steps = 0;
        }
        if self.effect_depth >= Effect::MAX_DEPTH || self.effect_steps >= 100_000 {
            return Err("runtime effect budget exceeded".into());
        }
        self.effect_depth += 1;
        self.effect_steps += 1;
        let result = apply(self);
        self.effect_depth -= 1;
        result
    }

    /// 子效果开始前，监听资格和行动轴都应反映已写入的状态。
    fn finish_effect(&mut self, affects_speed: bool) -> Result<(), String> {
        self.refresh_ordered()?;
        if affects_speed
            && (!self.speed_targets.is_empty()
                || self.summons.iter().any(|s| !s.speed_links.is_empty()))
        {
            self.sync_speeds()?;
        }
        self.sync_attribute_peaks()
    }

    /// 变身暂离的本人仍保留状态。归零后到判定无法战斗前，也能记录自身损失。
    fn keeps_self_state(&self, actor: UnitId) -> bool {
        self.units[actor].pending_zero && self.event.target == Some(actor)
            || self.away_during_form(actor)
    }

    fn state_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        if target == Target::SelfUnit && self.keeps_self_state(actor) {
            return Ok(Targets::one(actor));
        }
        self.targets(actor, action, target)
    }

    /// 同段归零的响应者在自己损血或施救时仍可消耗自身次数和状态。
    fn pending_responder(&self, actor: UnitId) -> bool {
        self.units[actor].pending_zero_on_field()
            && match self.reaction {
                Some(Reaction::HpLoss { recipient }) => recipient == actor,
                Some(Reaction::Prevention { .. } | Reaction::HpGuardCheck) => true,
                _ => false,
            }
    }

    /// 损血和保命回调可直接对本次待结算的零血单位做概率判定。
    fn pending_chance_target(&self, actor: UnitId, target: Target) -> Option<UnitId> {
        let Some(Reaction::HpLoss { recipient } | Reaction::Prevention { recipient, .. }) =
            self.reaction
        else {
            return None;
        };
        let selected = match target {
            Target::SelfUnit => actor,
            Target::ActionCaster => self.action_caster()?,
            Target::EventTarget => self.event.target?,
            Target::ContextTarget => self.target_context.target?,
            _ => return None,
        };
        (selected == recipient && self.units[recipient].pending_zero).then_some(recipient)
    }

    /// 循环和按实例驱散都在入口读取一次上限。
    fn bounded_count(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        count: &crate::expression::Expression,
        operation: &str,
    ) -> Result<u32, String> {
        let count = self.effect_value(actor, action, count)?;
        if !(0.0..=f64::from(MAX_REPEATS)).contains(&count) || count.fract() != 0.0 {
            return Err(format!("{operation} count must be an integer in 0..10000"));
        }
        Ok(count as u32)
    }

    /// 分段选择和监听攻击已进入当前节点，沿用该节点的执行次数和起止通知。
    pub(super) fn apply_effect_inner(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        self.resolve_effect(actor, action, effect, self.advance_order(effect))
    }

    /// 按效果分支修改资源、属性、变量或排队请求。
    fn resolve_effect(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        advance_order: Vec<advance::ReadyAxis>,
    ) -> Result<(), String> {
        if !self.attack.is_current(actor, self.event_depth) && effect.semantics().starts_attack() {
            return self.attack_scope(actor, action, attack::Scope::Listener(effect));
        }
        use crate::model::Effect::*;
        use resources::ResourceOrigin::{FixedEffect, RegularEffect};
        match *effect {
            PendingTask {
                ref source,
                ref pointer,
                ref kind,
            } => {
                return Err(format!("pending script task {source}#{pointer} ({kind})"));
            }
            GuardAttackTarget => {
                if !matches!(self.reaction, Some(Reaction::Guard)) {
                    return Err("guard requires before_front_character_damage".into());
                }
                self.attack.guarded_target = self.event.target;
            }
            PreventDeathByHealer { ratio, flat } => {
                self.prevent_death_by_healer(actor, action, ratio, flat)?
            }
            PreventDeathHeal { fraction } => self.prevent_death_heal(action, fraction, false)?,
            PreventDeathHealBeforeDispel { fraction } => {
                self.prevent_death_heal(action, fraction, true)?
            }
            PreventDeathHealPoints {
                ref amount,
                dispel_after,
            } => self.prevent_death_heal_points(actor, action, amount, dispel_after)?,
            RedistributeModifier { ref id, from_exit } => {
                self.redistribute_modifier(actor, action, id, from_exit)?;
            }
            TransferModifier { ref id, target } => {
                self.transfer_modifier(actor, action, id, target)?;
            }
            TrueDamage { ref amount, .. } | EventSourceTrueDamage { ref amount } => {
                let amount = nonnegative(self.effect_value(actor, action, amount)?, "true damage")?;
                if amount > 0. {
                    let (source, target) = if let TrueDamage { target, .. } = effect {
                        (self.attack_identity(actor).source, *target)
                    } else {
                        (
                            self.event.source.ok_or("missing damage source")?,
                            Target::EventTarget,
                        )
                    };
                    let targets = self.impact_targets(actor, action, target)?;
                    self.resolve_true_damage_targets(source, action, targets, amount)?;
                }
            }
            MaxHpTrueDamage { target, ratio } => {
                self.true_damage_attack(actor, action, target, Some(ratio))?;
            }
            FixedDamage { target } => {
                self.true_damage_attack(actor, action, target, None)?;
            }
            DeploySingleUseSummon {
                action: ref id,
                immediate,
            } => self.deploy_single_use_summon(actor, id.into(), immediate)?,
            ResumeSummon => {
                let mut active = self.summons.iter().enumerate().filter(|(_, summon)| {
                    let axis = &self.axes[summon.axis];
                    axis.unit() == actor
                        && axis.active(&self.units)
                        && !summon.action.is_single_use_summon()
                });
                if let Some((index, _)) = active.next() {
                    if active.next().is_some() {
                        return Err("resume requires one active permanent summon".into());
                    }
                    self.enqueue_summon(actor, SummonId(index), state::TargetPolicy::ResumeSummon)?;
                }
            }
            ControlSummon {
                ref id,
                active,
                immediate,
            } => {
                let index = self
                    .summons
                    .iter()
                    .position(|summon| {
                        let axis = &self.axes[summon.axis];
                        axis.unit() == actor && axis.named(id)
                    })
                    .ok_or_else(|| format!("unknown controlled summon {id}"))?;
                if !self.summons[index].controlled {
                    return Err(format!("summon {id} is not controllable"));
                }
                self.set_summon_active(index, actor, active);
                if immediate && active {
                    self.enqueue_summon(actor, SummonId(index), state::TargetPolicy::Normal)?;
                }
            }
            DismissSummon => {
                let i = self.current_summon.ok_or("dismiss requires a summon")?;
                let axis = self.summons[i.0].axis;
                // 插入的即时副本借用动作，保留场上同类召唤物的自然回合。
                if self.is_turn_axis(axis) {
                    self.dismiss_summon(i.0, actor);
                }
            }
            PerformerArea { technique } => {
                self.unit_attack(actor, action, SkillAttack::Area { technique })?
            }
            PerformerSequence => self.unit_attack(actor, action, SkillAttack::Sequence)?,
            GainPunchlines { amount } => self.gain_punchlines(Some(actor), action, amount)?,
            GainDynamicPunchlines { ref amount } => {
                let gain = self.effect_value(actor, action, amount)?;
                self.gain_punchlines(Some(actor), action, gain)?;
            }
            SpendPunchlines { amount, ref result } => {
                let paid = self.punchlines().floor().min(f64::from(amount));
                self.spend_punchlines(paid);
                self.write_dynamic_value(actor, actor, result, paid)?;
            }
            ExtraMoment { punchlines } => {
                if !punchlines.is_finite() || punchlines < 0. || self.rules().aha_moment.is_none() {
                    return Err("invalid extra moment".into());
                }
                self.independents.extra_moments.push_back(punchlines);
            }
            GainBanger { amount } => self.gain_banger(actor, amount)?,
            GiveBanger { target, amount } => {
                self.for_each_effect_target(actor, action, target, |state, i| {
                    state.gain_banger(i, amount)
                })?;
            }
            RequestElation {
                target,
                punchlines,
                promoted_multiplier,
                promoted_share,
            } => {
                self.for_each_effect_target(actor, action, target, |state, i| {
                    state.request_elation(actor, i, punchlines, promoted_multiplier, promoted_share)
                })?;
            }
            CopyAction => self.request_action_copy()?,
            ReplayUltimateOrExtraTurn => self.replay_ultimate_or_extra_turn()?,
            ElationAdditionalDamage {
                element,
                ratio,
                target,
                highest_banger,
            } => {
                check_nonnegative(ratio, "invalid elation additional ratio")?;
                let points = if highest_banger {
                    self.highest_banger()
                } else {
                    self.banger(actor)
                };
                let hit = ElationHit::Additional { ratio, points };
                self.elation_hit(actor, action, element, hit, target)?;
            }
            SplitElationDamage { element, ratio } => {
                check_nonnegative(ratio, "invalid split elation ratio")?;
                self.split_elation(actor, action, element, |_| Ok(ratio))?;
            }
            DynamicSplitElationDamage { element, ref ratio } => {
                self.split_elation(actor, action, element, |state| {
                    nonnegative(state.effect_value(actor, action, ratio)?, "elation ratio")
                })?;
            }
            BoostMomentSpeed { amount } => self.boost_moment_speed(amount)?,
            AdvanceMoment { fraction } => {
                if !(0.0..=1.).contains(&fraction) {
                    return Err("invalid moment advance".into());
                }
                if !self.allows_advance(actor, None) {
                    return Ok(());
                }
                let index = self
                    .axes
                    .iter()
                    .position(|axis| {
                        axis.named(MOMENT_AXIS) && matches!(axis.kind, AxisKind::Independent(_))
                    })
                    .ok_or("missing moment axis")?;
                if fraction > 0. {
                    let ready = self.ready_position(index);
                    let axis = &mut self.axes[index];
                    axis.remaining = (axis.remaining - DISTANCE * fraction).max(0.);
                    self.prioritize_advanced(ready.into_iter().collect());
                }
                #[cfg(feature = "diagnostics")]
                self.emit(
                    "advance",
                    actor,
                    Some(Source::Axis(index)),
                    Some(action.label()),
                    TraceData::Value(Some(self.axes[index].remaining)),
                );
            }
            EmanatorDamage { ratio } => {
                check_nonnegative(ratio, "invalid emanator ratio")?;
                if let Some((source, element, alias)) = self.emanator_hit()? {
                    self.attack_type_aliases
                        .push((source, AttackType::Elation, alias));
                    let hit = ElationHit::Additional {
                        ratio,
                        points: self.elation_points(source),
                    };
                    let source = Participants::delegated(actor, source);
                    let result = self.elation_hit(source, action, element, hit, Target::AllEnemies);
                    self.attack_type_aliases.pop();
                    result?;
                }
            }
            ElationDamage {
                element,
                ratio,
                target,
            } => {
                check_nonnegative(ratio, "invalid elation ratio")?;
                if self.ensure_attack(actor, action)? {
                    self.elation_hit(actor, action, element, ElationHit::Attack(ratio), target)?;
                }
            }
            ElationDamageBy {
                element,
                ratio,
                target,
                additional,
                ..
            } => {
                check_nonnegative(ratio, "invalid elation ratio")?;
                if let Some(source) = self.damage_source(actor, action, effect)? {
                    self.bind_effect_primary(actor, action, target)?;
                    let hit = ElationHit::by_source(ratio, additional);
                    self.elation_hit(source, action, element, hit, target)?;
                }
            }
            DynamicElationDamage {
                element,
                ref ratio,
                target,
                additional,
                ..
            } => {
                if let Some(source) = self.damage_source(actor, action, effect)? {
                    let ratio =
                        nonnegative(self.effect_value(actor, action, ratio)?, "elation ratio")?;
                    self.bind_effect_primary(actor, action, target)?;
                    let element = self.resolve_hit_element(source, action, element)?;
                    let hit = ElationHit::by_source(ratio, additional);
                    self.elation_hit(source, action, element, hit, target)?;
                }
            }
            SplitMomentDamage { ratio } => {
                let (total, ratio) = if let Some(cast) = self.independents.active_elation {
                    cast.split.unwrap_or((0., ratio))
                } else {
                    (
                        self.independents
                            .moment_damage
                            .ok_or("damage split outside moment")?,
                        ratio,
                    )
                };
                check_nonnegative(ratio, "invalid moment share")?;
                let mut targets = self.impact_targets(actor, action, Target::AllEnemies)?;
                let count = targets.as_mut_slice().len();
                if let Some(share) = AhaMoment::split_damage(total, ratio, count) {
                    let amount = finite(share, "moment share")?;
                    self.resolve_true_damage_targets(actor.into(), action, targets, amount)?;
                }
            }
            SetSharedPhaseThreshold { ref key, threshold } => {
                self.set_phase_threshold(key, threshold)?
            }
            SetSharedPhase { ref key, active } => self.set_shared_phase(key, active)?,
            Linked { event } => Links::dispatch(self, LinkEvent::Signal(actor, event))?,
            SummonEnemy {
                nearest_end,
                inherit_hp,
                delay_ratio,
            } => {
                use crate::model::EnemyPlacement;
                let position = if nearest_end {
                    EnemyPlacement::NearestEnd
                } else {
                    EnemyPlacement::Last
                };
                let inherit = EnemyInheritance {
                    hp: inherit_hp,
                    ..Default::default()
                };
                self.summon_enemy(actor, None, position, inherit, delay_ratio)?;
            }
            ShareHp { target } => {
                let mut members = self.targets(actor, action, target)?;
                self.share_hp(actor, members.as_mut_slice())?;
            }
            SummonFirstAvailableEnemy {
                position,
                inherit_hp,
                delay_ratio,
            } => {
                let inherit = EnemyInheritance {
                    hp: inherit_hp,
                    ..Default::default()
                };
                self.summon_enemy(actor, None, position, inherit, delay_ratio)?;
            }
            SummonEnemyAt {
                reserve,
                position,
                inherit_hp,
                delay_ratio,
            } => {
                let inherit = EnemyInheritance {
                    hp: inherit_hp,
                    ..Default::default()
                };
                self.summon_enemy(actor, Some(reserve), position, inherit, delay_ratio)?;
            }
            SummonEnemyWith {
                reserve,
                position,
                inherit,
                delay_ratio,
                ref on_created,
            } => {
                if let Some(child) =
                    self.summon_enemy(actor, reserve, position, inherit, delay_ratio)?
                {
                    self.apply_to_context_target(actor, action, child, 1, on_created)?;
                }
            }
            SummonMemosprite { id } => self.summon_memosprite(actor, id, None)?,
            SummonMemospriteAtHp { id, fraction } => {
                self.summon_memosprite(actor, id, Some(fraction))?
            }
            DismissMemosprite { id } => self.dismiss_memosprite(actor, id)?,
            RandomInteger { ref key, min, max } => {
                let value = f64::from(self.draw_effect_integer(actor, action, min, max)?);
                let roll = crate::expression::Expression::Constant { value };
                self.set_dynamic_value(actor, action, key, &roll, Target::SelfUnit)?;
            }
            DynamicChance {
                ref probability,
                ref effects,
            } => {
                let rate = self.effect_value(actor, action, probability)?.clamp(0., 1.);
                let chance = crate::model::Chance::Fixed(rate);
                if self.check_chance(actor, action, actor, chance, false)? {
                    self.apply_effects(actor, action, effects)?;
                }
            }
            Chance {
                chance,
                target,
                ref effects,
            } => {
                chance.validate()?;
                let pending = self.pending_chance_target(actor, target);
                let recipients = match pending {
                    Some(i) => Targets::one(i),
                    None => self.targets(actor, action, target)?,
                };
                self.for_each_active(
                    actor,
                    recipients.enumerate(),
                    |state, (index, recipient)| {
                        if (state.units[recipient].alive() || pending == Some(recipient))
                            && state.check_chance(actor, action, recipient, chance, false)?
                        {
                            if target == Target::ContextTarget {
                                state.apply_effects(actor, action, effects)?;
                            } else {
                                let frame =
                                    state.selected_frame(target, state.bound_target, index + 1);
                                state.with_target_scope(recipient, frame, |state| {
                                    state.apply_effects(actor, action, effects)
                                })?;
                            }
                        }
                        Ok(())
                    },
                )?;
            }
            Dispel {
                kind,
                target,
                count,
            } => {
                if count == Some(0) {
                    return Err("dispel requires a positive count".into());
                }
                for recipient in self.targets(actor, action, target)? {
                    if !self.units[recipient].alive() {
                        continue;
                    }
                    self.dispel(
                        actor,
                        recipient,
                        target,
                        control::DispelOrder::Oldest { kind, count },
                    )?;
                }
            }
            DispelLatest { target, .. }
            | DispelMatching { target, .. }
            | DispelWith { target, .. } => {
                let (limit, any_of, count_key) = match effect {
                    DispelMatching {
                        limit,
                        any_of,
                        count_key,
                        ..
                    }
                    | DispelWith {
                        limit,
                        any_of,
                        count_key,
                        ..
                    } => {
                        let limit = limit
                            .as_ref()
                            .map(|e| self.bounded_count(actor, action, e, "dispel"))
                            .transpose()?
                            .map_or(usize::MAX, |n| n as usize);
                        (limit, any_of.as_slice(), count_key.as_ref())
                    }
                    _ => (1, &[][..], None),
                };
                let mut removed = 0;
                if limit > 0 {
                    let mut defaults = DispelOptions::default();
                    let (category, options) = match *effect {
                        DispelWith {
                            category,
                            ref options,
                            ..
                        } => (category, options.as_ref()),
                        DispelMatching {
                            kind,
                            include_defeated,
                            ..
                        } => {
                            defaults.include_defeated = include_defeated;
                            (DispelCategory::Status(kind), &defaults)
                        }
                        DispelLatest { kind, .. } => (DispelCategory::Status(kind), &defaults),
                        _ => unreachable!("instance dispel matched above"),
                    };
                    let order = control::DispelOrder::Latest {
                        category,
                        limit,
                        any_of,
                        options,
                    };
                    for recipient in
                        self.dispel_targets(actor, action, target, options.include_defeated)?
                    {
                        if options.include_defeated || self.units[recipient].alive() {
                            removed += self.dispel(actor, recipient, target, order)?;
                        }
                    }
                }
                if let Some(key) = count_key {
                    self.write_dynamic_value(actor, actor, key, removed as f64)?;
                }
            }
            SuspendCycleCountdown { duration_av } => {
                if !duration_av.is_finite() || duration_av <= 0.0 {
                    return Err("cycle suspension requires finite positive AV".into());
                }
                self.cycle_suspension.start(duration_av);
            }
            SuspendEnemyActions { duration_av } => {
                if !duration_av.is_finite() || duration_av <= 0.0 {
                    return Err("enemy timeline suspension requires finite positive AV".into());
                }
                if self.enemy_timeline_suspension.start(duration_av) {
                    trace!(
                        self,
                        "enemy_timeline_suspension_start",
                        actor,
                        None,
                        action.label(),
                        duration_av
                    );
                }
            }
            AddAbility {
                ref id,
                target,
                ref variables,
            } => {
                self.attach_ability(actor, action, target, id, variables)?;
            }
            RemoveAbility { ref id, target } => {
                self.detach_ability(actor, action, target, id)?;
            }
            WithAttachedAbility {
                ref id,
                ref effects,
            } => {
                self.apply_attached_ability(actor, action, id, effects)?;
            }
            WithDynamicScope { scope, ref effects } => {
                self.apply_scoped_effects(actor, action, scope, &[], effects)?;
            }
            SetScopedDynamicValue {
                scope,
                id,
                ref value,
            } => {
                let amount = self.effect_value(actor, action, value)?;
                self.dynamic_scopes.set(actor, scope, id, amount)?;
                trace!(
                    self,
                    &format!("{}_dynamic_value", scope.name()),
                    actor,
                    actor,
                    format!("slot {}", id.index()).as_str(),
                    amount
                );
            }
            CriticalAdditionalDamage {
                element,
                ratio,
                crit_damage,
            } => {
                check_nonnegative(ratio, "invalid critical additional damage")?;
                check_nonnegative(crit_damage, "invalid critical additional damage")?;
                self.with_damage_element(actor, action, element, AttackType::Pursued, |state| {
                    let base = finite(state.scale(actor, Scale::Attack)? * ratio, "base damage")?;
                    let roll = DamageRoll::Critical(crit_damage);
                    let hit = DamageSequence::Additional {
                        target: Target::ContextTarget,
                        counts_as_hit: false,
                    };
                    state.damage_hits(actor, action, base, roll, hit)
                })?;
            }
            DerivedDamage {
                ref amount,
                final_formula,
                target,
                ..
            } => {
                let Some(source) = self.damage_source(actor, action, effect)? else {
                    return Ok(());
                };
                let base = nonnegative(
                    self.effect_value(source.variables(), action, amount)?,
                    "derived damage",
                )?;
                if base == 0. {
                    return Ok(());
                }
                self.bind_effect_primary(source.caster, action, target)?;
                self.with_damage_source(source, |state| {
                    let element = state.profile_element(source.actor)?;
                    let sequence = DamageSequence::Additional {
                        target,
                        counts_as_hit: false,
                    };
                    state.with_damage_element(
                        source.actor,
                        action,
                        element,
                        AttackType::Pursued,
                        |state| {
                            let roll = DamageRoll::formula(final_formula, true);
                            state.damage_hits(source, action, base, roll, sequence)
                        },
                    )
                })?;
            }
            AdditionalDamage {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                counts_as_hit,
                ..
            }
            | AdditionalDamageBy {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                counts_as_hit,
                ..
            } => {
                let Some(source) = self.damage_source(actor, action, effect)? else {
                    return Ok(());
                };
                hits::validate_elemental_attack(attack_type)?;
                let (ratio, flat) = self
                    .effect_values(source.caster, action)
                    .damage_coefficients(source.variables(), ratio, flat)?;
                self.bind_effect_primary(source.caster, action, target)?;
                self.with_damage_source(source, |state| {
                    let element = state.resolve_hit_element(source, action, element)?;
                    state.with_damage_element(source.actor, action, element, attack_type, |state| {
                        let base = {
                            let value = match state.modifier_snapshot.as_deref() {
                                Some((e, stats))
                                    if matches!(scale, Scale::Attack)
                                        && Some(*e) == state.damage_context.element =>
                                {
                                    stats.attack
                                }
                                _ => state.scale(source.panel, scale)?,
                            };
                            finite(value * ratio + flat, "base damage")?
                        };
                        let roll = DamageRoll::Normal { can_crit };
                        let hit = DamageSequence::Additional {
                            target,
                            counts_as_hit,
                        };
                        state.damage_hits(source, action, base, roll, hit)
                    })
                })?;
            }
            TraitDamage {
                element,
                amount,
                target,
            } => {
                if self.ensure_attack(actor, action)? {
                    let attack = DamageSequence::Attack(target, 1);
                    self.with_damage_element(
                        actor,
                        action,
                        element,
                        AttackType::Pursued,
                        |state| state.damage_hits(actor, action, amount, DamageRoll::Base, attack),
                    )?;
                }
            }
            FormulaDamage {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type: AttackType::Dot,
                can_crit: false,
                final_formula: FinalFormulaType::Default,
                nonlethal,
                target,
            } => {
                let (ratio, flat) = self
                    .effect_values(actor, action)
                    .damage_coefficients(actor, ratio, flat)?;
                let element = self.resolve_hit_element(actor, action, element)?;
                let dot = self.formula_dot(actor, element, scale, ratio, flat)?;
                self.instant_dot_targets(actor, action, dot, nonlethal, target)?;
            }
            ElementalDamage {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                ..
            }
            | ElementalDamageBy {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                ..
            }
            | FormulaDamage {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                ..
            } => {
                let (formula, nonlethal) = match *effect {
                    FormulaDamage {
                        final_formula,
                        nonlethal,
                        ..
                    } => (final_formula, nonlethal),
                    _ => (FinalFormulaType::Default, false),
                };
                hits::validate_elemental_attack(attack_type)?;
                let Some(source) = self.damage_source(actor, action, effect)? else {
                    return Ok(());
                };
                let (ratio, flat) = self
                    .effect_values(source.caster, action)
                    .damage_coefficients(source.variables(), ratio, flat)?;
                let base = self.scaled_damage_base(source.panel, scale, ratio, flat)?;
                let element = self.resolve_hit_element(source, action, element)?;
                let roll = DamageRoll::formula(formula, can_crit);
                let sequence = if nonlethal {
                    DamageSequence::Nonlethal(target)
                } else {
                    DamageSequence::Attack(target, 1)
                };
                self.with_damage_element(source.actor, action, element, attack_type, |state| {
                    state.damage_hits(source, action, base, roll, sequence)
                })?;
            }
            DynamicDamage {
                scale,
                ref ratio,
                ref flat,
                hits,
                can_crit,
                target,
            }
            | DynamicElementalDamage {
                scale,
                ref ratio,
                ref flat,
                hits,
                can_crit,
                target,
                ..
            } => {
                let elemental = if let DynamicElementalDamage {
                    element,
                    attack_type,
                    ..
                } = *effect
                {
                    hits::validate_elemental_attack(attack_type)?;
                    Some((element, attack_type))
                } else {
                    None
                };
                if hits != 0 && !self.ensure_attack(actor, action)? {
                    return Ok(());
                }
                self.for_each_active(actor, 1..=usize::from(hits), |state, hit| {
                    let segment = state.begin_segment();
                    let run = |state: &mut Self| {
                        state.hit_targets::<true>(actor, action, target, hit, |state, batch| {
                            let (ratio, flat) = state
                                .effect_values(actor, action)
                                .damage_coefficients(actor, ratio, flat)?;
                            let base = state.scaled_damage_base(actor, scale, ratio, flat)?;
                            state.damage_hits(
                                actor,
                                action,
                                base,
                                DamageRoll::Normal { can_crit },
                                DamageSequence::Dynamic(batch),
                            )
                        })
                    };
                    if let Some((element, kind)) = elemental {
                        let element = state.resolve_hit_element(actor, action, element)?;
                        state.with_damage_element(actor, action, element, kind, run)?;
                    } else {
                        run(state)?;
                    }
                    state.end_segment(actor, action, segment)
                })?;
            }
            AttackFinish => self.finish_attack_marker(actor, action)?,
            AttackSegment { ref effects } => {
                if self.ensure_attack(actor, action)? {
                    let opened = self.begin_segment();
                    self.apply_effects(actor, action, effects)?;
                    self.end_segment(actor, action, opened)?;
                }
            }
            JointAttack { ref effects } => self.joint_attack(actor, action, effects)?,
            AtHitEnd { root, ref effects } => self.at_hit_end(actor, action, root, effects)?,
            DeferDeathSettlement { ref effects } => {
                self.with_deferred_deaths(actor, action, effects)?
            }
            AttackInstance { ref effects } => {
                self.attack_scope(actor, action, attack::Scope::Explicit(effects))?;
            }
            LinkedAttackInstance {
                ref memosprite,
                ref effects,
            } => {
                if let Some(partner) = self.linked_attacker(actor, action, *memosprite, effects)? {
                    self.attack_scope(partner, action, attack::Scope::Linked(effects))?;
                }
            }
            WithDamageTag { tag, ref effects } => {
                let previous = self.damage_context.tag.replace(tag);
                let result = self.apply_effects(actor, action, effects);
                self.damage_context.tag = previous;
                result?;
            }
            WithAttackTypeAlias {
                original,
                regarded_as,
                ref effects,
            } => {
                self.attack_type_aliases
                    .push((actor, original, regarded_as));
                let result = self.apply_effects(actor, action, effects);
                self.attack_type_aliases.pop();
                result?;
            }
            ForEachAttackTarget { ref effects } | WithEnemyTargets { ref effects, .. } => {
                let (targets, frame) = if let WithEnemyTargets { selection, .. } = *effect {
                    let selector = match selection {
                        EnemyTargetSelection::All => Target::AllEnemies,
                        EnemyTargetSelection::RandomUniform => Target::EnemyRandomUniform,
                    };
                    TargetPlan::effect(selector, TargetValidity::Impact)?
                        .select(self, actor, action)?
                } else {
                    let targets = self
                        .attack_recipients(actor, effect)?
                        .iter()
                        .copied()
                        .collect();
                    (targets, self.target_scope(self.bound_target, 1))
                };
                self.apply_selected_targets(actor, action, targets, frame, effects)?;
            }
            WithTargets {
                selection,
                ref effects,
            } => {
                let (targets, frame) = self.select_group(actor, action, selection)?;
                self.apply_selected_targets(actor, action, targets, frame, effects)?;
            }
            BindNamedTarget { ref key, .. }
            | WithNamedTarget { ref key, .. }
            | ReleaseNamedTarget { ref key }
                if key.is_empty() =>
            {
                return Err("empty named target key".into());
            }
            BindNamedTarget { ref key, target } => {
                let id = self
                    .effect_values(actor, action)
                    .expression_target(actor, target)?;
                if !self.units[id].alive() {
                    return Err(format!("cannot bind inactive target {id} to {key}"));
                }
                self.named_targets.insert(key.clone(), id);
            }
            ReleaseNamedTarget { ref key } => {
                self.named_targets.remove(key);
            }
            WithNamedTarget {
                ref key,
                ref effects,
                ref empty_effects,
            } => {
                if let Some(id) = self
                    .named_targets
                    .get(key)
                    .copied()
                    .filter(|&id| self.can_hit(id))
                {
                    self.apply_to_context_target(actor, action, id, 1, effects)?;
                } else {
                    self.apply_empty_selection(actor, action, empty_effects)?;
                }
            }
            WithFilteredTargets {
                selection,
                ref condition,
                ref effects,
                ref empty_effects,
            } => {
                let (targets, frame) =
                    self.select_group_for(actor, action, selection, None, Some(condition))?;
                if targets.as_slice().is_empty() {
                    self.apply_empty_selection(actor, action, empty_effects)?;
                } else {
                    self.apply_selected_targets(actor, action, targets, frame, effects)?;
                }
            }
            ChoosePartyMember { ref effects } => {
                let side = if self.units[actor].ally {
                    TargetSide::Friendly
                } else {
                    TargetSide::Opposing
                };
                let (mut targets, _) = self.select_group(
                    actor,
                    action,
                    TargetSelection {
                        area: TargetArea::Participants,
                        order: TargetOrder::HighestScore,
                        count: Some(1),
                        ..TargetSelection::new(side)
                    },
                )?;
                if let Some(i) = targets.next() {
                    self.apply_to_context_target(actor, action, i, 1, effects)?;
                }
            }
            WithScoredEnemy {
                ref key,
                manual,
                ref effects,
            } => {
                if let Some(i) = self.scored_enemy(actor, action, key, manual)? {
                    self.apply_to_context_target(actor, action, i, 1, effects)?;
                }
            }
            PreselectedVolley {
                ref count,
                ref opening,
                ref effects,
            } => {
                let count = self.effect_value(actor, action, count)?;
                if !(0.0..=f64::from(u8::MAX)).contains(&count) || count.fract() != 0.0 {
                    return Err("volley count must be an integer in 0..=255".into());
                }
                let mut targets = Vec::with_capacity(count as usize);
                for _ in 0..count as u8 {
                    let Some(i) =
                        self.random_enemy(actor, action, rng::TargetDraw::UniformEnemy)?
                    else {
                        break;
                    };
                    targets.push(i);
                }
                self.apply_effects(actor, action, opening)?;
                self.for_each_active(actor, targets.into_iter().enumerate(), |state, (n, i)| {
                    if state.can_hit_bound_enemy(actor, i) {
                        state.apply_to_context_target(actor, action, i, n + 1, effects)?;
                    }
                    Ok(())
                })?;
            }
            DynamicBounce {
                ref hits,
                selection,
                repeat_factor,
                ref effects,
            } => {
                let count = self.effect_value(actor, action, hits)?;
                if !(1.0..=f64::from(u8::MAX)).contains(&count) || count.fract() != 0.0 {
                    return Err("dynamic bounce hits must be an integer in 1..=255".into());
                }
                self.bounce(
                    actor,
                    action,
                    count as u8,
                    selection,
                    repeat_factor,
                    effects,
                )?;
            }
            SelectNextEnemy { target } => {
                self.bound_target = TargetPlan::enemy(target, true)?.first(self, actor, action)?;
            }
            RetargetAttackRandom {
                ref effects,
                ref empty_effects,
            } => {
                let choices: Targets = self
                    .attack_recipients(actor, effect)?
                    .iter()
                    .copied()
                    .filter(|&i| self.units[i].alive())
                    .collect();
                let plan = TargetPlan::draw_from(choices.as_slice(), rng::TargetDraw::HitRetarget);
                if let Some(selected) = plan.first(self, actor, action)? {
                    self.apply_to_context_target(actor, action, selected, 1, effects)?;
                } else {
                    self.apply_empty_selection(actor, action, empty_effects)?;
                }
            }
            ImplantRandomWeakness {
                target,
                ref modifiers,
                missing_weight,
                attached_weight,
            } => self.implant_weakness(
                actor,
                action,
                target,
                modifiers,
                missing_weight,
                attached_weight,
            )?,
            AddModifier {
                ref id,
                ref stacks,
                target,
            } => {
                let key = self.modifier_index.required(id)?;
                self.add_modifier(actor, action, key, stacks, target)?;
            }
            ApplyModifier {
                ref id,
                ref stacks,
                target,
                ref options,
            } => {
                let key = self.modifier_index.required(id)?;
                self.apply_modifier(actor, action, (key, stacks, target), options)?;
            }
            AddModifierStacks {
                ref id,
                amount,
                target,
                from_any_source,
            } => {
                if let Some(key) = self.modifier_index.resolve(id) {
                    let summon = self.modifier_summon(target);
                    let add = |state: &mut Self, recipient| {
                        let gains = state
                            .effect_modifiers(recipient, summon)
                            .add_existing_stacks(key, (!from_any_source).then_some(actor), amount);
                        if summon.is_none() {
                            state.publish_stack_gains(
                                action,
                                actor,
                                recipient,
                                key,
                                gains.as_slice(),
                            )?;
                        }
                        Ok(())
                    };
                    if target == Target::SelfUnit && self.away_during_form(actor) {
                        add(self, actor)?;
                    } else {
                        self.for_each_effect_target(actor, action, target, add)?;
                    }
                }
            }
            RevokeModifier { ref id } => self.revoke_modifier(actor, id)?,
            RemoveDots { target } => {
                // 引爆后沿用已绑定的目标。共生部位按主体判断转阶段，持续伤害仍由原部位持有。
                let bound = match target {
                    Target::ContextTarget => self.target_context.target,
                    Target::AbilityTarget => self.bound_target,
                    _ => None,
                };
                let remove = |state: &mut Self, victim| state.remove_dots(actor, victim);
                if let Some(victim) =
                    bound.filter(|&i| self.pending_phases.contains(&self.hp_recipient(i)))
                {
                    self.for_each_active(actor, [victim], remove)?;
                } else {
                    self.for_each_effect_target(actor, action, target, remove)?;
                }
            }
            RemoveModifier {
                ref id,
                from_any_source,
                target,
            } => self.remove_modifier(actor, action, id, from_any_source, target)?,
            Limited {
                scope,
                key,
                max_uses,
                ref effects,
            } => {
                let owner = self.execution_source(actor, self.current_summon);
                if self.limits.consume(scope, owner, key, max_uses)? {
                    self.apply_effects(actor, action, effects)?;
                }
            }
            Conditional {
                ref condition,
                ref then_effects,
                ref else_effects,
            } => {
                let branch = if self
                    .effect_values(actor, action)
                    .condition(actor, condition)?
                {
                    then_effects
                } else {
                    else_effects
                };
                self.apply_effects(actor, action, branch)?;
            }
            Repeat {
                ref count,
                ref effects,
            } => {
                let count = self.bounded_count(actor, action, count, "repeat")?;
                self.for_each_active(actor, 0..count, |state, _| {
                    state.apply_effects(actor, action, effects)
                })?;
            }
            RepeatWhile {
                ref condition,
                ref max_count,
                ref effects,
            } => {
                let limit = max_count
                    .as_ref()
                    .map(|expr| self.bounded_count(actor, action, expr, "repeat"))
                    .transpose()?;
                let linked = self.is_linked_actor(actor);
                let mut completed = 0;
                while limit != Some(completed)
                    && (!linked || self.can_act(actor))
                    && self
                        .effect_values(actor, action)
                        .condition(actor, condition)?
                {
                    if completed == MAX_REPEATS {
                        return Err("conditional repeat budget exceeded (10000 iterations)".into());
                    }
                    self.apply_effects(actor, action, effects)?;
                    completed += 1;
                }
            }
            ScheduleEvent { ref id, delay } => self.schedule_event(actor, id, delay)?,
            SetTimer {
                ref key,
                speed,
                ref remaining_av,
            } => {
                let av = self.effect_value(actor, action, remaining_av)?;
                self.set_timer(actor, key, speed, av, None)?;
            }
            SetTimerSpeed { ref key, ref speed } => {
                let speed = self.effect_value(actor, action, speed)?;
                self.set_timer_speed(actor, key, speed)?;
            }
            ActImmediately => {
                let ready = self.make_unit_ready(actor)?;
                self.prioritize_advanced(ready.into_iter().collect());
            }
            TrackAttributePeak { stat } => self.track_attribute_peak(actor, stat)?,
            SetLocalVariable { id, ref value } => {
                self.set_local_variable(actor, action, id, value)?
            }
            SetModifierDynamicValue {
                ref variable,
                ref value,
            } => {
                let mut context = self.effect_values(actor, action);
                let amount = context.evaluate(actor, value)?;
                let (holder, index) = context.modifier_position(actor, variable)?;
                self.units[holder].modifiers.instances[index]
                    .dynamic_values
                    .insert(variable.key.clone(), amount);
            }
            SetModifierDynamicValueIfDefined {
                ref variable,
                ref value,
            } => self.set_defined_modifier_value(actor, action, variable, value)?,
            SetDynamicValue {
                ref key,
                ref value,
                target,
            } => self.set_dynamic_value(actor, action, key, value, target)?,
            TaggedEnergy {
                ref amount,
                target,
                tag,
            } => {
                let amount = self.effect_value(actor, action, amount)?;
                self.energy_targets(
                    actor,
                    action,
                    target,
                    amount,
                    resources::ResourceOrigin::TaggedFixedEffect(tag),
                )?;
            }
            DynamicEnergy { ref amount, target } => {
                let amount = self.effect_value(actor, action, amount)?;
                self.energy_targets(actor, action, target, amount, FixedEffect)?;
            }
            Damage {
                scale,
                ratio,
                flat,
                hits,
                can_crit,
                target,
            } => {
                if hits != 0 && !self.ensure_attack(actor, action)? {
                    return Ok(());
                }
                let base = self.scaled_damage_base(actor, scale, ratio, flat)?;
                let roll = DamageRoll::Normal { can_crit };
                let sequence = DamageSequence::Attack(target, hits);
                self.damage_hits(actor, action, base, roll, sequence)?;
            }
            ResetHpLoss { target } => {
                for recipient in self.targets(actor, action, target)? {
                    self.units[recipient].health.accumulated_hp_loss = 0.0;
                }
            }
            PreventFormDeath { heal_ratio } => {
                if !(0. < heal_ratio && heal_ratio <= 1.) {
                    return Err("invalid form recovery ratio".into());
                }
                if !self.transformed(actor) {
                    return Err("form prevention requires an active entity".into());
                }
                match &mut self.reaction {
                    Some(Reaction::Prevention {
                        recipient,
                        form_heal,
                    }) if *recipient == actor => {
                        *form_heal = Some(heal_ratio);
                    }
                    _ => {
                        return Err(
                            "form prevention requires the entity's incapacitation event".into()
                        );
                    }
                }
            }
            RestoreEventHp { fraction } => {
                self.restore_event_hp(actor, action, |max_hp| {
                    if !(fraction > 0.0 && fraction <= 1.0) {
                        return Err("restored HP fraction must be in (0, 1]".into());
                    }
                    Ok(max_hp * fraction)
                })?;
            }
            RestoreEventHpPoints { amount } => {
                self.restore_event_hp(actor, action, |_| {
                    if !amount.is_finite() || amount <= 0.0 {
                        return Err("restored HP amount must be finite and positive".into());
                    }
                    Ok(amount)
                })?;
            }
            Heal {
                scale,
                ratio,
                flat,
                target,
            } => {
                let base = finite(self.scale(actor, scale)? * ratio + flat, "base healing")?;
                self.heal_targets(actor.into(), action, target, base)?;
            }
            SetMemospriteHp { ref amount, target } => {
                let points = self.effect_value(actor, action, amount)?;
                self.set_memosprite_hp(actor, action, target, points)?;
            }
            SupplyMemospriteHp { ref amount, target } => {
                let points = self.effect_value(actor, action, amount)?;
                self.supply_memosprite_hp(actor, action, target, points)?;
            }
            DynamicHeal { ref amount, target }
            | HealBy {
                ref amount, target, ..
            } => {
                let Some(source) = self.bind_participants(actor, action, effect)? else {
                    return Ok(());
                };
                let base = self.effect_value(source.variables(), action, amount)?;
                self.heal_targets(source, action, target, base)?;
            }
            ForceDefeatSelf => self.force_defeat_self(actor, action)?,
            SetHpFraction { fraction, target } => {
                self.set_hp_fraction(actor, action, target, fraction)?;
            }
            ConsumeHp {
                ref cost,
                minimum_hp,
                target,
            } => {
                self.consume_hp(actor, action, target, cost, minimum_hp)?;
            }
            Shield {
                scale,
                ratio,
                flat,
                max_total,
                duration_turns,
                target,
            } => {
                let base = finite(self.scale(actor, scale)? * ratio + flat, "base shield")?;
                self.grant_shield(
                    action,
                    target,
                    shield::Layer {
                        source: Some(actor),
                        key: None,
                        amount: base,
                        turns: duration_turns,
                    },
                    max_total,
                    ShieldMode::Stack,
                )?;
            }
            TeamShield { key, ref amount } => {
                let base = self.effect_value(actor, action, amount)?;
                self.grant_team_shield(actor, action, key, base)?;
            }
            LayeredShield {
                key,
                mode,
                ref amount,
                ref max_total,
                duration_turns,
                target,
            } => {
                let amount = self.effect_value(actor, action, amount)?;
                let max_total = self.effect_value(actor, action, max_total)?;
                self.grant_shield(
                    action,
                    target,
                    shield::Layer {
                        source: Some(actor),
                        key: Some(key),
                        amount,
                        turns: duration_turns,
                    },
                    max_total,
                    mode,
                )?;
            }
            Energy { amount, target } => {
                self.energy_targets(actor, action, target, amount, FixedEffect)?;
            }
            RegenerateEnergy { ref amount, target } => {
                let base = self.effect_value(actor, action, amount)?;
                if base < 0.0 {
                    return Err("negative regular energy gain".into());
                }
                self.energy_targets(actor, action, target, base, RegularEffect)?;
            }
            UltimateResource { ref amount, target } => {
                let amount = self.effect_value(actor, action, amount)?;
                self.change_ultimate_resource(actor, action, target, amount)?;
            }
            SetEnemyFormation { present } => self.set_enemy_formation(actor, present)?,
            ActivateUltimate { target } | FillUltimate { target } => {
                let fill = matches!(effect, FillUltimate { .. });
                self.for_each_effect_target(actor, action, target, |state, recipient| {
                    state.activate_ultimate(fill, actor, recipient, action)
                })?;
            }
            RecoverSkillPoints {
                amount,
                ref reserve,
                cap,
            } => self.recover_skill_points(actor, action, amount, reserve, cap)?,
            RefillSkillPoints { ref reserve } => {
                if self.event.source.and_then(Source::unit).is_some_and(|i| {
                    self.units[i].ally == self.units[actor].ally
                        && self.is_participating_character(i)
                }) {
                    self.refill_skill_points(actor, action, reserve)?;
                }
            }
            SkillPointCapacity { group, ref amount } => {
                let amount = self.effect_value(actor, action, amount)?;
                self.set_capacity_bonus(actor, group, amount)?
            }
            SkillPoints { ref amount } | TeamSkillPoints { ref amount, .. } => {
                let side = match *effect {
                    TeamSkillPoints { side, .. } => side,
                    _ => TargetSide::Friendly,
                };
                let points = self.effect_value(actor, action, amount)?;
                self.change_points(actor, action, points, side, FixedEffect)?;
            }
            MakeTargetReady { target }
            | SetActionDistance { target, .. }
            | Advance { target, .. }
            | AdvanceNext { target, .. }
            | SetNextTurnDistance { target, .. }
            | AdvanceByTurn { target, .. }
            | AdvanceAxes { target, .. }
            | AdvanceWithSummons { target, .. } => {
                self.advance_targets(actor, action, effect, target, advance_order)?;
            }
            Speed { value, target } => {
                for recipient in self.targets(actor, action, target)? {
                    let Some(axis) = self.effect_axis(recipient, target) else {
                        continue;
                    };
                    if self.axes[axis].dormant && self.units[recipient].spec.stats.speed == 0. {
                        continue;
                    }
                    self.check_enemy_spawn_axis(recipient, self.axes[axis].remaining, value)?;
                    let unit = &mut self.axes[axis];
                    if let Some(i) = unit.summon() {
                        if !value.is_finite() || value <= 0.0 {
                            let EventId::Axis(name) = &unit.id else {
                                unreachable!("summon has a named axis")
                            };
                            return Err(format!(
                                "traditional summon {name} needs finite positive speed"
                            ));
                        }
                        self.summons[i.0].base_speed = value;
                        unit.speed = value;
                    } else {
                        self.units[recipient].unmodified_speed = value;
                        if self.pending_mirror(recipient).is_some() {
                            // 轴保留撤镜前的总速度。即使此前没有速度修饰，接收结束时也要重算。
                            self.prepare_speed(recipient, false)?;
                        } else {
                            self.units[recipient].modifiers.speed_dirty = true;
                            self.axes[axis].speed = value;
                        }
                    }
                    #[cfg(feature = "diagnostics")]
                    self.emit(
                        "speed",
                        self.execution_source(actor, self.self_summon(target)),
                        Some(TraceAxis(axis)),
                        Some(action.label()),
                        TraceData::Value(Some(value)),
                    );
                }
            }
            DotAttack {
                element,
                ratio,
                target,
            } => {
                if self.ensure_attack(actor, action)? {
                    let segment = self.begin_segment();
                    // 最早的受击回调也按本段持续伤害判断追击别名。
                    let context = state::DamageContext::new(Some(element), AttackType::Dot);
                    self.with_damage_context(context, |state| {
                        state.hit_targets::<true>(actor, action, target, 1, |state, batch| {
                            let victim = state
                                .target_context
                                .target
                                .ok_or("missing DOT attack target")?;
                            if !state.before_attack_damage(
                                actor,
                                victim,
                                action,
                                state.attack.guard_candidate,
                                batch,
                            )? {
                                return Ok(());
                            }
                            let snapshot = state.capture_dot(actor, element, ratio)?;
                            state.stage_dot(
                                batch,
                                victim,
                                action,
                                &snapshot,
                                combat::DotTick::Attack(target),
                            )
                        })
                    })?;
                    self.end_segment(actor, action, segment)?;
                }
            }
            DynamicInstantDot {
                element,
                ref ratio,
                target,
            } => {
                let ratio = self.effect_value(actor, action, ratio)?;
                let dot = self.capture_dot(actor, element, ratio)?;
                self.instant_dot_targets(actor, action, dot, false, target)?;
            }
            InstantDot {
                element,
                ratio,
                target,
            } => {
                let dot = self.capture_dot(actor, element, ratio)?;
                self.instant_dot_targets(actor, action, dot, false, target)?;
            }
            ExtendDot {
                element,
                turns,
                target,
            } => {
                self.for_each_effect_target(actor, action, target, |state, victim| {
                    for m in &mut state.units[victim].modifiers.instances {
                        if m.dot_element() == Some(element) {
                            if let Some(left) = &mut m.state.remaining_ticks {
                                *left = left.checked_add(turns).ok_or("DOT lifetime overflow")?;
                            }
                        }
                    }
                    Ok(())
                })?;
            }
            DetonateRandom { count, target } => {
                self.for_each_effect_target(actor, action, target, |state, victim| {
                    state.resolve_dots(victim, DotTrigger::Random(actor, action, count))
                })?;
            }
            Detonate {
                ratio,
                element,
                target,
            } => {
                check_nonnegative(ratio, "invalid detonation ratio")?;
                if ratio > 0. {
                    self.for_each_effect_target(actor, action, target, |state, victim| {
                        state.resolve_dots(victim, DotTrigger::Detonate(ratio, element))
                    })?;
                }
            }
            ExitBreakState { target }
            | SetHiddenWeakness { target, .. }
            | ResetToughness { target, .. }
            | ResetToughnessBars { target }
            | ReduceToughnessRatio { target, .. } => {
                // 亡语发生在零血拦截结束后，允许退场者解除自己的击破。
                let targets = if matches!(
                    effect,
                    ExitBreakState {
                        target: Target::SelfUnit
                    }
                ) && matches!(self.reaction, Some(Reaction::DeathRattle { recipient, .. }) if recipient == actor)
                {
                    Targets::one(actor)
                } else {
                    self.state_targets(actor, action, target)?
                };
                for (index, id) in targets.into_iter().enumerate() {
                    let frame = self
                        .target_context
                        .frame
                        .filter(|_| target == Target::ContextTarget)
                        .unwrap_or_else(|| self.target_scope(self.bound_target, index));
                    self.with_target_scope(id, frame, |s| match effect {
                        ExitBreakState { .. } => s.exit_break_state(id),
                        SetHiddenWeakness { element, .. } => {
                            s.units[id].secret_weakness = element.map(|e| (e, false));
                            Ok(())
                        }
                        ResetToughnessBars { .. } => s.reset_toughness_bars(id),
                        ResetToughness {
                            value,
                            forbid_when_empty,
                            skip_team_lock,
                            ..
                        } => {
                            let unit = &s.units[id];
                            if (*forbid_when_empty && unit.toughness == 0.)
                                || (!*skip_team_lock && unit.team_toughness_locked()?)
                            {
                                return Ok(());
                            }
                            s.reset_toughness(actor, action, id, value)
                        }
                        ReduceToughnessRatio { ratio, .. } => {
                            let ratio = s.effect_value(actor, action, ratio)?;
                            s.reduce_toughness_ratio(id, ratio)
                        }
                        _ => unreachable!(),
                    })?;
                }
            }
            TriggerBreak {
                target,
                ignore_lock,
            } => {
                let mode = Reduction::Forced { ignore_lock };
                self.reduce_toughness(actor, action, 0., target, mode)?;
            }
            AdditionalBreakDamage {
                element,
                ref ratio,
                break_damage,
                target,
            }
            | AdditionalBreakDamageBy {
                element,
                ref ratio,
                break_damage,
                target,
                ..
            } => {
                let Some(source) = self.damage_source(actor, action, effect)? else {
                    return Ok(());
                };
                self.hit_targets::<false>(actor, action, target, 1, |state, _| {
                    let ratio = state.effect_value(actor, action, ratio)?;
                    state.with_damage_source(source, |state| {
                        state.additional_break_damage(source, action, element, ratio, break_damage)
                    })
                })?;
            }
            DynamicToughness { ref amount, target }
            | ElementalToughnessOnly {
                ref amount, target, ..
            }
            | FixedElementalToughness {
                ref amount, target, ..
            } => {
                let (source, mode) = match *effect {
                    ElementalToughnessOnly {
                        element,
                        ignore_weakness,
                        efficiency,
                        ..
                    } => {
                        let element = self.resolve_hit_element(actor, action, element)?;
                        let mode =
                            Reduction::elemental(element, ignore_weakness, efficiency, None, None)?;
                        (actor, mode)
                    }
                    FixedElementalToughness {
                        source,
                        element,
                        ignore_weakness,
                        break_damage,
                        ..
                    } => {
                        let source = self
                            .effect_values(actor, action)
                            .expression_target(actor, source)?;
                        let mode = Reduction::elemental(
                            element,
                            ignore_weakness,
                            None,
                            None,
                            Some(break_damage),
                        )?;
                        (source, mode)
                    }
                    _ => (actor, Reduction::Raw),
                };
                self.hit_targets::<false>(actor, action, target, 1, |state, _| {
                    let amount = state
                        .effect_values(actor, action)
                        .evaluate(source, amount)?;
                    state.reduce_toughness(source, action, amount, Target::ContextTarget, mode)
                })?;
            }
            DynamicElementalToughness {
                ref amount,
                hits,
                element,
                ignore_weakness,
                efficiency,
                super_break,
                break_damage,
                target,
            } => {
                let mode = Reduction::elemental(
                    element,
                    ignore_weakness,
                    Some(efficiency),
                    super_break,
                    Some(break_damage),
                )?;
                self.for_each_active(actor, 1..=usize::from(hits), |state, hit| {
                    state.hit_targets::<false>(actor, action, target, hit, |state, _| {
                        let amount = state.effect_value(actor, action, amount)?;
                        state.reduce_toughness(actor, action, amount, Target::ContextTarget, mode)
                    })
                })?;
            }
            Toughness { amount, target } => {
                self.reduce_toughness(actor, action, amount, target, Reduction::Raw)?;
            }
            ElementalToughness {
                amount,
                element,
                ignore_weakness,
                efficiency,
                super_break,
                break_damage,
                target,
            } => {
                check_nonnegative(amount, "invalid elemental toughness parameters")?;
                let mode = Reduction::elemental(
                    element,
                    ignore_weakness,
                    Some(efficiency),
                    super_break,
                    Some(break_damage),
                )?;
                self.reduce_toughness(actor, action, amount, target, mode)?;
            }
            ImaginaryToughness {
                amount,
                break_damage,
                target,
            } => {
                check_nonnegative(
                    amount,
                    "imaginary toughness damage must be finite and non-negative",
                )?;
                let mode = Reduction::Imaginary(break_damage);
                self.reduce_toughness(actor, action, amount, target, mode)?;
            }
            PrepareSkill { .. } => {
                return Err("prepare_skill must be the first effect of a turn skill".into());
            }
            ContinueTurn => {
                if self.action_caster() != Some(actor) {
                    return Err("continue_turn requires the acting unit".into());
                }
                self.continue_turn = true;
            }
            RequestElationTurn {
                target,
                priority,
                bonus,
            } => {
                bonus.validate()?;
                if self.rules().aha_moment.is_none()
                    || !self.units[actor].ally
                    || self.self_summon(Target::SelfUnit).is_some()
                {
                    return Err("elation turn requires an ally and a moment".into());
                }
                self.for_each_effect_target(actor, action, target, |state, recipient| {
                    if !state.units[recipient].ally {
                        return Err("elation turn requires an ally target".into());
                    }
                    state.revoke_elation_bonus(recipient, Some(actor));
                    let policy = state::TargetPolicy::ElationTurn {
                        source: actor,
                        bonus,
                    };
                    state
                        .request_extra_turn(recipient, priority, policy)
                        .map(|_| ())
                })?;
            }
            RequestExtraTurn { priority } | RequestExtraTurnOrSave { priority, .. } => {
                if self.self_summon(Target::SelfUnit).is_some() {
                    return Err("traditional summons cannot request selectable turns".into());
                }
                let policy = match effect {
                    RequestExtraTurnOrSave { modifier, .. } => {
                        state::TargetPolicy::SaveTurn(self.modifier_index.required(modifier)?)
                    }
                    _ => state::TargetPolicy::Normal,
                };
                self.request_extra_turn(actor, priority, policy)?;
            }
            RequestAreaSkill { action: ref id } => self.request_area_skill(actor, id)?,
            RequestExtraSkillFromCopy => self.request_extra_skill_from_copy(actor)?,
            CancelOrdered { action: ref id } => self.cancel_ordered(actor, id)?,
            RequestOrdered {
                action: ref id,
                target,
            } => self.request_ordered(actor, id, target)?,
            Request {
                kind,
                action: ref id,
                target,
            } => match kind {
                RequestKind::InsertEffects => {
                    self.request_insert_effects(actor, id.as_deref(), target)?
                }
                RequestKind::ExtraSkill => {
                    self.request_extra_skill(actor, id.as_deref(), target)?
                }
                _ => {
                    for recipient in self.targets(actor, action, target)? {
                        let summon = self.self_summon(target);
                        let selected =
                            id.as_ref()
                                .map(|id| {
                                    match summon {
                                        Some(i) => (&self.summons[i.0].action.id == id)
                                            .then_some(ActionId(0)),
                                        None => self.action_table(recipient).find(id, |_| true),
                                    }
                                    .ok_or_else(|| format!("unknown requested action {id}"))
                                })
                                .transpose()?;
                        self.enqueue(Pending {
                            summon,
                            actor: recipient,
                            kind,
                            action: selected,
                            primary_target: None,
                            target_policy: state::TargetPolicy::Normal,
                        })?;
                    }
                }
            },
            RequestLinkedFollowUp {
                memosprite,
                action: ref id,
            } => self.request_linked_follow_up(actor, memosprite, id)?,
            RequestUniqueFollowUp {
                action: ref id,
                inherit_primary: false,
            } => self.request_unique_follow_up(actor, id)?,
            RequestUniqueFollowUp { action: ref id, .. }
            | RequestReactiveFollowUp { action: ref id, .. }
            | RequestFollowUpOnOwnAttack { action: ref id }
            | RequestFollowUpOnAllyAttack { action: ref id } => {
                self.request_targeted_follow_up(actor, id, effect)?
            }
            RequestCounterOnAllyAttacked {
                action: ref id,
                on_invalid,
                ref on_queued,
            }
            | RequestFrontCounterOnAllyAttacked {
                action: ref id,
                on_invalid,
                ref on_queued,
            } => {
                let row = if matches!(effect, RequestFrontCounterOnAllyAttacked { .. }) {
                    BattleRow::Front
                } else {
                    BattleRow::Back
                };
                if self.request_counter_on_ally_attacked(actor, row, id, on_invalid)? {
                    self.apply_effects(actor, action, on_queued)?;
                }
            }
            RequestCounter { action: ref id } => {
                let attacker =
                    match self.reaction {
                        Some(Reaction::Received {
                            recipient, source, ..
                        }) if recipient == actor => source,
                        _ => return Err(
                            "request_counter requires the recipient's after_being_attacked event"
                                .into(),
                        ),
                    };
                let Source::Unit(attacker) = attacker else {
                    return Ok(());
                };
                let selected = self
                    .action_table(actor)
                    .find(id, |action| action.kind == ActionKind::FollowUp)
                    .ok_or_else(|| format!("unknown counter follow-up {id:?}"))?;
                if self
                    .primary_candidates(actor, selected)?
                    .any(|candidate| candidate == attacker)
                {
                    self.enqueue(Pending {
                        target_policy: state::TargetPolicy::Counter,
                        ..Pending::for_action(
                            actor,
                            RequestKind::FollowUp,
                            selected,
                            Some(attacker),
                        )
                    })?;
                }
            }
            RequestDeathRattle { action: ref id }
            | RequestUntargetedDeathRattle { action: ref id } => {
                let targeted = matches!(effect, RequestDeathRattle { .. });
                let source = match self.reaction {
                    Some(Reaction::DeathRattle { recipient, source }) if recipient == actor => {
                        source
                    }
                    _ => return Err(if targeted {
                        "request_death_rattle requires the deceased unit's death_rattle event"
                    } else {
                        "untargeted death rattle requires the deceased unit's death_rattle event"
                    }
                    .into()),
                };
                if targeted && source.unit().is_none() {
                    #[cfg(feature = "diagnostics")]
                    self.emit(
                        "death_rattle_target_invalid",
                        actor,
                        Some(source),
                        Some(id),
                        TraceData::Value(None),
                    );
                } else {
                    self.enqueue_death_rattle(
                        actor,
                        if targeted { source.unit() } else { None },
                        id,
                    )?;
                }
            }
        }
        Ok(())
    }
}

/// 检查效果声明中的非负数值，沿用各效果的错误信息。
pub(super) fn check_nonnegative(value: f64, error: &str) -> Result<(), String> {
    (value.is_finite() && value >= 0.)
        .then_some(())
        .ok_or_else(|| error.into())
}

fn nonnegative(value: f64, name: &str) -> Result<f64, String> {
    if finite(value, name)? < 0.0 {
        return Err(format!("negative {name}"));
    }
    Ok(value)
}

/// 返回有限计算结果，遇到 NaN 或无穷值时附带字段名报错。
pub(super) fn finite(value: f64, name: &str) -> Result<f64, String> {
    value
        .is_finite()
        .then_some(value)
        .ok_or_else(|| format!("nonfinite {name}"))
}
