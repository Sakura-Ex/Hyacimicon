//! 状态施加与显式移除。单次效果共用来源数值，逐个目标判定免疫、命中和快照。
use super::control::StatusCheck;
use super::notifications::WriteKind;
use super::*;
use crate::engine::outcome::OutcomeAmounts;
use crate::model::{EffectStatus, OutcomeKind};
use crate::variables::ValueKey;
use crate::{
    expression::Expression,
    mechanics::binding::{CapturePoint, ValueBinding},
    modifiers::{
        ActiveHealing, HealingTrigger, ModifierAmounts, ModifierDefinition, ModifierValues,
        PropertyBinding, StackMode,
    },
};
use std::collections::BTreeMap;

impl ModifierOptions {
    fn amounts(
        &self,
        stacks: &Expression,
        definition: &ModifierDefinition,
        mut value: impl FnMut(&Expression) -> Result<f64, String>,
    ) -> Result<ModifierAmounts, String> {
        let count = value(stacks)?;
        if !(1.0..=10_000.0).contains(&count) || count.fract() != 0.0 {
            return Err("modifier stacks must be an integer in 1..10000".into());
        }
        if self.stack_increment.is_some() && !definition.stack_mode.accumulates() {
            return Err("modifier stack increment requires an accumulating stack mode".into());
        }
        if self.duration_ticks.is_some() && definition.lifetime.is_none() {
            return Err("modifier duration requires a lifetime event".into());
        }
        if self.lifetime_step.is_some() && definition.lifetime.is_none() {
            return Err("modifier lifetime step requires a lifetime event".into());
        }
        let positive = |n: f64, name: &str| {
            if !(1.0..=f64::from(u32::MAX)).contains(&n) || n.fract() != 0.0 {
                return Err(format!("modifier {name} must be a positive u32 integer"));
            }
            Ok(n as u32)
        };
        let max_stacks = self
            .max_stacks
            .as_ref()
            .map(|e| positive(value(e)?, "stack cap"))
            .transpose()?;
        let stack_increment = self
            .stack_increment
            .as_ref()
            .map(|e| {
                let n = value(e)?;
                if !(-10_000.0..=10_000.0).contains(&n) || n.fract() != 0.0 {
                    return Err(String::from(
                        "modifier stack increment must be an integer in -10000..10000",
                    ));
                }
                Ok(n as i32)
            })
            .transpose()?;
        let duration_ticks = self
            .duration_ticks
            .as_ref()
            .map(|e| positive(value(e)?, "duration"))
            .transpose()?;
        Ok(ModifierAmounts {
            stacks: count as u32,
            max_stacks,
            stack_increment,
            duration_ticks,
        })
    }
}

#[derive(Clone, Copy)]
pub(in crate::engine) enum Removal<'r> {
    BySource(ModifierId, Option<UnitId>),
    /// 按安装身份消耗一份状态，按常规移除通知。
    Consumed(state::ModifierRef),
    /// 按名称驱散时，同一名称选中的旧实例一起结算。按实例驱散每次只传一份。
    Dispelled(&'r [state::ModifierRef]),
    /// 单次施加后的寿命归零，立即同步共享实例、上限和移除回调。
    Expired(state::ModifierRef),
    Protection(ModifierId),
    /// 当前位移一次性撤下实际响应延后的各个实例。
    OnDelay,
    Dots,
    /// 替换和转移只摘下本地实例。调用方装好新件后一起更新链接、上限和回调。
    Local(state::ModifierRef),
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 敌方光环只给存活实例。撤销光环、转移唯一标记和清理变量时，还要处理
    /// 等待转阶段的零血实例，因为下一阶段可以保留原实例的状态。
    pub(super) fn enemy_field(&self, actor: UnitId, include_pending: bool) -> Targets {
        self.field
            .side(!self.units[actor].ally)
            .iter()
            .copied()
            .filter(|&i| {
                self.units[i].alive() || include_pending && self.pending_phases.contains(&i)
            })
            .collect()
    }

    /// 全队光环按参战名单覆盖倒下的角色，再补入在场的临时形态和已登记忆灵。
    /// 这两种光环的配置均包含不可选队友，界外站位本身不赋予受益资格。
    pub(in crate::engine) fn team_aura_recipients(&self) -> Targets {
        self.participant_ids()
            .chain(self.living_allies().filter(|&i| {
                i.index() >= self.input.allies.len() && self.declared_ally_owner(i).is_some()
            }))
            .collect()
    }

    // 轴位监听器拥有自己的标记。固定动作产生的战斗效果归主人。
    pub(super) fn modifier_summon(&self, target: Target) -> Option<SummonId> {
        self.self_summon(target).filter(|_| self.event_depth > 0)
    }

    /// 在选人前捕获整批共用的每层贡献。其他绑定由对应的读取步骤处理。
    fn modifier_values(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        definition: &ModifierDefinition,
    ) -> Result<ModifierValues, String> {
        let mut values = ModifierValues::Empty;
        for change in &definition.properties {
            let PropertyBinding::Contribution {
                property,
                mut value,
            } = change.binding()
            else {
                continue;
            };
            let value = value.read_at(CapturePoint::ModifierApplication, |expr| {
                self.effect_value(actor, action, expr)
            })?;
            let ratio = match property {
                Property::Restrict(_) | Property::Immunity(_) if value != 1.0 => {
                    return Err(format!("permission and immunity markers require 1 in {id}"));
                }
                Property::RecoverableHpReduction => Some("recoverable HP reduction"),
                Property::DamageReduction | Property::Fatigue => Some("damage reduction per stack"),
                _ => None,
            };
            if let Some(name) = ratio.filter(|_| !(0.0..=1.0).contains(&value)) {
                return Err(format!("{name} in modifier {id:?} must be in [0, 1]"));
            }
            values.push((property, value));
        }
        Ok(values)
    }

    fn check_modifier(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        entry: &modifier_index::Entry<'_>,
        (recipient, summon): (UnitId, Option<SummonId>),
        chance: Option<(UnitId, &Chance<Expression>)>,
    ) -> Result<StatusCheck, String> {
        if let Some(rule) = entry.status {
            let result = match summon {
                Some(_) if self.modifier_book(recipient, summon).immune(rule.kind) => {
                    StatusCheck::Immune
                }
                Some(_) => StatusCheck::Passed,
                None => self.block_incoming_status(actor, recipient, rule.kind)?,
            };
            if result.blocked() {
                trace!(self, "effect_immune", actor, recipient, entry.name);
                return Ok(result);
            }
        }
        let rate = match chance {
            Some((caster, Chance::Base(value))) => {
                Chance::Base(self.effect_value(caster, action, value)?)
            }
            Some((caster, Chance::Fixed(value))) => {
                Chance::Fixed(self.effect_value(caster, action, value)?)
            }
            None => match entry.status.and_then(|rule| rule.chance) {
                Some(rate) => rate,
                None => return Ok(StatusCheck::Passed),
            },
        };
        rate.validate()?;
        let control = entry
            .status
            .is_some_and(|rule| rule.kind == StatusKind::Control);
        Ok(
            if self.check_chance(actor, action, recipient, rate, control)? {
                StatusCheck::Passed
            } else if matches!(rate, Chance::Base(_)) {
                StatusCheck::Resisted
            } else {
                StatusCheck::Failed
            },
        )
    }

    pub(in crate::engine) fn add_modifier(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        key: ModifierId,
        stacks: &Expression,
        target: Target,
    ) -> Result<(), String> {
        self.apply_modifier(
            actor,
            action,
            (key, stacks, target),
            &ModifierOptions::default(),
        )
    }

    /// 只在成功施加时读取实例变量。先求完本次所有表达式，再整体写入。
    fn modifier_inputs(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        frame: state::TargetFrame,
        inputs: &[(ValueKey, Expression)],
    ) -> Result<BTreeMap<ValueKey, f64>, String> {
        let mut result = BTreeMap::new();
        if !inputs.is_empty() {
            self.with_target_scope(recipient, frame, |state| {
                let mut values = state.effect_values(actor, action);
                for (key, expr) in inputs {
                    if key.is_empty() || result.contains_key(key) {
                        return Err(format!("empty or duplicate modifier variable key: {key}"));
                    }
                    result.insert(key.clone(), values.evaluate(actor, expr)?);
                }
                Ok(())
            })?;
        }
        Ok(result)
    }

    /// 施加通知和周期效果都可能撤销原件。每次重新借用状态时复查同一引用。
    pub(super) fn step_applied_lifetime(
        &mut self,
        applied: state::ModifierRef,
        step: LifetimeStep,
    ) -> Result<(), String> {
        let recipient = applied.id().holder;
        let summon = applied.id().summon;
        if step == LifetimeStep::ResolvePeriodic
            && summon.is_none()
            && self.units[recipient].alive()
        {
            self.settle_live_panel()?;
            let Some(m) = applied.get(self) else {
                return Ok(());
            };
            let has_dot = m.dot.is_some();
            if let Some(heal) = m
                .healing
                .as_deref()
                .filter(|h| matches!(h.trigger, HealingTrigger::Turn { .. }))
            {
                let action = self.modifier_index[m.state.id].name.into();
                self.apply_healing(
                    self.unit_participants(m.state.source),
                    action,
                    recipient,
                    &ValueBinding::Fixed(heal.snapshot.stacked(m.state.stacks)),
                )?;
            }
            if has_dot {
                self.resolve_dots(recipient, DotTrigger::LifetimeStep(applied))?;
            }
        }
        self.step_modifier_clock(applied)
    }

    /// 共用一次选人和来源快照，在每名接收者的普通结算完成后执行相应分支。
    pub(super) fn apply_modifier(
        &mut self,
        caster: UnitId,
        action: EffectOrigin<'_>,
        (key, stacks, target): (ModifierId, &Expression, Target),
        options: &ModifierOptions,
    ) -> Result<(), String> {
        let entry = self.modifier_index[key];
        let id = entry.name;
        let definition = entry
            .definition
            .ok_or_else(|| format!("unknown modifier definition {id}"))?;
        let actor = if let Some(source) = options.source {
            let Some(owner) = self.effect_values(caster, action).condition_unit(
                caster,
                &source,
                "modifier source",
            )?
            else {
                return Ok(());
            };
            owner
        } else {
            caster
        };
        let spent = |state: &Self| {
            entry.death_guard.is_some() && state.spent_death_guards.contains(&(actor, key))
        };
        if spent(self) {
            return Ok(());
        }
        let amounts = options.amounts(stacks, definition, |value| {
            self.effect_value(caster, action, value)
        })?;
        let tracks_hp = definition.tracks_hp();
        let summon = self.modifier_summon(target);
        if summon.is_some() && !options.variables.is_empty() {
            return Err("summon axis cannot own modifier variables".into());
        }
        if tracks_hp && summon.is_some() {
            return Err("summon axis cannot own HP limits".into());
        }
        let mut values = self.modifier_values(actor, action, id, definition)?;
        let kind = entry.status.map(|rule| rule.kind);
        let mut healing = None;
        let mut delay = None;
        for &(property, base) in &values {
            let trigger = match property {
                Property::Imprisonment if base != 1. || kind != Some(StatusKind::Control) => {
                    return Err(format!(
                        "imprisonment requires a control status and 1 in {id}"
                    ));
                }
                Property::DelayOnApplication => {
                    if !base.is_finite() || base < 0. || delay.replace(base).is_some() {
                        return Err(format!("invalid action delay for {id}"));
                    }
                    continue;
                }
                Property::PeriodicHealing => {
                    if !definition.has_periodic_lifetime() {
                        return Err(format!("invalid periodic healing definition {id}"));
                    }
                    HealingTrigger::Turn {
                        phase: Default::default(),
                    }
                }
                Property::HealingOnHit => HealingTrigger::Hit,
                Property::LimitedHealingOnHit { hits: 0, .. } => {
                    return Err(format!("zero hit count for {id}"))
                }
                Property::LimitedHealingOnHit {
                    hits,
                    full_hp_energy,
                } => HealingTrigger::LimitedHit {
                    remaining: hits,
                    full_hp_energy,
                },
                _ => continue,
            };
            if healing.is_some() || summon.is_some() {
                return Err(format!("invalid healing definition {id}"));
            }
            healing = Some(ActiveHealing {
                snapshot: self.capture_healing(actor, base)?,
                trigger,
            });
        }
        let dot = definition.dot_spec(id)?;
        if summon.is_some()
            && dot.is_some()
            && options.lifetime_step == Some(LifetimeStep::ResolvePeriodic)
        {
            return Err("summon axis cannot resolve periodic damage".into());
        }
        let applied_kind = kind.or(dot.as_ref().map(|_| StatusKind::Debuff));
        let (recipients, includes_roster) = match target {
            Target::EnemyAuraRecipients => (self.enemy_field(caster, false), false),
            Target::TeamAuraRecipients => (self.team_aura_recipients(), true),
            Target::ParticipantRoster => (self.participant_ids().collect(), true),
            _ if options.include_pending_death => (
                TargetPlan::effect(target, TargetValidity::IncludingPending)?
                    .select(self, caster, action)?
                    .0,
                false,
            ),
            _ => (self.state_targets(caster, action, target)?, false),
        };
        let base = self.selected_frame(target, self.bound_target(), 1);
        for (index, occurrence) in recipients.effect_occurrences(target, base).enumerate() {
            let recipient = occurrence.target;
            let mut frame = occurrence.frame;
            frame.include_pending_death |= options.include_pending_death;
            let life = self.unit_life(recipient);
            let record = |state: &mut Self, status, amounts| {
                state.record_outcome(OutcomeKind::Modifier, Some((life, frame)), status, amounts);
            };
            let requested = f64::from(amounts.stacks);
            let uncommitted = OutcomeAmounts {
                requested,
                ..Default::default()
            };
            // 前一人的回调可能已经消耗同源的整组免死保护。
            if !self.can_resume_effects(caster)
                || (index > 0
                    && (spent(self) || (options.source.is_some() && !self.units[actor].alive())))
            {
                record(self, EffectStatus::Interrupted, uncommitted);
                break;
            }
            // 前一名接收者的回调可能收回后续忆灵。名单光环仍覆盖倒下的参战角色。
            let roster_member = includes_roster && recipient.index() < self.input.allies.len();
            let keeps_self = target == Target::SelfUnit && self.keeps_self_state(caster);
            let pending = options.include_pending_death && self.pending_target_on_field(recipient);
            if !roster_member && !keeps_self && !pending && !self.units[recipient].alive() {
                record(self, EffectStatus::Skipped, uncommitted);
                continue;
            }
            let run = |state: &mut Self, effects: &[Effect]| {
                if effects.is_empty() {
                    return Ok(());
                }
                state.settle_live_panel()?;
                state.with_target_scope(recipient, frame, |s| {
                    s.apply_effects(caster, action, effects)
                })
            };
            let succeed = |state: &mut Self, write: StatusWrite, operation| {
                // 层数来自提交快照。原件可能已在替换回调中被移除或重新施加。
                let before = write.before.unwrap_or(0);
                let actual = f64::from(write.state.stacks.saturating_sub(before));
                let (requested, overflow) = if operation == WriteKind::Extend {
                    (requested, 0.)
                } else if write.before.is_some() && definition.stack_mode.accumulates() {
                    let delta = amounts.stack_increment.map_or(requested, f64::from);
                    (
                        delta,
                        (f64::from(before) + delta - f64::from(write.state.max_stacks)).max(0.),
                    )
                } else {
                    (
                        requested,
                        (requested - f64::from(write.state.max_stacks)).max(0.),
                    )
                };
                record(
                    state,
                    EffectStatus::Applied,
                    OutcomeAmounts {
                        requested,
                        actual,
                        overflow,
                        ..Default::default()
                    },
                );
                state.publish_write(action, write, operation, options.lifetime_step)?;
                run(state, &options.on_success)
            };
            let extend = if definition.stack_mode == StackMode::ExtendBySource {
                self.modifier_book(recipient, summon)
                    .instances
                    .iter()
                    .find(|m| m.is_from(key, actor) && m.link.is_none())
                    .map(|m| state::ModifierRef::capture(recipient, summon, m))
            } else {
                None
            };
            if extend.is_none() {
                let check = |state: &mut Self| {
                    state.check_modifier(
                        actor,
                        action,
                        &entry,
                        (recipient, summon),
                        options.chance.as_ref().map(|rate| (caster, rate)),
                    )
                };
                let result = if options.chance.is_some() {
                    self.with_target_scope(recipient, frame, check)?
                } else {
                    check(self)?
                };
                let rejection = match result {
                    StatusCheck::Resisted => Some(EffectStatus::Resisted),
                    StatusCheck::Immune => Some(EffectStatus::Blocked),
                    StatusCheck::Failed => Some(EffectStatus::Skipped),
                    StatusCheck::Passed => None,
                };
                if let Some(status) = rejection {
                    record(self, status, uncommitted);
                    let context = summon.is_none().then(|| {
                        EventContext::for_unit(actor, recipient, EventResult::RejectedModifier(key))
                    });
                    self.publish_rejection(action, context, result, |s| {
                        run(s, &options.on_resisted)
                    })?;
                    run(self, &options.on_failure)?;
                    continue;
                }
            }
            if let Some(delta) = amounts.stack_increment.filter(|&n| n < 0) {
                self.modifier_book(recipient, summon).check_stack_decrease(
                    key,
                    actor,
                    definition.stack_mode,
                    delta.unsigned_abs(),
                )?;
            }
            let initial =
                self.modifier_inputs(caster, action, recipient, frame, &options.variables)?;
            if let Some(original) = extend {
                let write = self
                    .write_values(|batch| batch.extend_modifier(original, initial, applied_kind))?;
                succeed(self, write, WriteKind::Extend)?;
                continue;
            }
            // 最后一个目标接手原快照。单项贡献直接复制，多个目标各自持有独立的值。
            let contributions = if index + 1 == recipients.as_slice().len() {
                std::mem::take(&mut values)
            } else {
                values.clone()
            };
            let installed = self.install_status(
                action,
                (recipient, summon),
                state::StatusApplication {
                    key,
                    source: actor,
                    definition,
                    amounts,
                    values: contributions,
                    dot: dot.clone(),
                    variables: initial,
                    healing,
                    kind: applied_kind,
                },
            )?;
            if let Some(fraction) = delay {
                if let Some(axis) = self.effect_axis(recipient, target) {
                    self.shift_axis(
                        actor,
                        action,
                        axis,
                        -fraction,
                        timeline::ShiftTiming::ByTurn,
                        summon,
                    )?;
                }
            }
            #[cfg(feature = "diagnostics")]
            {
                if installed.displaced {
                    self.trace_modifier_change(actor, recipient, summon, key, None);
                }
                self.trace_modifier_change(
                    actor,
                    recipient,
                    summon,
                    key,
                    Some(installed.write.state.stacks),
                );
                if let Some(before) = installed.weakness_before {
                    self.record_weakness_change(recipient, before, Some(id.into()));
                }
            }
            self.settle_replacement(installed.pending)?;
            succeed(self, installed.write, WriteKind::Apply)?;
        }
        Ok(())
    }

    /// 先固定存活持有者和原层数，再按强度、当前生命分配。
    /// 仅处理同来源的常驻叠层标记，独立来源和关联副本保留各自的层数。
    pub(super) fn redistribute_modifier(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        from_exit: bool,
    ) -> Result<(), String> {
        let key = self
            .modifier_index
            .resolve(id)
            .ok_or_else(|| format!("unknown mark {id}"))?;
        let definition = self.modifier_index[key]
            .definition
            .ok_or("missing mark definition")?;
        if definition.lifetime.is_some() || definition.stack_mode != StackMode::AddBySource {
            return Err(format!("expected a permanent stacking mark: {id}"));
        }
        let enemies = self.targets(actor, action, Target::AllEnemies)?;
        let holder = |i: UnitId| {
            self.units[i]
                .modifiers
                .active_from(key, actor)
                .map(|mark| (i, mark))
        };
        let mut holders: Vec<_> = enemies.filter_map(holder).collect();
        holders.sort_by(|&(a, _), &(b, _)| {
            self.enemy_rank(b)
                .cmp(&self.enemy_rank(a))
                .then_with(|| self.units[b].hp.total_cmp(&self.units[a].hp))
        });
        let remove = |state: &mut Self, i| {
            state.remove_modifier_from_targets(actor, key, Some(actor), None, Targets::one(i))
        };
        let mut counts: Vec<_> = holders.iter().map(|(_, mark)| mark.stacks).collect();
        if from_exit {
            let Some((exiting, mark)) = self.event.target.and_then(holder) else {
                return Ok(());
            };
            let mut remaining = mark.stacks;
            for ((_, recipient), count) in holders.iter().zip(&mut counts) {
                let give = remaining.min(recipient.max_stacks - *count);
                remaining -= give;
                *count += give;
            }
            remove(self, exiting)?;
        } else {
            counts.sort_unstable_by(|a, b| b.cmp(a));
            if holders
                .iter()
                .zip(&counts)
                .any(|((_, mark), &count)| count > mark.max_stacks)
            {
                return Err(format!("redistributed stacks exceed instance cap for {id}"));
            }
        }
        for ((i, old), count) in holders.into_iter().zip(counts) {
            if old.stacks == count {
                continue;
            }
            self.with_target_scope(i, self.target_scope(self.bound_target(), 1), |state| {
                remove(state, i)?;
                let stacks = Expression::Constant {
                    value: f64::from(count),
                };
                let cap = Expression::Constant {
                    value: f64::from(old.max_stacks),
                };
                let options = ModifierOptions {
                    max_stacks: Some(cap),
                    ..Default::default()
                };
                state.apply_modifier(
                    actor,
                    action,
                    (key, &stacks, Target::ContextTarget),
                    &options,
                )
            })?;
        }
        Ok(())
    }

    /// 转移已有状态快照，不重算层数、剩余寿命或属性值。
    pub(super) fn transfer_modifier(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        target: Target,
    ) -> Result<(), String> {
        let from = self
            .event
            .target
            .ok_or("transfer requires an event target")?;
        let Some(key) = self.modifier_index.resolve(id) else {
            return Ok(());
        };
        let Some(instance) = self.units[from]
            .modifiers
            .instances
            .iter()
            .find(|m| m.is_from(key, actor) && m.link.is_none())
            .cloned()
        else {
            return Ok(());
        };
        if instance.dot.is_some() || instance.break_tick.is_some() || instance.healing.is_some() {
            return Err("cannot transfer periodic or break snapshots".into());
        }
        let to = match self.targets(actor, action, target)?.as_mut_slice() {
            [] => return Ok(()),
            [to] => *to,
            _ => return Err("modifier transfer requires a single recipient".into()),
        };
        let definition = instance.definition;
        let destination = &self.units[to].modifiers;
        let occupied = match definition.stack_mode {
            StackMode::ReplaceGroup(group) => destination
                .group(group)
                .is_some_and(|m| m.is_from(key, actor)),
            _ => destination.contains(key),
        };
        if from == to || occupied {
            return Ok(());
        }
        let kind = self.modifier_index[key].status.map(|rule| rule.kind);
        if let Some(kind) = kind {
            if self.block_incoming_status(actor, to, kind)?.blocked() {
                return Ok(());
            }
        }
        let (write, pending) = self.install_transferred_status(from, to, instance, kind)?;
        #[cfg(feature = "diagnostics")]
        self.trace_modifier_change(actor, to, None, key, Some(write.state.stacks));
        self.settle_replacement(pending)?;
        self.notify_modifier_removed(from, key, actor)?;
        self.publish_write(action, write, WriteKind::Transfer, None)
    }

    /// 直接从状态持有者撤销，沿用普通移除的联动、生命上限刷新与事件记录。
    /// 按声明名找出由该施加者施加状态的单位。已知 `ModifierId` 和受影响单位时，
    /// 可用 `remove_modifier_from_targets` 并保留施加者过滤条件。
    pub(super) fn revoke_modifier(&mut self, actor: UnitId, id: &str) -> Result<(), String> {
        let Some(key) = self.modifier_index.resolve(id) else {
            return Ok(());
        };
        let holders: Targets = self
            .entrants()
            .filter_map(|(i, u)| u.modifiers.has_source(key, actor).then_some(i))
            .collect();
        self.remove_modifier_from_targets(actor, key, Some(actor), None, holders)
    }

    /// 解析声明名、目标范围和来源限制。三者都已确定时，用 `remove_modifier_from_targets`
    /// 直接传入 `ModifierId`。仍需处理转阶段目标或召唤轴时保留这里的筛选。
    pub(super) fn remove_modifier(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        from_any_source: bool,
        target: Target,
    ) -> Result<(), String> {
        let summon = self.modifier_summon(target);
        let key = self.modifier_index.resolve(id);
        let source = (!from_any_source).then_some(actor);
        // 转移全队唯一状态时，原持有者可能无法选中或等待复活。
        let event_target = self.event.target;
        let recipients = match target {
            Target::EnemyAuraRecipients => self.enemy_field(actor, true),
            Target::SelfUnit if self.pending_responder(actor) || self.away_during_form(actor) => {
                Targets::one(actor)
            }
            // 原施放已经耗尽标记，切换阶段时即使保留状态也不能带到下一条生命。
            Target::EventTarget
                if event_target.is_some_and(|i| self.pending_phases.contains(&i)) =>
            {
                Targets::from_iter(event_target)
            }
            Target::DefeatedSelf => {
                Targets::from_iter(event_target.filter(|&i| {
                    i == actor && self.units[i].hp == 0. && !self.units[i].pending_zero
                }))
            }
            Target::ParticipantRoster => self.participant_ids().collect(),
            Target::AllAllies if key.is_some_and(|k| self.clears_roster(actor, k)) => {
                self.participant_ids().collect()
            }
            _ => self.targets(actor, action, target)?,
        };
        let Some(key) = key else {
            return Ok(());
        };
        self.remove_modifier_from_targets(actor, key, source, summon, recipients)
    }

    #[cfg(feature = "diagnostics")]
    pub(super) fn trace_modifier_change(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        summon: Option<SummonId>,
        key: ModifierId,
        stacks: Option<u32>,
    ) {
        self.emit(
            if stacks.is_some() {
                "modifier_applied"
            } else {
                "modifier_removed"
            },
            self.execution_source(actor, self.modifier_summon(Target::SelfUnit)),
            Some(self.execution_source(recipient, summon)),
            Some(self.modifier_index[key].name),
            TraceData::Value(stacks.map(f64::from)),
        );
    }
}
