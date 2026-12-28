//! 按输入顺序执行效果树并限制递归和工作量。
mod attack;
mod breaks;
pub(super) use breaks::status_id as break_status_id;
use breaks::Reduction;
mod context;
mod control;
pub(super) use control::DeathProtection;
mod health;
mod hits;
mod status;
pub(super) use context::{DamageReport, EventContext, EventLimits, EventResult};
mod events;
mod unit_actions;
pub(super) use unit_actions::SkillAttack;
mod values;
mod weakness;
pub(super) use events::Source;

use super::combat::DamageSequence;
use super::operations::Targets;
use super::*;

impl<'a, F: DamageFormula> State<'a, F> {
    fn deploy_single_use_summon(
        &mut self,
        owner: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        immediate: bool,
    ) -> Result<(), String> {
        let mut template = None;
        for (index, summon) in self.summons.iter().enumerate() {
            let axis = summon.axis;
            if self.axes[axis].unit() != owner
                || Some(summon.action.id.as_str()) != action.action()
                || !matches!(summon.action.effects.last(), Some(Effect::DismissSummon))
            {
                continue;
            }
            template = Some(SummonId(index));
            if immediate {
                break;
            }
            if self.axes[axis].dormant {
                self.axes[axis].remaining = DISTANCE;
                self.axes[axis].next_shift = 0.;
                self.axes[axis].dormant = false;
                trace!(
                    self,
                    "summon_spawn",
                    TraceAxis(axis),
                    Some(owner),
                    None,
                    None,
                    None
                );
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
        let holder = &self.units[unit.index()];
        holder.axis.is_none_or(|i| self.axes[i].speed > 0.)
            && !holder.modifiers.restricted(Permission::ReceiveAdvance)
    }

    pub(in crate::engine) fn allows_advance(&self, actor: UnitId, target: Option<UnitId>) -> bool {
        if target.is_some_and(|i| {
            !self.accepts_advance(i)
                || (actor != i
                    && self.units[i.index()]
                        .modifiers
                        .restricted(Permission::ExternalAdvance))
        }) {
            return false;
        }
        if target.is_some_and(|i| {
            actor == i || self.units[actor.index()].ally != self.units[i.index()].ally
        }) {
            return true;
        }
        let owner = self.memosprite_owner(actor).unwrap_or(actor);
        !self.units[owner.index()]
            .modifiers
            .restricted(Permission::AdvanceOthers)
            || target.is_some_and(|i| owner == self.memosprite_owner(i).unwrap_or(i))
    }

    /// 直接归零可抵消超过一条标准路程的延后，保留下回合的提前量。
    fn make_unit_ready(&mut self, unit: UnitId) -> Result<(), String> {
        if !self.accepts_advance(unit) {
            return Ok(());
        }
        if let Some(axis) = self.units[unit.index()].axis {
            self.check_enemy_spawn_axis(unit, 0., self.axes[axis].speed)?;
            self.axes[axis].remaining = 0.;
        }
        Ok(())
    }

    /// 先绑定施放时的有效轴，再直接归零。时间线和观测共用本次同刻优先顺序。
    fn advance_with_summons(&mut self, actor: UnitId, owner: UnitId) -> Result<(), String> {
        let current = self.turn.map(state::NaturalTurn::axis);
        let sprite = self
            .owned_memosprite(owner)
            .and_then(|i| self.units[i.index()].axis);
        let group = self.units[owner.index()]
            .axis
            .into_iter()
            .chain(
                self.summons
                    .iter()
                    .filter_map(|s| (self.axes[s.axis].unit() == owner).then_some(s.axis)),
            )
            .chain(sprite)
            .filter(|&i| {
                Some(i) != current
                    && self.allows_advance(actor, Some(self.axes[i].unit()))
                    && self.axes[i].active(&self.units)
            })
            .collect::<Vec<_>>();
        for &i in &group {
            self.check_enemy_spawn_axis(self.axes[i].unit(), 0., self.axes[i].speed)?;
            self.axes[i].remaining = 0.;
        }
        self.ready_group.retain(|i| !group.contains(i));
        self.ready_group.splice(..0, group);
        Ok(())
    }

    /// 休眠模板再次启用时使用原速度，独立于前一次召唤的加速和同刻排期。
    fn retire_summon_bonuses(&mut self, index: usize) {
        let summon = &mut self.summons[index];
        summon.speed_links.clear();
        self.axes[summon.axis].speed = summon.base_speed;
        self.ready_group.retain(|&i| i != summon.axis);
    }

    fn shift_axis(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        axis: usize,
        fraction: f64,
        next: bool,
        _summon: Option<SummonId>,
    ) -> Result<(), String> {
        if fraction < 0.
            && self.units[self.axes[axis].unit().index()]
                .modifiers
                .restricted(Permission::ReceiveDelay)
        {
            return Ok(());
        }
        if fraction > 0. && !self.allows_advance(_actor, Some(self.axes[axis].unit())) {
            return Ok(());
        }
        if self.axes[axis].dormant && self.axes[axis].speed == 0. {
            return Ok(());
        }
        if next {
            self.axes[axis].next_shift += DISTANCE * fraction;
        } else if !self.is_turn_axis(axis) {
            let bar = &self.axes[axis];
            let distance = (bar.remaining - DISTANCE * fraction).max(0.0);
            self.check_enemy_spawn_axis(bar.unit(), distance, bar.speed)?;
            self.axes[axis].remaining = distance;
            // 推离行动点就撤销原有顺序，此后普通拉条到零也无法恢复这次优先权。
            if distance > 0. {
                self.ready_group.retain(|&i| i != axis);
                if let AxisKind::Normal(unit) = self.axes[axis].kind {
                    let remove: Vec<_> = self.units[unit.index()]
                        .modifiers
                        .instances
                        .iter()
                        .filter(|m| {
                            m.values
                                .iter()
                                .any(|&(p, v)| p == Property::RemoveOnDelay && v > 0.)
                        })
                        .map(|m| (m.state.id, m.state.source))
                        .collect();
                    for (key, source) in remove {
                        self.remove_modifier_from_targets(
                            _actor,
                            key,
                            Some(source),
                            None,
                            Targets::One(Some(unit)),
                        )?;
                    }
                }
            }
        }
        #[cfg(feature = "diagnostics")]
        self.emit(
            "advance",
            self.trace_actor(_actor, _summon),
            Some(TraceAxis(axis)),
            Some(_action.label()),
            Some(self.axes[axis].remaining),
            None,
        );
        Ok(())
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
            .or(self.units[recipient.index()].axis)
    }
    /// 顺序执行每个子效果，保留单效果入口的计数和递归限制。
    pub(super) fn apply_effects(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
            from_primary: false,
            anchor: primary.and_then(|i| self.units[i.index()].position),
            target_index,
            hit_index: None,
            bounce: None,
        }
    }

    pub(super) fn with_target_scope<T>(
        &mut self,
        target: UnitId,
        frame: state::TargetFrame,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let saved = self.context_target.replace(target);
        let previous = self.target_frame.replace(frame);
        let result = run(self);
        self.target_frame = previous;
        self.context_target = saved;
        result
    }

    /// 显式引用当前目标时沿用选人序号和中心。重新选人时独立编号。
    pub(super) fn with_hit_context(
        &mut self,
        selector: Target,
        primary: Option<UnitId>,
        target: UnitId,
        target_index: usize,
        hit_index: usize,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut frame = self
            .target_frame
            .filter(|_| selector == Target::ContextTarget)
            .unwrap_or_else(|| self.target_scope(primary, target_index));
        frame.from_primary |= selector == Target::AbilityTarget;
        frame.hit_index = Some(hit_index);
        self.with_target_scope(target, frame, run)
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
        self.ally_attack_recipients(actor)
            .ok_or_else(|| "attack target list does not belong to callback owner".into())
    }

    fn ally_attack_hit_enemy(&self, actor: UnitId) -> bool {
        self.ally_attack_recipients(actor).is_some_and(|targets| {
            targets
                .iter()
                .any(|&i| self.units[i.index()].ally != self.units[actor.index()].ally)
        })
    }

    fn ally_attack_recipients(&self, actor: UnitId) -> Option<&[UnitId]> {
        if self.attack.owner == Some(actor) {
            return None;
        }
        self.finished_attack_recipients(actor)
    }

    /// 攻击者和同侧监听者共用直接收尾时冻结的前缀，排除回调内临时追加的命中。
    pub(super) fn finished_attack_recipients(&self, actor: UnitId) -> Option<&[UnitId]> {
        let source = self.event.source.and_then(Source::unit)?;
        if self.attack.owner != Some(source)
            || self.units[source.index()].ally != self.units[actor.index()].ally
        {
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

    /// 逐人结算可能触发回调的效果。名单在入口固定，目标存活与搭档资格按轮次检查。
    pub(in crate::engine) fn for_each_effect_target(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        mut run: impl FnMut(&mut Self, UnitId) -> Result<(), String>,
    ) -> Result<(), String> {
        let targets = self.targets(actor, action, target)?;
        self.for_each_active(actor, targets, |state, i| {
            if state.units[i.index()].alive() {
                run(state, i)?;
            }
            Ok(())
        })
    }

    fn apply_selected_targets(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        mut targets: Targets,
        mut frame: state::TargetFrame,
        effects: &[Effect],
    ) -> Result<(), String> {
        let saved = self.attack.guard_candidate;
        self.attack.guard_candidate =
            self.guard_candidate(actor, Target::AllEnemies, targets.as_mut_slice());
        let result = self.for_each_active(actor, targets.enumerate(), |state, (index, target)| {
            if state.units[target.index()].alive() {
                frame.target_index = index + 1;
                state.with_target_scope(target, frame, |state| {
                    state.apply_effects(actor, action, effects)
                })?;
            }
            Ok(())
        });
        self.attack.guard_candidate = saved;
        result
    }

    /// 为新选中的目标建立独立序号。
    pub(in crate::engine) fn apply_to_context_target(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
        action: crate::engine::EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        let affects_speed = matches!(
            effect,
            Effect::AddModifier { .. }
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
                | Effect::SpendPunchlines { .. }
                | Effect::RandomInteger { .. }
                | Effect::SetScopedDynamicValue { .. }
                | Effect::WithDynamicScope { .. }
        );
        self.effect_step(affects_speed, |state| {
            state.apply_effect_inner(actor, action, effect)
        })
    }

    /// 心控已经绑定定义，沿用单个效果的执行预算、监听刷新和速度同步。
    pub(super) fn apply_control_status(
        &mut self,
        owner: UnitId,
        key: ModifierId,
    ) -> Result<(), String> {
        self.effect_step(true, |state| {
            state.add_modifier(
                owner,
                state.modifier_index[key].name.into(),
                key,
                &crate::expression::Expression::Constant { value: 1. },
                Target::AbilityTarget,
            )
        })
    }

    pub(super) fn effect_step(
        &mut self,
        affects_speed: bool,
        apply: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.effect_depth == 0 {
            self.effect_steps = 0;
        }
        if self.effect_depth >= 64 || self.effect_steps >= 100_000 {
            return Err("runtime effect budget exceeded".into());
        }
        self.effect_depth += 1;
        self.effect_steps += 1;
        let result = apply(self);
        self.effect_depth -= 1;
        result?;
        self.refresh_ordered()?;
        if (!self.speed_targets.is_empty()
            || self.summons.iter().any(|s| !s.speed_links.is_empty()))
            && affects_speed
        {
            self.sync_speeds()?;
        }
        Ok(())
    }

    /// 损血归零到判定无法战斗之间，本人仍可记录本次损失和状态。
    fn state_targets(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        if target == Target::SelfUnit
            && self.units[actor.index()].pending_zero
            && self.event.target == Some(actor)
        {
            return Ok(Targets::One(Some(actor)));
        }
        self.targets(actor, action, target)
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
            Target::ContextTarget => self.context_target?,
            _ => return None,
        };
        (selected == recipient && self.units[recipient.index()].pending_zero).then_some(recipient)
    }

    /// 按效果分支修改资源、属性、变量或排队请求。
    pub(super) fn apply_effect_inner(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        if !self.attack.is_current(actor, self.event_depth) && attack::starts_attack(effect) {
            return self.attack_scope(actor, action, attack::Scope::Listener(effect));
        }
        match *effect {
            Effect::GuardAttackTarget => {
                if !matches!(self.reaction, Some(Reaction::Guard)) {
                    return Err("guard requires before_front_character_damage".into());
                }
                self.attack.guarded_target = self.event.target;
            }
            Effect::PreventDeathByHealer { ratio, flat } => {
                self.prevent_death_by_healer(actor, action, ratio, flat)?
            }
            Effect::PreventDeathHeal { fraction } => {
                self.prevent_death_heal(action, fraction, false)?
            }
            Effect::PreventDeathHealBeforeDispel { fraction } => {
                self.prevent_death_heal(action, fraction, true)?
            }
            Effect::RedistributeModifier { ref id, from_exit } => {
                self.redistribute_modifier(actor, action, id, from_exit)?;
            }
            Effect::TransferModifier { ref id, target } => {
                self.transfer_modifier(actor, action, id, target)?;
            }
            Effect::TrueDamage { ref amount, .. }
            | Effect::EventSourceTrueDamage { ref amount } => {
                let amount = finite(self.evaluate(actor, amount)?, "true damage")?;
                if amount < 0. {
                    return Err("negative true damage".into());
                }
                if amount > 0. {
                    let (source, target) = if let Effect::TrueDamage { target, .. } = effect {
                        (self.attack_source(actor), *target)
                    } else {
                        (
                            self.event.source.ok_or("missing damage source")?,
                            Target::EventTarget,
                        )
                    };
                    for victim in self.targets(actor, action, target)? {
                        if !self.units[victim.index()].alive() {
                            continue;
                        }
                        let saved = self.damage_attack_type.replace(AttackType::TrueDamage);
                        let result =
                            self.resolve_hit(source, victim, action, DamageResult::plain(amount));
                        self.damage_attack_type = saved;
                        result?;
                    }
                }
            }
            Effect::MaxHpTrueDamage { target, .. } | Effect::FixedDamage { target } => {
                let ratio = match *effect {
                    Effect::MaxHpTrueDamage { ratio, .. } => ratio,
                    _ => 0.,
                };
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid max HP damage ratio".into());
                }
                if self.ensure_attack(actor, action)? {
                    let opened = self.begin_segment();
                    let mut victims = self.targets(actor, action, target)?;
                    self.before_attack_hits(actor, action, victims.as_mut_slice())?;
                    let guard = self.guard_candidate(actor, target, victims.as_mut_slice());
                    for victim in victims {
                        if !self.units[victim.index()].alive() {
                            continue;
                        }
                        let source = self.attack_source(actor);
                        if !self.before_being_attacked(source, victim, action)? {
                            continue;
                        }
                        if guard == Some(victim) {
                            self.offer_attack_guard(actor, action, victim)?;
                        }
                        let amount = if matches!(effect, Effect::FixedDamage { .. }) {
                            self.units[victim.index()].hp
                        } else {
                            finite(
                                self.units[victim.index()].health.max_hp * ratio,
                                "true damage",
                            )?
                        };
                        self.record_attack_recipient(actor, victim, target);
                        let saved = self.damage_attack_type.replace(AttackType::TrueDamage);
                        let result =
                            self.resolve_hit(source, victim, action, DamageResult::plain(amount));
                        self.damage_attack_type = saved;
                        result?;
                    }
                    self.end_segment(actor, action, opened)?;
                }
            }
            Effect::DeploySingleUseSummon {
                action: ref id,
                immediate,
            } => self.deploy_single_use_summon(actor, id.into(), immediate)?,
            Effect::ResumeSummon => {
                let mut active = self.summons.iter().enumerate().filter(|(_, summon)| {
                    let axis = &self.axes[summon.axis];
                    axis.unit() == actor
                        && axis.active(&self.units)
                        && !matches!(summon.action.effects.last(), Some(Effect::DismissSummon))
                });
                if let Some((index, _)) = active.next() {
                    if active.next().is_some() {
                        return Err("resume requires one active permanent summon".into());
                    }
                    self.enqueue_summon(actor, SummonId(index), state::TargetPolicy::ResumeSummon)?;
                }
            }
            Effect::ControlSummon {
                ref id,
                active,
                immediate,
            } => {
                let index = self
                    .summons
                    .iter()
                    .position(|summon| {
                        let axis = &self.axes[summon.axis];
                        axis.unit() == actor
                            && matches!(&axis.id, EventId::Axis(name) if name == id)
                    })
                    .ok_or_else(|| format!("unknown controlled summon {id}"))?;
                if !self.summons[index].controlled {
                    return Err(format!("summon {id} is not controllable"));
                }
                let axis = self.summons[index].axis;
                if self.axes[axis].dormant == active {
                    self.axes[axis].remaining = DISTANCE;
                    self.axes[axis].next_shift = 0.;
                    self.axes[axis].dormant = !active;
                    if !active {
                        self.retire_summon_bonuses(index);
                    }
                    trace!(
                        self,
                        if active {
                            "summon_spawn"
                        } else {
                            "summon_despawn"
                        },
                        TraceAxis(axis),
                        Some(actor),
                        None,
                        None,
                        None
                    );
                }
                if immediate && active {
                    self.enqueue_summon(actor, SummonId(index), state::TargetPolicy::Normal)?;
                }
            }
            Effect::DismissSummon => {
                let i = self.current_summon.ok_or("dismiss requires a summon")?;
                let axis = self.summons[i.0].axis;
                // 插入的即时副本借用动作，保留场上同类召唤物的自然回合。
                if self.turn.map(state::NaturalTurn::axis) == Some(axis) {
                    self.axes[axis].dormant = true;
                    self.retire_summon_bonuses(i.0);
                    trace!(
                        self,
                        "summon_despawn",
                        TraceAxis(axis),
                        Some(actor),
                        None,
                        None,
                        None
                    );
                }
            }
            Effect::PerformerArea { technique } => {
                self.unit_attack(actor, action, SkillAttack::Area { technique })?
            }
            Effect::PerformerSequence => self.unit_attack(actor, action, SkillAttack::Sequence)?,
            Effect::GainPunchlines { amount } => {
                self.gain_punchlines(Some(actor), action, amount)?
            }
            Effect::GainDynamicPunchlines { ref amount } => {
                let gain = self.evaluate(actor, amount)?;
                self.gain_punchlines(Some(actor), action, gain)?;
            }
            Effect::SpendPunchlines { amount, ref result } => {
                let paid = self.independents.punchlines.floor().min(f64::from(amount));
                self.independents.punchlines -= paid;
                self.write_dynamic_value(actor, actor, result, paid)?;
            }
            Effect::ExtraMoment { punchlines } => {
                if !punchlines.is_finite()
                    || punchlines < 0.
                    || self.input.mechanics.aha_moment.is_none()
                {
                    return Err("invalid extra moment".into());
                }
                self.independents.extra_moments.push_back(punchlines);
            }
            Effect::GainBanger { amount } => self.gain_banger(actor, amount)?,
            Effect::GiveBanger { target, amount } => {
                self.for_each_effect_target(actor, action, target, |state, i| {
                    state.gain_banger(i, amount)
                })?;
            }
            Effect::RequestElation {
                target,
                punchlines,
                promoted_multiplier,
                promoted_share,
            } => {
                self.for_each_effect_target(actor, action, target, |state, i| {
                    state.request_elation(actor, i, punchlines, promoted_multiplier, promoted_share)
                })?;
            }
            Effect::ReplayUltimateOrExtraTurn => self.replay_ultimate_or_extra_turn()?,
            Effect::ElationAdditionalDamage {
                element,
                ratio,
                target,
                highest_banger,
            } => {
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid elation additional ratio".into());
                }
                let points = if highest_banger {
                    self.highest_banger()
                } else {
                    self.banger(actor)
                };
                self.elation_hit_at(
                    actor,
                    action,
                    element,
                    (ratio, points),
                    DamageSequence::Additional {
                        counts_as_hit: false,
                    },
                    target,
                )?;
            }
            Effect::SplitElationDamage { element, ratio } => {
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid split elation ratio".into());
                }
                if self.ensure_attack(actor, action)? {
                    let count = self
                        .targets(actor, action, Target::AllEnemies)?
                        .as_mut_slice()
                        .len();
                    if count > 0 {
                        self.elation_hit(
                            actor,
                            action,
                            element,
                            ratio / count as f64,
                            DamageSequence::Attack(1),
                            Target::AllEnemies,
                        )?;
                    }
                }
            }
            Effect::BoostMomentSpeed { amount } => self.boost_moment_speed(amount)?,
            Effect::AdvanceMoment { fraction } => {
                if !(0.0..=1.).contains(&fraction) {
                    return Err("invalid moment advance".into());
                }
                if !self.allows_advance(actor, None) {
                    return Ok(());
                }
                let (index, axis) = self
                    .axes
                    .iter_mut()
                    .enumerate()
                    .find(|(_, axis)| {
                        matches!(&axis.id, EventId::Axis(name) if name == MOMENT_AXIS)
                            && matches!(axis.kind, AxisKind::Independent(_))
                    })
                    .ok_or("missing moment axis")?;
                axis.remaining = (axis.remaining - DISTANCE * fraction).max(0.);
                #[cfg(feature = "diagnostics")]
                self.emit(
                    "advance",
                    actor,
                    Some(Source::Axis(index)),
                    Some(action.label()),
                    Some(self.axes[index].remaining),
                    None,
                );
                #[cfg(not(feature = "diagnostics"))]
                let _ = index;
            }
            Effect::EmanatorDamage { ratio } => {
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid emanator ratio".into());
                }
                if let Some((source, element, alias)) = self.emanator_hit()? {
                    self.attack_type_aliases
                        .push((source, AttackType::Elation, alias));
                    let result = self.elation_hit(
                        source,
                        action,
                        element,
                        ratio,
                        DamageSequence::Additional {
                            counts_as_hit: false,
                        },
                        Target::AllEnemies,
                    );
                    self.attack_type_aliases.pop();
                    result?;
                }
            }
            Effect::ElationDamage {
                element,
                ratio,
                target,
            } => {
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid elation ratio".into());
                }
                if self.ensure_attack(actor, action)? {
                    self.elation_hit(
                        actor,
                        action,
                        element,
                        ratio,
                        DamageSequence::Attack(1),
                        target,
                    )?;
                }
            }
            Effect::SplitMomentDamage { ratio } => {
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
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid moment share".into());
                }
                let mut targets = self.targets(actor, action, Target::AllEnemies)?;
                let count = targets.as_mut_slice().len();
                if let Some(share) = AhaMoment::split_damage(total, ratio, count) {
                    let amount = finite(share, "moment share")?;
                    let saved = self.damage_attack_type.replace(AttackType::TrueDamage);
                    let result = targets.try_for_each(|victim| {
                        if self.units[victim.index()].alive() {
                            self.resolve_hit(
                                actor.into(),
                                victim,
                                action,
                                DamageResult::plain(amount),
                            )?;
                        }
                        Ok::<_, String>(())
                    });
                    self.damage_attack_type = saved;
                    result?;
                }
            }
            Effect::SetSharedPhaseThreshold { ref key, threshold } => {
                self.set_phase_threshold(key, threshold)?
            }
            Effect::SetSharedPhase { ref key, active } => self.set_shared_phase(key, active)?,
            Effect::Linked { event } => self.linked_event(actor, event)?,
            Effect::SummonEnemy {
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
                self.summon_enemy(actor, None, position, inherit_hp, delay_ratio)?;
            }
            Effect::SummonEnemyAt {
                reserve,
                position,
                inherit_hp,
                delay_ratio,
            } => {
                self.summon_enemy(actor, Some(reserve), position, inherit_hp, delay_ratio)?;
            }
            Effect::SummonMemosprite { ref id } => self.summon_memosprite(actor, *id)?,
            Effect::SummonMemospriteAtHp { ref id, fraction } => {
                self.summon_memosprite_at_hp(actor, *id, Some(fraction))?;
            }
            Effect::DismissMemosprite { ref id } => self.dismiss_memosprite(actor, *id)?,
            Effect::RandomInteger { ref key, min, max } => {
                let value = f64::from(self.draw_effect_integer(actor, action, min, max)?);
                self.set_dynamic_value(
                    actor,
                    action,
                    key,
                    &crate::expression::Expression::Constant { value },
                    Target::SelfUnit,
                )?;
            }
            Effect::DynamicChance {
                ref probability,
                ref effects,
            } => {
                let rate = self.evaluate(actor, probability)?.clamp(0., 1.);
                if self.check_chance(actor, action, actor, Chance::Fixed(rate), false)? {
                    self.apply_effects(actor, action, effects)?;
                }
            }
            Effect::Chance {
                chance,
                target,
                ref effects,
            } => {
                chance.validate()?;
                let pending = self.pending_chance_target(actor, target);
                let recipients = match pending {
                    Some(i) => Targets::One(Some(i)),
                    None => self.targets(actor, action, target)?,
                };
                self.for_each_active(
                    actor,
                    recipients.enumerate(),
                    |state, (index, recipient)| {
                        if (state.units[recipient.index()].alive() || pending == Some(recipient))
                            && state.check_chance(actor, action, recipient, chance, false)?
                        {
                            if target == Target::ContextTarget {
                                state.apply_effects(actor, action, effects)?;
                            } else {
                                let mut frame = state.target_scope(state.bound_target, index + 1);
                                frame.from_primary = target == Target::AbilityTarget;
                                state.with_target_scope(recipient, frame, |state| {
                                    state.apply_effects(actor, action, effects)
                                })?;
                            }
                        }
                        Ok(())
                    },
                )?;
            }
            Effect::Dispel { kind, target, .. } | Effect::DispelLatest { kind, target } => {
                let order = match effect {
                    Effect::Dispel { count: Some(0), .. } => {
                        return Err("dispel requires a positive count".into());
                    }
                    Effect::Dispel { count, .. } => control::DispelOrder::Oldest(*count),
                    _ => control::DispelOrder::Latest,
                };
                for recipient in self.targets(actor, action, target)? {
                    self.dispel(actor, recipient, target, kind, order)?;
                }
            }
            Effect::SuspendCycleCountdown { duration_av } => {
                if !duration_av.is_finite() || duration_av <= 0.0 {
                    return Err("cycle suspension requires finite positive AV".into());
                }
                self.cycle_suspension.start(duration_av);
            }
            Effect::SuspendEnemyActions { duration_av } => {
                if !duration_av.is_finite() || duration_av <= 0.0 {
                    return Err("enemy timeline suspension requires finite positive AV".into());
                }
                if self.enemy_timeline_suspension.start(duration_av) {
                    trace!(
                        self,
                        "enemy_timeline_suspension_start",
                        actor,
                        None,
                        Some(action.label()),
                        Some(duration_av),
                        None
                    );
                }
            }
            Effect::WithDynamicScope { scope, ref effects } => {
                self.dynamic_scopes.push(actor, scope);
                #[cfg(feature = "diagnostics")]
                if self.trace {
                    trace!(
                        self,
                        &format!("{}_scope_enter", scope.name()),
                        actor,
                        Some(actor),
                        Some(action.label()),
                        None,
                        None,
                    );
                }
                let result = self.apply_effects(actor, action, effects);
                self.dynamic_scopes.pop();
                #[cfg(feature = "diagnostics")]
                if self.trace {
                    trace!(
                        self,
                        &format!("{}_scope_exit", scope.name()),
                        actor,
                        Some(actor),
                        Some(action.label()),
                        None,
                        None,
                    );
                }
                result?;
            }
            Effect::SetScopedDynamicValue {
                scope,
                id,
                ref value,
            } => {
                let amount = self.evaluate(actor, value)?;
                self.dynamic_scopes.set(actor, scope, id, amount)?;
                #[cfg(feature = "diagnostics")]
                if self.trace {
                    trace!(
                        self,
                        &format!("{}_dynamic_value", scope.name()),
                        actor,
                        Some(actor),
                        Some(&format!("slot {}", id.index())),
                        Some(amount),
                        None,
                    );
                }
            }
            Effect::CriticalAdditionalDamage {
                element,
                ratio,
                crit_damage,
            } => {
                if !ratio.is_finite() || ratio < 0. || !crit_damage.is_finite() || crit_damage < 0.
                {
                    return Err("invalid critical additional damage".into());
                }
                self.with_damage_element(
                    actor,
                    action,
                    DamageElement::Fixed { element },
                    AttackType::Pursued,
                    |state| {
                        let base =
                            finite(state.scale(actor, Scale::Attack)? * ratio, "base damage")?;
                        state.critical_additional_damage(actor, action, base, crit_damage)
                    },
                )?;
            }
            Effect::DerivedDamage {
                source,
                ref amount,
                final_formula,
                target,
            } => {
                if let Some(source) =
                    self.condition_unit(actor, &source, "derived damage source")?
                {
                    let base = finite(self.evaluate(actor, amount)?, "derived damage")?;
                    if base < 0. {
                        return Err("negative derived damage".into());
                    }
                    if base > 0. {
                        let snapshot = self.modifier_snapshot.take();
                        let summon = self.current_summon.take();
                        let result = self.with_damage_element(
                            source,
                            action,
                            DamageElement::Unit {
                                target: Target::SelfUnit,
                            },
                            AttackType::Pursued,
                            |state| {
                                state.formula_hit::<true>(
                                    source,
                                    action,
                                    base,
                                    final_formula,
                                    final_formula == FinalFormulaType::Default,
                                    target,
                                )
                            },
                        );
                        self.current_summon = summon;
                        self.modifier_snapshot = snapshot;
                        result?;
                    }
                }
            }
            Effect::AdditionalDamage {
                from_context,
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                counts_as_hit,
            } => {
                let actor = if from_context {
                    self.context_target
                        .ok_or("additional damage requires context target")?
                } else {
                    actor
                };
                hits::validate_elemental_attack(attack_type)?;
                let (ratio, flat) = self.damage_coefficients(actor, ratio, flat)?;
                let snapshot = if from_context {
                    self.modifier_snapshot.take()
                } else {
                    None
                };
                let summon = self.current_summon;
                if from_context {
                    self.current_summon = None;
                }
                let result =
                    self.with_damage_element(actor, action, element, attack_type, |state| {
                        let base = {
                            let value = match state.modifier_snapshot.as_deref() {
                                Some((e, stats))
                                    if !from_context
                                        && matches!(scale, Scale::Attack)
                                        && Some(*e) == state.damage_element =>
                                {
                                    stats.attack
                                }
                                _ => state.scale(actor, scale)?,
                            };
                            finite(value * ratio + flat, "base damage")?
                        };
                        state.damage_hits(
                            actor,
                            action,
                            base,
                            DamageSequence::Additional { counts_as_hit },
                            can_crit,
                            target,
                        )
                    });
                if from_context {
                    self.modifier_snapshot = snapshot;
                }
                self.current_summon = summon;
                result?;
            }
            Effect::TraitDamage {
                element,
                amount,
                target,
            } => {
                if self.ensure_attack(actor, action)? {
                    self.with_damage_element(
                        actor,
                        action,
                        DamageElement::Fixed { element },
                        AttackType::Pursued,
                        |state| {
                            state.formula_hit::<false>(
                                actor,
                                action,
                                amount,
                                FinalFormulaType::ByBaseDamage,
                                false,
                                target,
                            )
                        },
                    )?;
                }
            }
            Effect::ElementalDamage {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                ..
            }
            | Effect::FormulaDamage {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
                ..
            } => {
                let formula = match effect {
                    Effect::FormulaDamage { final_formula, .. } => *final_formula,
                    _ => FinalFormulaType::Default,
                };
                hits::validate_elemental_attack(attack_type)?;
                if !self.ensure_attack(actor, action)? {
                    return Ok(());
                }
                let (ratio, flat) = self.damage_coefficients(actor, ratio, flat)?;
                let base = finite(self.scale(actor, scale)? * ratio + flat, "base damage")?;
                self.with_damage_element(actor, action, element, attack_type, |state| {
                    state.formula_hit::<false>(actor, action, base, formula, can_crit, target)
                })?;
            }
            Effect::DynamicDamage {
                scale,
                ref ratio,
                ref flat,
                hits,
                can_crit,
                target,
            }
            | Effect::DynamicElementalDamage {
                scale,
                ref ratio,
                ref flat,
                hits,
                can_crit,
                target,
                ..
            } => {
                let elemental = if let Effect::DynamicElementalDamage {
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
                            let (ratio, flat) = state.damage_coefficients(actor, ratio, flat)?;
                            let base =
                                finite(state.scale(actor, scale)? * ratio + flat, "base damage")?;
                            state.dynamic_hit_in_batch(actor, action, base, can_crit, batch)
                        })
                    };
                    if let Some((element, kind)) = elemental {
                        state.with_damage_element(actor, action, element, kind, run)?;
                    } else {
                        run(state)?;
                    }
                    state.end_segment(actor, action, segment)
                })?;
            }
            Effect::AttackFinish => self.finish_attack_marker(actor, action)?,
            Effect::AttackSegment { ref effects } => {
                if self.ensure_attack(actor, action)? {
                    let opened = self.begin_segment();
                    self.apply_effects(actor, action, effects)?;
                    self.end_segment(actor, action, opened)?;
                }
            }
            Effect::JointAttack { ref effects } => self.joint_attack(actor, action, effects)?,
            Effect::AttackInstance { ref effects } => {
                self.attack_scope(actor, action, attack::Scope::Explicit(effects))?;
            }
            Effect::LinkedAttackInstance {
                ref memosprite,
                ref effects,
            } => {
                if let Some(partner) = self.linked_attacker(actor, *memosprite, effects)? {
                    self.attack_scope(partner, action, attack::Scope::Linked(effects))?;
                }
            }
            Effect::WithAttackTypeAlias {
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
            Effect::ForEachAttackTarget { ref effects } => {
                let recipients: Targets = self
                    .attack_recipients(actor, effect)?
                    .iter()
                    .copied()
                    .collect();
                self.apply_selected_targets(
                    actor,
                    action,
                    recipients,
                    self.target_scope(self.bound_target, 1),
                    effects,
                )?;
            }
            Effect::WithTargets {
                selection,
                ref effects,
            } => {
                let (targets, frame) = self.select_group(actor, action, selection)?;
                self.apply_selected_targets(actor, action, targets, frame, effects)?;
            }
            Effect::ChoosePartyMember { ref effects } => {
                let side = if self.units[actor.index()].ally {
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
            Effect::WithScoredEnemy {
                ref key,
                manual,
                ref effects,
            } => {
                if let Some(i) = self.scored_enemy(actor, action, key, manual)? {
                    self.apply_to_context_target(actor, action, i, 1, effects)?;
                }
            }
            Effect::WithEnemyTargets {
                selection,
                ref effects,
            } => {
                let selector = match selection {
                    EnemyTargetSelection::All => Target::AllEnemies,
                    EnemyTargetSelection::RandomUniform => Target::EnemyRandomUniform,
                };
                let targets = self.targets(actor, action, selector)?;
                self.apply_selected_targets(
                    actor,
                    action,
                    targets,
                    self.target_scope(self.bound_target, 1),
                    effects,
                )?;
            }

            Effect::PreselectedVolley {
                ref count,
                ref opening,
                ref effects,
            } => {
                let count = self.evaluate(actor, count)?;
                if !(0.0..=f64::from(u8::MAX)).contains(&count) || count.fract() != 0.0 {
                    return Err("volley count must be an integer in 0..=255".into());
                }
                let mut targets = Vec::with_capacity(count as usize);
                for _ in 0..count as u8 {
                    let Some(i) = self.random_enemy(actor, action, Target::EnemyRandomUniform)?
                    else {
                        break;
                    };
                    targets.push(i);
                }
                self.apply_effects(actor, action, opening)?;
                self.for_each_active(actor, targets.into_iter().enumerate(), |state, (n, i)| {
                    if state.selectable(actor, i) {
                        state.apply_to_context_target(actor, action, i, n + 1, effects)?;
                    }
                    Ok(())
                })?;
            }
            Effect::DynamicBounce {
                ref hits,
                selection,
                repeat_factor,
                ref effects,
            } => {
                let count = self.evaluate(actor, hits)?;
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
            Effect::SelectNextEnemy { target } => {
                target.validate_segment_selector()?;
                self.bound_target = self.targets(actor, action, target)?.next();
            }
            Effect::RetargetAttackRandom {
                ref effects,
                ref empty_effects,
            } => {
                let mut choices: Targets = self
                    .attack_recipients(actor, effect)?
                    .iter()
                    .copied()
                    .filter(|&i| self.units[i.index()].alive())
                    .collect();
                let choices = choices.as_mut_slice();
                if choices.is_empty() {
                    self.apply_effects(actor, action, empty_effects)?;
                } else {
                    let selected =
                        self.draw_target(actor, action, choices, rng::TargetDraw::HitRetarget)?;
                    self.apply_to_context_target(actor, action, selected, 1, effects)?;
                }
            }
            Effect::ImplantRandomWeakness {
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
            Effect::AddModifier {
                ref id,
                ref stacks,
                target,
            } => self.add_modifier(
                actor,
                action,
                self.modifier_index.required(id)?,
                stacks,
                target,
            )?,
            Effect::AddModifierStacks {
                ref id,
                amount,
                target,
                from_any_source,
            } => {
                if let Some(key) = self.modifier_index.resolve(id) {
                    let summon = self.modifier_summon(target);
                    for recipient in self.targets(actor, action, target)? {
                        let changed = self
                            .effect_modifiers(recipient, summon)
                            .add_existing_stacks(key, (!from_any_source).then_some(actor), amount);
                        if changed && summon.is_none() {
                            self.update_status_links(recipient, key, None)?;
                            self.refresh_modified_hp(recipient)?;
                            if self.modifier_index[key]
                                .status
                                .is_some_and(|r| r.kind == StatusKind::Buff)
                            {
                                self.dispatch_status(
                                    BattleEvent::BuffApplied,
                                    actor,
                                    action,
                                    recipient,
                                    key,
                                )?;
                            }
                        }
                    }
                }
            }
            Effect::RevokeModifier { ref id } => self.revoke_modifier(actor, id)?,
            Effect::RemoveDots { target } => {
                self.for_each_effect_target(actor, action, target, |state, victim| {
                    state.remove_dots(actor, victim)
                })?;
            }
            Effect::RemoveModifier {
                ref id,
                from_any_source,
                target,
            } => self.remove_modifier(actor, action, id, from_any_source, target)?,
            Effect::Limited {
                scope,
                key,
                max_uses,
                ref effects,
            } => {
                let owner = self.current_summon.map_or(Source::Unit(actor), |s| {
                    Source::Axis(self.summons[s.0].axis)
                });
                if self.limits.consume(scope, owner, key, max_uses)? {
                    self.apply_effects(actor, action, effects)?;
                }
            }
            Effect::Conditional {
                ref condition,
                ref then_effects,
                ref else_effects,
            } => {
                let branch = if self.condition(actor, condition)? {
                    then_effects
                } else {
                    else_effects
                };
                self.apply_effects(actor, action, branch)?;
            }
            Effect::Repeat {
                ref count,
                ref effects,
            } => {
                // Evaluate once at loop entry; the body may mutate the source value.
                let count = self.evaluate(actor, count)?;
                if count < 0.0 || count > 10_000.0 || count.fract() != 0.0 {
                    return Err("repeat count must be an integer in 0..10000".into());
                }
                self.for_each_active(actor, 0..count as u32, |state, _| {
                    state.apply_effects(actor, action, effects)
                })?;
            }
            Effect::ScheduleEvent { ref id, delay } => self.schedule_event(actor, id, delay)?,
            Effect::SetTimer {
                ref key,
                speed,
                ref remaining_av,
            } => {
                let av = self.evaluate(actor, remaining_av)?;
                self.set_timer(actor, key, speed, av, None)?;
            }
            Effect::SetTimerSpeed { ref key, ref speed } => {
                let speed = self.evaluate(actor, speed)?;
                self.set_timer_speed(actor, key, speed)?;
            }
            Effect::ActImmediately => self.make_unit_ready(actor)?,
            Effect::MakeTargetReady { target } => {
                for recipient in self.targets(actor, action, target)? {
                    if self.allows_advance(actor, Some(recipient)) {
                        self.make_unit_ready(recipient)?;
                    }
                }
            }
            Effect::SetLocalVariable { id, ref value } => {
                self.set_local_variable(actor, action, id, value)?
            }
            Effect::SetDynamicValue {
                ref key,
                ref value,
                target,
            } => self.set_dynamic_value(actor, action, key, value, target)?,
            Effect::DynamicEnergy { ref amount, target } => {
                let value = self.evaluate(actor, amount)?;
                self.apply_effect(
                    actor,
                    action,
                    &Effect::Energy {
                        amount: value,
                        target,
                    },
                )?;
            }
            Effect::Damage {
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
                let base = finite(self.scale(actor, scale)? * ratio + flat, "base damage")?;
                self.damage_hits(
                    actor,
                    action,
                    base,
                    DamageSequence::Attack(hits),
                    can_crit,
                    target,
                )?;
            }
            Effect::ResetHpLoss { target } => {
                for recipient in self.targets(actor, action, target)? {
                    self.units[recipient.index()].health.accumulated_hp_loss = 0.0;
                }
            }
            Effect::PreventFormDeath { heal_ratio } => {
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
            Effect::RestoreEventHp { fraction } => {
                self.restore_event_hp(actor, action, |max_hp| {
                    if !(fraction > 0.0 && fraction <= 1.0) {
                        return Err("restored HP fraction must be in (0, 1]".into());
                    }
                    Ok(max_hp * fraction)
                })?;
            }
            Effect::RestoreEventHpPoints { amount } => {
                self.restore_event_hp(actor, action, |_| {
                    if !amount.is_finite() || amount <= 0.0 {
                        return Err("restored HP amount must be finite and positive".into());
                    }
                    Ok(amount)
                })?;
            }
            Effect::Heal {
                scale,
                ratio,
                flat,
                target,
            } => {
                let base = finite(self.scale(actor, scale)? * ratio + flat, "base healing")?;
                self.heal_targets(actor, actor, action, target, base)?;
            }
            Effect::SetMemospriteHp { ref amount, target } => {
                let points = self.evaluate(actor, amount)?;
                self.set_memosprite_hp(actor, action, target, points)?;
            }
            Effect::SupplyMemospriteHp { ref amount, target } => {
                let points = self.evaluate(actor, amount)?;
                self.supply_memosprite_hp(actor, action, target, points)?;
            }
            Effect::DynamicHeal { ref amount, target } => {
                let base = self.evaluate(actor, amount)?;
                self.heal_targets(actor, actor, action, target, base)?;
            }
            Effect::HealBy {
                healer,
                ref amount,
                target,
            } => {
                let healer = self.expression_target(actor, healer)?;
                let base = self.evaluate(actor, amount)?;
                self.heal_targets(actor, healer, action, target, base)?;
            }
            Effect::ForceDefeatSelf => self.force_defeat_self(actor, action)?,
            Effect::SetHpFraction { fraction, target } => {
                self.set_hp_fraction(actor, action, target, fraction)?;
            }
            Effect::ConsumeHp {
                ref cost,
                minimum_hp,
                target,
            } => {
                self.consume_hp(actor, action, target, cost, minimum_hp)?;
            }
            Effect::Shield {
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
            Effect::TeamShield { key, ref amount } => {
                let base = self.evaluate(actor, amount)?;
                self.grant_team_shield(actor, action, key, base)?;
            }
            Effect::LayeredShield {
                key,
                mode,
                ref amount,
                ref max_total,
                duration_turns,
                target,
            } => {
                let amount = self.evaluate(actor, amount)?;
                let max_total = self.evaluate(actor, max_total)?;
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
            Effect::Energy { amount, target } => {
                self.energy_targets(
                    actor,
                    action,
                    target,
                    amount,
                    resources::ResourceOrigin::FixedEffect,
                )?;
            }
            Effect::RegenerateEnergy { ref amount, target } => {
                let base = self.evaluate(actor, amount)?;
                if base < 0.0 {
                    return Err("negative regular energy gain".into());
                }
                self.energy_targets(
                    actor,
                    action,
                    target,
                    base,
                    resources::ResourceOrigin::RegularEffect,
                )?;
            }
            Effect::UltimateResource { ref amount, target } => {
                let amount = self.evaluate(actor, amount)?;
                self.change_ultimate_resource(actor, action, target, amount)?;
            }
            Effect::SetEnemyFormation { present } => self.set_enemy_formation(actor, present)?,
            Effect::ActivateUltimate { target } | Effect::FillUltimate { target } => {
                let fill = matches!(effect, Effect::FillUltimate { .. });
                self.for_each_effect_target(actor, action, target, |state, recipient| {
                    state.activate_ultimate(fill, actor, recipient, action)
                })?;
            }
            Effect::RecoverSkillPoints {
                amount,
                ref reserve,
                cap,
            } => self.recover_skill_points(actor, action, amount, reserve, cap)?,
            Effect::RefillSkillPoints { ref reserve } => {
                if self.event.source.and_then(Source::unit).is_some_and(|i| {
                    self.units[i.index()].ally == self.units[actor.index()].ally
                        && self.is_participating_character(i)
                }) {
                    self.refill_skill_points(actor, action, reserve)?;
                }
            }
            Effect::SkillPointCapacity { group, ref amount } => {
                self.set_capacity_bonus(actor, group, self.evaluate(actor, amount)?)?
            }
            Effect::SkillPoints { ref amount } => {
                let points = self.evaluate(actor, amount)?;
                self.change_points(
                    actor,
                    action,
                    points,
                    resources::ResourceOrigin::FixedEffect,
                )?;
            }
            Effect::Advance { fraction, target }
            | Effect::AdvanceNext { fraction, target }
            | Effect::AdvanceByTurn { fraction, target } => {
                for recipient in self.targets(actor, action, target)? {
                    let Some(axis) = self.effect_axis(recipient, target) else {
                        continue;
                    };
                    self.shift_axis(
                        actor,
                        action,
                        axis,
                        fraction,
                        matches!(effect, Effect::AdvanceNext { .. })
                            || (matches!(effect, Effect::AdvanceByTurn { .. })
                                && self.is_turn_axis(axis)),
                        self.self_summon(target),
                    )?;
                }
            }
            Effect::AdvanceWithSummons {
                target,
                ref excluded,
                ref after,
            } => {
                let after = after
                    .as_deref()
                    .map(|name| self.modifier_index.required(name))
                    .transpose()?;
                for recipient in self.targets(actor, action, target)? {
                    if excluded
                        .iter()
                        .any(|&id| id == self.units[recipient.index()].spec.rule_id)
                    {
                        continue;
                    }
                    if !self.allows_advance(actor, Some(recipient)) {
                        continue;
                    }
                    self.advance_with_summons(actor, recipient)?;
                    let Some(id) = after.filter(|_| {
                        self.units[recipient.index()]
                            .axis
                            .is_some_and(|axis| self.ready_group.contains(&axis))
                    }) else {
                        continue;
                    };
                    let saved = self.context_target.replace(recipient);
                    let result = self.add_modifier(
                        actor,
                        action,
                        id,
                        &crate::expression::Expression::Constant { value: 1. },
                        Target::ContextTarget,
                    );
                    self.context_target = saved;
                    result?;
                }
            }
            Effect::AdvanceAxes {
                fraction,
                target,
                scope,
            } => {
                for recipient in self.targets(actor, action, target)? {
                    if scope != AxisScope::Summons {
                        if let Some(axis) = self.units[recipient.index()].axis {
                            self.shift_axis(actor, action, axis, fraction, false, None)?;
                        }
                    }
                    if scope != AxisScope::Primary {
                        for i in 0..self.summons.len() {
                            let axis = self.summons[i].axis;
                            if self.axes[axis].unit() == recipient && !self.axes[axis].dormant {
                                self.shift_axis(actor, action, axis, fraction, false, None)?;
                            }
                        }
                    }
                }
            }
            Effect::Speed { value, target } => {
                for recipient in self.targets(actor, action, target)? {
                    let Some(axis) = self.effect_axis(recipient, target) else {
                        continue;
                    };
                    if self.axes[axis].dormant
                        && self.units[recipient.index()].spec.stats.speed == 0.
                    {
                        continue;
                    }
                    self.check_enemy_spawn_axis(recipient, self.axes[axis].remaining, value)?;
                    let unit = &mut self.axes[axis];
                    if unit.summon().is_some() && (!value.is_finite() || value <= 0.0) {
                        return Err(format!(
                            "traditional summon {} needs finite positive speed",
                            match &unit.id {
                                EventId::Axis(name) => name,
                                _ => unreachable!("summon has a named axis"),
                            }
                        ));
                    }
                    if let Some(i) = unit.summon() {
                        self.summons[i.0].base_speed = value;
                    } else {
                        self.units[recipient.index()].unmodified_speed = value;
                        self.units[recipient.index()].modifiers.speed_dirty = true;
                    }
                    unit.speed = value;
                    #[cfg(feature = "diagnostics")]
                    self.emit(
                        "speed",
                        self.trace_actor(actor, self.self_summon(target)),
                        Some(TraceAxis(axis)),
                        Some(action.label()),
                        Some(value),
                        None,
                    );
                }
            }
            Effect::DotAttack {
                element,
                ratio,
                target,
            } => {
                if self.ensure_attack(actor, action)? {
                    let segment = self.begin_segment();
                    self.hit_targets::<true>(actor, action, target, 1, |state, batch| {
                        let victim = state.context_target.ok_or("missing DOT attack target")?;
                        if !state.before_being_attacked(actor.into(), victim, action)? {
                            return Ok(());
                        }
                        if state.attack.guard_candidate == Some(victim) {
                            state.offer_attack_guard(actor, action, victim)?;
                        }
                        state.record_attack_recipient(actor, victim, target);
                        let snapshot = state.capture_dot(actor, element, ratio)?;
                        state.instant_dot(batch, victim, action, &snapshot)
                    })?;
                    self.end_segment(actor, action, segment)?;
                }
            }
            Effect::DynamicInstantDot {
                element,
                ref ratio,
                target,
            } => {
                let ratio = self.evaluate(actor, ratio)?;
                self.apply_effect_inner(
                    actor,
                    action,
                    &Effect::InstantDot {
                        element,
                        ratio,
                        target,
                    },
                )?;
            }
            Effect::InstantDot {
                element,
                ratio,
                target,
            } => {
                let snapshot = self.capture_dot(actor, element, ratio)?;
                let mut victims = self.targets(actor, action, target)?;
                let mut batch = self.damage_batch(victims.as_mut_slice());
                self.for_each_active(actor, victims, |state, victim| {
                    if state.units[victim.index()].alive() {
                        state.instant_dot(&mut batch, victim, action, &snapshot)?;
                    }
                    Ok(())
                })?;
                self.finish_damage_batch(action, batch)?;
            }
            Effect::ExtendDot {
                element,
                turns,
                target,
            } => {
                self.for_each_effect_target(actor, action, target, |state, victim| {
                    for m in &mut state.units[victim.index()].modifiers.instances {
                        if m.dot_element() == Some(element) {
                            if let Some(left) = &mut m.state.remaining_ticks {
                                *left = left.checked_add(turns).ok_or("DOT lifetime overflow")?;
                            }
                        }
                    }
                    Ok(())
                })?;
            }
            Effect::DetonateRandom { count, target } => {
                self.for_each_effect_target(actor, action, target, |state, victim| {
                    state.detonate_random(actor, action, victim, count)
                })?;
            }
            Effect::Detonate {
                ratio,
                element,
                target,
            } => {
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid detonation ratio".into());
                }
                if ratio > 0. {
                    self.for_each_effect_target(actor, action, target, |state, victim| {
                        state.resolve_dots(victim, Some((ratio, element)))
                    })?;
                }
            }
            Effect::ExitBreakState { target }
            | Effect::SetHiddenWeakness { target, .. }
            | Effect::ResetToughness { target, .. }
            | Effect::ResetToughnessBars { target }
            | Effect::ReduceToughnessRatio { target, .. } => {
                // 亡语发生在零血拦截结束后，允许退场者解除自己的击破。
                let targets = if matches!(
                    effect,
                    Effect::ExitBreakState {
                        target: Target::SelfUnit
                    }
                ) && matches!(self.reaction, Some(Reaction::DeathRattle { recipient, .. }) if recipient == actor)
                {
                    Targets::One(Some(actor))
                } else {
                    self.state_targets(actor, action, target)?
                };
                for (index, id) in targets.into_iter().enumerate() {
                    let frame = self
                        .target_frame
                        .filter(|_| target == Target::ContextTarget)
                        .unwrap_or_else(|| self.target_scope(self.bound_target, index));
                    self.with_target_scope(id, frame, |s| match effect {
                        Effect::ExitBreakState { .. } => s.exit_break_state(id),
                        Effect::SetHiddenWeakness { element, .. } => {
                            s.units[id.index()].secret_weakness = element.map(|e| (e, false));
                            Ok(())
                        }
                        Effect::ResetToughnessBars { .. } => s.reset_toughness_bars(id),
                        Effect::ResetToughness {
                            value,
                            forbid_when_empty,
                            skip_team_lock,
                            ..
                        } => {
                            s.reset_toughness(actor, id, value, *forbid_when_empty, *skip_team_lock)
                        }
                        Effect::ReduceToughnessRatio { ratio, .. } => {
                            s.reduce_toughness_ratio(id, s.evaluate(actor, ratio)?)
                        }
                        _ => unreachable!(),
                    })?;
                }
            }
            Effect::TriggerBreak {
                target,
                ignore_lock,
            } => {
                self.reduce_toughness(
                    actor,
                    action,
                    0.,
                    target,
                    Reduction::Forced { ignore_lock },
                )?;
            }
            Effect::DynamicToughness { ref amount, target } => {
                self.hit_targets::<false>(actor, action, target, 1, |state, _| {
                    let amount = state.evaluate(actor, amount)?;
                    state.reduce_toughness(
                        actor,
                        action,
                        amount,
                        Target::ContextTarget,
                        Reduction::Raw,
                    )
                })?;
            }
            Effect::AdditionalBreakDamage {
                element,
                ref ratio,
                break_damage,
                target,
            } => {
                self.hit_targets::<false>(actor, action, target, 1, |state, _| {
                    let victim = state.context_target.ok_or("missing break damage target")?;
                    let ratio = state.evaluate(actor, ratio)?;
                    state.additional_break_damage(
                        actor,
                        victim,
                        action,
                        element,
                        ratio,
                        break_damage,
                    )
                })?;
            }
            Effect::FixedElementalToughness {
                source,
                ref amount,
                element,
                ignore_weakness,
                break_damage,
                target,
            } => {
                let source = self.expression_target(actor, source)?;
                let mode =
                    Reduction::elemental(element, ignore_weakness, None, None, break_damage)?;
                self.hit_targets::<false>(actor, action, target, 1, |state, _| {
                    let amount = state.evaluate(source, amount)?;
                    state.reduce_toughness(source, action, amount, Target::ContextTarget, mode)
                })?;
            }
            Effect::DynamicElementalToughness {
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
                    break_damage,
                )?;
                self.for_each_active(actor, 1..=usize::from(hits), |state, hit| {
                    state.hit_targets::<false>(actor, action, target, hit, |state, _| {
                        let amount = state.evaluate(actor, amount)?;
                        state.reduce_toughness(actor, action, amount, Target::ContextTarget, mode)
                    })
                })?;
            }
            Effect::Toughness { amount, target } => {
                self.reduce_toughness(actor, action, amount, target, Reduction::Raw)?;
            }
            Effect::ElementalToughness {
                amount,
                element,
                ignore_weakness,
                efficiency,
                super_break,
                break_damage,
                target,
            } => {
                if !amount.is_finite() || amount < 0. {
                    return Err("invalid elemental toughness parameters".into());
                }
                let mode = Reduction::elemental(
                    element,
                    ignore_weakness,
                    Some(efficiency),
                    super_break,
                    break_damage,
                )?;
                self.reduce_toughness(actor, action, amount, target, mode)?;
            }
            Effect::ImaginaryToughness {
                amount,
                break_damage,
                target,
            } => {
                if !amount.is_finite() || amount < 0.0 {
                    return Err("imaginary toughness damage must be finite and non-negative".into());
                }
                self.reduce_toughness(
                    actor,
                    action,
                    amount,
                    target,
                    Reduction::Imaginary(break_damage),
                )?;
            }
            Effect::ContinueTurn => {
                if self.action_caster() != Some(actor) {
                    return Err("continue_turn requires the acting unit".into());
                }
                self.continue_turn = true;
            }
            Effect::RequestExtraTurn { priority } => {
                if self.self_summon(Target::SelfUnit).is_some() {
                    return Err("traditional summons cannot request selectable turns".into());
                }
                self.request_extra_turn(actor, priority)?;
            }
            Effect::RequestAreaSkill { action: ref id } => self.request_area_skill(actor, id)?,
            Effect::CancelOrdered { action: ref id } => self.cancel_ordered(actor, id)?,
            Effect::RequestOrdered {
                action: ref id,
                target,
            } => self.request_ordered(actor, id, target)?,
            Effect::Request {
                kind: RequestKind::InsertEffects,
                action: ref requested_action,
                target,
            } => self.request_insert_effects(actor, requested_action.as_deref(), target)?,
            Effect::Request {
                kind: RequestKind::ExtraSkill,
                action: ref requested_action,
                target,
            } => self.request_extra_skill(actor, requested_action.as_deref(), target)?,
            Effect::Request {
                kind,
                action: ref requested_action,
                target,
            } => {
                for recipient in self.targets(actor, action, target)? {
                    let summon = self.self_summon(target);
                    let selected = requested_action
                        .as_ref()
                        .map(|id| {
                            match summon {
                                Some(i) => {
                                    (&self.summons[i.0].action.id == id).then_some(ActionId(0))
                                }
                                None => self.units[recipient.index()]
                                    .spec
                                    .actions
                                    .find(id, |_| true),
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
            Effect::RequestUniqueFollowUp {
                action: ref id,
                inherit_primary,
            } => {
                if inherit_primary {
                    if self.ally_attack_hit_enemy(actor) {
                        self.request_follow_up_on_ally_attack(actor, id, true)?;
                    }
                } else {
                    self.request_unique_follow_up(actor, id)?;
                }
            }
            Effect::RequestLinkedFollowUp {
                ref memosprite,
                action: ref requested_action,
            } => self.request_linked_follow_up(actor, *memosprite, requested_action)?,
            Effect::RequestFollowUpOnOwnAttack { action: ref id } => {
                if self.attack.owner == Some(actor)
                    && self
                        .finished_attack_recipients(actor)
                        .is_some_and(|targets| {
                            targets.iter().any(|&i| {
                                self.units[i.index()].ally != self.units[actor.index()].ally
                            })
                        })
                {
                    self.request_follow_up_on_ally_attack(actor, id, false)?;
                }
            }
            Effect::RequestFollowUpOnAllyAttack {
                action: ref requested_action,
            } => {
                if self.ally_attack_hit_enemy(actor) {
                    self.request_follow_up_on_ally_attack(actor, requested_action, false)?;
                }
            }
            Effect::RequestCounterOnAllyAttacked {
                action: ref requested_action,
                on_invalid,
                ref on_queued,
            }
            | Effect::RequestFrontCounterOnAllyAttacked {
                action: ref requested_action,
                on_invalid,
                ref on_queued,
            } => {
                let row = if matches!(effect, Effect::RequestFrontCounterOnAllyAttacked { .. }) {
                    BattleRow::Front
                } else {
                    BattleRow::Back
                };
                if self.request_counter_on_ally_attacked(
                    actor,
                    row,
                    requested_action,
                    on_invalid,
                )? {
                    self.apply_effects(actor, action, on_queued)?;
                }
            }
            Effect::RequestReactiveFollowUp {
                action: ref id,
                prefer_source,
            } => self.request_reactive_follow_up(actor, id, prefer_source)?,
            Effect::RequestCounter {
                action: ref requested_action,
            } => {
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
                let selected = self.units[actor.index()]
                    .spec
                    .actions
                    .find(requested_action, |action| {
                        action.kind == ActionKind::FollowUp
                    })
                    .ok_or_else(|| format!("unknown counter follow-up {requested_action:?}"))?;
                if self
                    .primary_candidates(actor, selected)?
                    .any(|candidate| candidate == attacker)
                {
                    self.enqueue(Pending {
                        summon: None,
                        actor,
                        kind: RequestKind::FollowUp,
                        action: Some(selected),
                        primary_target: Some(attacker),
                        target_policy: state::TargetPolicy::Counter,
                    })?;
                }
            }
            Effect::RequestUntargetedDeathRattle {
                action: ref requested_action,
            } => {
                if !matches!(self.reaction,Some(Reaction::DeathRattle{recipient,..}) if recipient==actor)
                {
                    return Err(
                        "untargeted death rattle requires the deceased unit's death_rattle event"
                            .into(),
                    );
                }
                self.enqueue_death_rattle(actor, None, requested_action)?;
            }
            Effect::RequestDeathRattle {
                action: ref requested_action,
            } => match self.reaction {
                Some(Reaction::DeathRattle { recipient, source }) if recipient == actor => {
                    if let Source::Unit(unit) = source {
                        self.enqueue_death_rattle(actor, Some(unit), requested_action)?;
                    } else {
                        #[cfg(feature = "diagnostics")]
                        self.emit(
                            "death_rattle_target_invalid",
                            actor,
                            Some(source),
                            Some(requested_action),
                            None,
                            None,
                        );
                    }
                }
                _ => {
                    return Err(
                        "request_death_rattle requires the deceased unit's death_rattle event"
                            .into(),
                    );
                }
            },
        }
        Ok(())
    }
}

/// 返回有限计算结果，遇到 NaN 或无穷值时附带字段名报错。
pub(super) fn finite(value: f64, name: &str) -> Result<f64, String> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("nonfinite {name}"))
    }
}
