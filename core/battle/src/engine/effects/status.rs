//! 状态施加与显式移除。单次效果共用来源数值，逐个目标判定免疫、命中和快照。
use super::control::StatusCheck;
use super::*;
use crate::variables::ValueKey;
use crate::{
    dynamic_scope::DynamicScope,
    entries::Entries,
    expression::Expression,
    modifiers::{
        ActiveHealing, DotBase, DotSnapshot, HealingTrigger, ModifierAmounts, ModifierDefinition,
        ModifierInstance, ModifierValues, RemovedModifier, StackMode,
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

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Removal {
    BySource(ModifierId, Option<UnitId>),
    Dispelled(u64),
    DispelledGroup(ModifierId),
    /// 单次施加后的寿命归零，立即同步共享实例、上限和移除回调。
    Expired(u64),
    Protection(ModifierId),
    Dots,
    /// 替换和转移只摘下本地实例。调用方装好新件后一起更新链接、上限和回调。
    LocalSerial(u64),
}

pub(super) enum Applied {
    Buff(ModifierId),
    Debuff(ModifierId, bool),
    Weakness,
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
        let sprites = &self.rules().memosprites;
        self.participant_ids()
            .chain(self.living_allies().filter(|&i| {
                let unit = &self.units[i];
                i.index() >= self.input.allies.len()
                    && (unit.form_owner.is_some()
                        || sprites.iter().any(|s| s.unit.id == unit.spec.rule_id))
            }))
            .collect()
    }

    /// 使用写入时的单位、来源和层数。嵌套监听可以改变现有状态，但不会改写本次结果。
    pub(super) fn modifier_event(
        &mut self,
        event: BattleEvent,
        action: Option<EffectOrigin<'_>>,
        context: EventContext,
    ) -> Result<(), String> {
        if self.listeners.observes(event) {
            self.sync_speeds()?;
            self.dispatch_event(
                event,
                context.target.map(Source::Unit),
                action,
                None,
                context,
            )?;
        }
        Ok(())
    }

    pub(super) fn notify_install(
        &mut self,
        action: EffectOrigin<'_>,
        context: EventContext,
    ) -> Result<(), String> {
        match context.change {
            EventResult::ModifierWrite {
                before: Some(old),
                after,
                ..
            } => {
                self.modifier_event(BattleEvent::ModifierRefreshed, Some(action), context)?;
                if after > old {
                    self.modifier_event(BattleEvent::ModifierStacked, Some(action), context)?;
                }
            }
            _ => self.modifier_event(BattleEvent::ModifierAdded, Some(action), context)?,
        }
        Ok(())
    }

    pub(super) fn dispatch_status(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        applied: Applied,
    ) -> Result<(), String> {
        let (event, change) = match applied {
            Applied::Buff(key) => (
                BattleEvent::BuffApplied,
                EventResult::AppliedModifier {
                    key,
                    defense_down: false,
                },
            ),
            Applied::Debuff(key, defense_down) => (
                BattleEvent::DebuffApplied,
                EventResult::AppliedModifier { key, defense_down },
            ),
            Applied::Weakness => (BattleEvent::WeaknessApplied, EventResult::None),
        };
        // 监听器可以立即按行动轴选人，外层效果结束时才同步会读到旧速度。
        if self.listeners.observes(event) {
            self.sync_speeds()?;
        }
        self.dispatch_unit_change(event, actor, recipient, Some(action), change)
    }

    // 轴位监听器拥有自己的标记。固定动作产生的战斗效果归主人。
    pub(super) fn modifier_summon(&self, target: Target) -> Option<SummonId> {
        self.self_summon(target).filter(|_| self.event_depth > 0)
    }

    pub(super) fn effect_modifiers(
        &mut self,
        recipient: UnitId,
        summon: Option<SummonId>,
    ) -> &mut ModifierBook<'a> {
        match summon {
            Some(i) => &mut self.summons[i.0].modifiers,
            None => &mut self.units[recipient].modifiers,
        }
    }

    /// 实时转化在读取属性时求值，持续伤害在目标首次获得该来源的实例时取快照。
    fn modifier_values(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        definition: &ModifierDefinition,
    ) -> Result<ModifierValues, String> {
        let mut values = ModifierValues::Empty;
        for change in &definition.properties {
            let property = change.property;
            if matches!(
                property,
                Property::HitBonus { .. }
                    | Property::Conversion { .. }
                    | Property::HolderConversion(_)
            ) || property.periodic_element().is_some()
            {
                continue;
            }
            let value = self.effect_value(actor, action, &change.value)?;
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
                Some(_) if self.effect_modifiers(recipient, summon).immune(rule.kind) => {
                    StatusCheck::Immune
                }
                Some(_) => StatusCheck::Passed,
                None => self.block_status_before_resist(actor, recipient, rule.kind, |_| Ok(()))?,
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

    /// 施加通知和周期效果都可能撤销原件。每次重新借用状态簿时按安装序号复查。
    fn step_applied_lifetime(
        &mut self,
        recipient: UnitId,
        summon: Option<SummonId>,
        serial: u64,
        step: LifetimeStep,
    ) -> Result<(), String> {
        if step == LifetimeStep::ResolvePeriodic
            && summon.is_none()
            && self.units[recipient].alive()
        {
            self.finish_effect(true)?;
            let Some(m) = self.units[recipient]
                .modifiers
                .instances
                .iter()
                .find(|m| m.serial == serial)
            else {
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
                    m.state.source,
                    action,
                    recipient,
                    heal.snapshot.stacked(m.state.stacks),
                )?;
            }
            if has_dot {
                self.resolve_dots(recipient, DotTrigger::LifetimeStep(serial))?;
            }
        }
        let book = self.effect_modifiers(recipient, summon);
        let Some(m) = book.instances.iter_mut().find(|m| m.serial == serial) else {
            return Ok(());
        };
        let key = m.state.id;
        let source = m.state.source;
        if m.step_lifetime() {
            self.remove_instances(
                source,
                Removal::Expired(serial),
                summon,
                Targets::one(recipient),
            )?;
        } else if summon.is_none() && self.has_status_links() {
            self.sync_shared_links(recipient, key, &[])?;
        }
        Ok(())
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
        let tracks_speed = definition.tracks_speed();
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
        let mut link_summon_speed = false;
        for &(property, base) in &values {
            let trigger = match property {
                Property::Imprisonment if base != 1. || kind != Some(StatusKind::Control) => {
                    return Err(format!(
                        "imprisonment requires a control status and 1 in {id}"
                    ));
                }
                Property::SummonSpeedAddedRatio => {
                    link_summon_speed = summon.is_none();
                    continue;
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
                    HealingTrigger::Turn { ticked: false }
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
        // 同源刷新仅重算任务变量提供的倍率，来源面板沿用首次快照。
        let refresh_ratio = dot.is_some_and(|(_, change)| {
            matches!(
                change.value,
                Expression::ScopedVariable {
                    scope: DynamicScope::TaskTemplate,
                    ..
                }
            )
        });
        let applied_kind = match summon {
            Some(_) => None,
            None => kind.or(dot.map(|_| StatusKind::Debuff)),
        };
        #[cfg(feature = "diagnostics")]
        let track_weakness = self.trace && !entry.weaknesses.is_empty();
        let (mut recipients, includes_roster) = match target {
            Target::EnemyAuraRecipients => (self.enemy_field(caster, false), false),
            Target::TeamAuraRecipients => (self.team_aura_recipients(), true),
            Target::ParticipantRoster => (self.participant_ids().collect(), true),
            _ => (self.state_targets(caster, action, target)?, false),
        };
        let recipients = recipients.as_mut_slice();
        let linked = self.is_linked_actor(caster);
        for (index, &recipient) in recipients.iter().enumerate() {
            // 前一人的回调可能已经消耗同源的整组免死保护。
            if (linked && !self.can_act(caster))
                || (index > 0
                    && (spent(self) || (options.source.is_some() && !self.units[actor].alive())))
            {
                break;
            }
            // 前一名接收者的回调可能收回后续忆灵。名单光环仍覆盖倒下的参战角色。
            let roster_member = includes_roster && recipient.index() < self.input.allies.len();
            let keeps_self = target == Target::SelfUnit && self.keeps_self_state(caster);
            if !roster_member && !keeps_self && !self.units[recipient].alive() {
                continue;
            }
            let run = |state: &mut Self, effects: &[Effect]| {
                if effects.is_empty() {
                    return Ok(());
                }
                state.finish_effect(true)?;
                let frame = state.selected_frame(target, state.bound_target, index + 1);
                state.with_target_scope(recipient, frame, |s| {
                    s.apply_effects(caster, action, effects)
                })
            };
            let succeed = |state: &mut Self, serial, context| {
                if let Some(step) = options.lifetime_step {
                    state.step_applied_lifetime(recipient, summon, serial, step)?;
                }
                if summon.is_none() {
                    state.modifier_event(BattleEvent::ModifierSucceeded, Some(action), context)?;
                }
                run(state, &options.on_success)
            };
            let extend = if definition.stack_mode == StackMode::ExtendBySource {
                self.effect_modifiers(recipient, summon)
                    .instances
                    .iter()
                    .position(|m| m.is_from(key, actor) && m.link.is_none())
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
                    let frame = self.selected_frame(target, self.bound_target, index + 1);
                    self.with_target_scope(recipient, frame, check)?
                } else {
                    check(self)?
                };
                if result.blocked() {
                    let notify = |state: &mut Self, event| {
                        if summon.is_some() {
                            return Ok(());
                        }
                        let context = EventContext::for_unit(
                            actor,
                            recipient,
                            EventResult::RejectedModifier(key),
                        );
                        state.modifier_event(event, Some(action), context)
                    };
                    if result == StatusCheck::Resisted {
                        notify(self, BattleEvent::ModifierResisted)?;
                        run(self, &options.on_resisted)?;
                    } else if result == StatusCheck::Immune {
                        notify(self, BattleEvent::ModifierImmune)?;
                    }
                    notify(self, BattleEvent::ModifierFailed)?;
                    run(self, &options.on_failure)?;
                    continue;
                }
            }
            if let Some(delta) = amounts.stack_increment.filter(|&n| n < 0) {
                self.effect_modifiers(recipient, summon)
                    .check_stack_decrease(
                        key,
                        actor,
                        definition.stack_mode,
                        delta.unsigned_abs(),
                    )?;
            }
            let initial = self.modifier_inputs(
                caster,
                action,
                recipient,
                self.selected_frame(target, self.bound_target, index + 1),
                &options.variables,
            )?;
            if let Some(position) = extend {
                let existing = &mut self.effect_modifiers(recipient, summon).instances[position];
                let ticks = existing
                    .state
                    .remaining_ticks
                    .as_mut()
                    .ok_or_else(|| format!("cannot extend permanent modifier {id}"))?;
                *ticks = ticks.saturating_add(1);
                existing.dynamic_values.extend(initial);
                let serial = existing.serial;
                let context = EventContext::modifier_write(
                    recipient,
                    existing.state,
                    Some(existing.state.stacks),
                );
                if applied_kind == Some(StatusKind::Buff) && self.has_status_links() {
                    self.sync_shared_links(recipient, key, &[])?;
                }
                if summon.is_none() {
                    self.notify_install(action, context)?;
                }
                if applied_kind == Some(StatusKind::Buff) {
                    self.dispatch_status(actor, action, recipient, Applied::Buff(key))?;
                }
                succeed(self, serial, context)?;
                continue;
            }
            // 最后一个目标接手原快照。单项贡献直接复制，多个目标各自持有独立的值。
            let contributions = if index + 1 == recipients.len() {
                std::mem::take(&mut values)
            } else {
                values.clone()
            };
            if tracks_speed {
                if summon.is_some() {
                    return Err("summon axis speed must use a direct speed effect".into());
                }
                self.prepare_speed(recipient, definition.uses_base_speed())?;
            }
            let snapshot = if let Some((element, change)) = dot {
                let prior = if definition.stack_mode == StackMode::Independent {
                    None
                } else {
                    self.effect_modifiers(recipient, summon)
                        .dot_snapshot(key, actor)
                        .cloned()
                };
                Some(match prior {
                    Some(mut snapshot) => {
                        if let Some(attacker) = snapshot.attacker.as_ref().filter(|_| refresh_ratio)
                        {
                            let ratio = self.effect_value(actor, action, &change.value)?;
                            snapshot.base =
                                Self::dot_base(element, attacker, ratio, change.property)?;
                        }
                        snapshot
                    }
                    None => {
                        let value = self.effect_value(actor, action, &change.value)?;
                        if matches!(change.property, Property::BaseDamageDot(_)) {
                            check_nonnegative(value, "invalid base DOT damage")?;
                            DotSnapshot {
                                source: actor,
                                element,
                                base: DotBase::Fixed(value),
                                attacker: None,
                            }
                        } else {
                            self.capture_status_dot(actor, element, value, change.property)?
                        }
                    }
                })
            } else {
                None
            };
            if link_summon_speed {
                for s in &mut self.summons {
                    let axis = &self.axes[s.axis];
                    if axis.unit() == recipient
                        && axis.active(&self.units)
                        && !s.speed_links.contains(&(key, actor))
                    {
                        s.speed_links.push((key, actor));
                    }
                }
            }
            let damage_snapshot = entry
                .snapshot_element
                .map(|element| {
                    self.snapshot_attack(actor, element)
                        .map(|stats| std::sync::Arc::new((element, stats)))
                })
                .transpose()?;
            let displaced =
                self.replace_group_member(actor, key, definition.stack_mode, recipient, summon)?;
            #[cfg(feature = "diagnostics")]
            let weakness_before = track_weakness.then(|| self.attached_mask(recipient));
            let inspect = self.listeners.observes_any([
                BattleEvent::ModifierAdded,
                BattleEvent::ModifierRefreshed,
                BattleEvent::ModifierStacked,
                BattleEvent::ModifierSucceeded,
            ]);
            let book = self.effect_modifiers(recipient, summon);
            let previous = if inspect {
                book.prior_stacks(definition.stack_mode, actor, key)
            } else {
                None
            };
            let (instance, global) =
                book.apply(key, actor, amounts, definition, contributions, snapshot);
            // 后续回调可能替换或移除状态，先保留本次实际写入的属性。
            let applied = applied_kind.map(|kind| match kind {
                StatusKind::Buff => Applied::Buff(key),
                StatusKind::Debuff | StatusKind::Control => {
                    Applied::Debuff(key, instance.defense_down())
                }
            });
            instance.dynamic_values.extend(initial);
            instance.damage_snapshot = damage_snapshot;
            instance.healing = healing.map(Box::new);
            let serial = instance.serial;
            let _count = instance.state.stacks;
            let context = EventContext::modifier_write(recipient, instance.state, previous);
            // 延后可能移除其他状态并触发回调，先让同组替换的原件和镜像一起生效。
            if let Some(old) = displaced.filter(|_| summon.is_none()) {
                self.sync_replacement(recipient, key, serial, Some(old), None)?;
            }
            if let Some(fraction) = delay {
                if let Some(axis) = self.effect_axis(recipient, target) {
                    self.shift_axis(
                        actor,
                        action,
                        axis,
                        -fraction,
                        self.is_turn_axis(axis),
                        summon,
                    )?;
                }
            }
            if displaced.is_none() {
                if self.has_status_links() && summon.is_none() {
                    self.transfer_status_links(recipient, key, serial, None)?;
                }
                if tracks_hp {
                    self.refresh_modified_hp(recipient)?;
                }
            }
            #[cfg(feature = "diagnostics")]
            {
                if global.is_some() {
                    self.trace_modifier_change(actor, recipient, summon, key, None);
                }
                self.trace_modifier_change(actor, recipient, summon, key, Some(_count));
                if let Some(before) = weakness_before {
                    self.record_weakness_change(recipient, before, Some(id.into()));
                }
            }
            self.finish_replacement(recipient, summon, displaced.or(global))?;
            if inspect && summon.is_none() {
                self.notify_install(action, context)?;
            }
            if summon.is_none()
                && !entry.weaknesses.is_empty()
                && self.listeners.observes(BattleEvent::WeaknessApplied)
            {
                self.dispatch_status(actor, action, recipient, Applied::Weakness)?;
            }
            if let Some(applied) = applied {
                self.dispatch_status(actor, action, recipient, applied)?;
                if kind == Some(StatusKind::Control) {
                    self.control_applied(actor, recipient, action)?;
                }
            }
            succeed(self, serial, context)?;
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
            self.with_target_scope(i, self.target_scope(self.bound_target, 1), |state| {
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
            if self.block_incoming_status(actor, to, kind)? {
                return Ok(());
            }
        }
        if definition.tracks_speed() {
            self.prepare_speed(to, definition.uses_base_speed())?;
        }
        self.remove_instances(
            actor,
            Removal::LocalSerial(instance.serial),
            None,
            Targets::one(from),
        )?;
        let displaced = self.replace_group_member(actor, key, definition.stack_mode, to, None)?;
        #[cfg(feature = "diagnostics")]
        let stacks = instance.state.stacks;
        let context = EventContext::modifier_write(to, instance.state, None);
        let (serial, _) = self.units[to].modifiers.install(None, instance);
        self.sync_replacement(to, key, serial, displaced, Some(from))?;
        #[cfg(feature = "diagnostics")]
        self.trace_modifier_change(actor, to, None, key, Some(stacks));
        self.finish_replacement(to, None, displaced)?;
        self.notify_modifier_removed(from, key, actor)?;
        self.notify_install(action, context)?;
        if kind == Some(StatusKind::Control) {
            self.control_applied(actor, to, action)?;
        }
        Ok(())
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

    /// 判定成功后撤销同组旧实例。同源同名刷新沿用原快照。
    /// 新实例安装并同步后再回能和通知，让监听器看到完整的组，避免反复移除它补回的状态。
    fn replace_group_member(
        &mut self,
        actor: UnitId,
        key: ModifierId,
        mode: StackMode,
        recipient: UnitId,
        summon: Option<SummonId>,
    ) -> Result<Option<RemovedModifier>, String> {
        let StackMode::ReplaceGroup(group) = mode else {
            return Ok(None);
        };
        let Some(old) = self.effect_modifiers(recipient, summon).group(group) else {
            return Ok(None);
        };
        if old.is_from(key, actor) {
            return Ok(None);
        }
        let serial = old.serial;
        let displaced = RemovedModifier::of(old);
        self.remove_instances(
            actor,
            Removal::LocalSerial(serial),
            summon,
            Targets::one(recipient),
        )?;
        Ok(Some(displaced))
    }

    /// 先撤下失效的镜像，再传递新件。原持有者可能通过反向链接重新获得同一项加成。
    /// 待更新名单属于本次写入，嵌套回调按各自写入后的状态结算。
    fn sync_replacement(
        &mut self,
        recipient: UnitId,
        key: ModifierId,
        serial: u64,
        displaced: Option<RemovedModifier>,
        from: Option<UnitId>,
    ) -> Result<(), String> {
        let mut hp = Entries::Empty;
        let old = from
            .map(|holder| (holder, key))
            .into_iter()
            .chain(displaced.map(|m| (recipient, m.key)));
        for (holder, id) in old {
            if self.modifier_index[id]
                .definition
                .is_some_and(ModifierDefinition::tracks_hp)
            {
                hp.push(holder);
            }
            self.update_shared_links(holder, id, &[], &mut hp);
        }
        if self.modifier_index[key]
            .definition
            .is_some_and(ModifierDefinition::tracks_hp)
            && !hp.as_slice().contains(&recipient)
        {
            hp.push(recipient);
        }
        if self.has_status_links() {
            self.transfer_status_links(recipient, key, serial, Some(&mut hp))?;
        }
        self.sync_replacement_limits(hp.as_slice())
    }

    /// 保护回调前结清原件和已确定接收结果的镜像。传递结束时再结清剩余持有者。
    pub(in crate::engine) fn sync_replacement_limits(
        &mut self,
        hp: &[UnitId],
    ) -> Result<(), String> {
        // 压轴施放者是初始阵容成员。反向投射只有一个目标，后续待判定的目标只能是忆灵。
        if self.modifier_index.promotion.is_some() {
            self.sync_banger_caps();
        }
        if !hp.is_empty() {
            self.sync_speeds()?;
            for &holder in hp {
                self.refresh_expired_hp(holder)?;
            }
            self.sync_inherited_hp()?;
        }
        Ok(())
    }

    /// 同一持有者本次移除的实例共用满血判定，各自按原值回能。
    fn refund_removed_modifiers(
        &mut self,
        recipient: UnitId,
        changes: &[RemovedModifier],
    ) -> Result<(), String> {
        for old in changes.iter().filter(|old| old.energy > 0) {
            self.grant_full_hp_energy(recipient, old.key, old.energy)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn finish_replacement(
        &mut self,
        recipient: UnitId,
        summon: Option<SummonId>,
        displaced: Option<RemovedModifier>,
    ) -> Result<(), String> {
        let Some(old) = displaced else { return Ok(()) };
        if old.energy > 0 {
            self.sync_speeds()?;
            if self.full_hp_at_removal(recipient) {
                self.grant_full_hp_energy(recipient, old.key, old.energy)?;
            }
        }
        if summon.is_none() {
            self.notify_modifier_removed(recipient, old.key, old.source)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn notify_modifier_removed(
        &mut self,
        recipient: UnitId,
        key: ModifierId,
        source: UnitId,
    ) -> Result<(), String> {
        let context = EventContext::for_unit(source, recipient, EventResult::RemovedModifier(key));
        self.modifier_event(BattleEvent::ModifierRemoved, None, context)
    }

    /// 以本场编号移除选定来源的状态，按需同步链接、生命上限和诊断记录。
    pub(in crate::engine) fn remove_modifier_from_targets(
        &mut self,
        actor: UnitId,
        key: ModifierId,
        source: Option<UnitId>,
        summon: Option<SummonId>,
        recipients: Targets,
    ) -> Result<(), String> {
        self.remove_instances(actor, Removal::BySource(key, source), summon, recipients)
            .map(|_| ())
    }

    pub(super) fn remove_dots(&mut self, actor: UnitId, recipient: UnitId) -> Result<(), String> {
        self.remove_instances(actor, Removal::Dots, None, Targets::one(recipient))
            .map(|_| ())
    }

    /// 先清除整组保护，再按持有者顺序结算回能和移除通知，保留回调重施的新实例。
    pub(super) fn remove_protection(
        &mut self,
        source: UnitId,
        key: ModifierId,
        holders: Targets,
    ) -> Result<(), String> {
        self.remove_instances(source, Removal::Protection(key), None, holders)
            .map(|_| ())
    }

    /// 返回本次直接撤下的实例数。嵌套移除、镜像同步和回调重施各自结算。
    pub(super) fn remove_instances(
        &mut self,
        actor: UnitId,
        removal: Removal,
        summon: Option<SummonId>,
        recipients: Targets,
    ) -> Result<usize, String> {
        let mut total = 0;
        // 互斥替换和转移由 sync_replacement 在新实例安装后处理链接和上限。
        let deferred = matches!(removal, Removal::LocalSerial(_));
        let grouped = matches!(removal, Removal::Protection(_));
        let mut pending = Vec::new();
        let update_unit = !deferred && summon.is_none();
        let dispelled = update_unit
            && matches!(removal, Removal::Dispelled(_) | Removal::DispelledGroup(_))
            && self.listeners.observes(BattleEvent::ModifierDispelled);
        let report =
            dispelled || (update_unit && self.listeners.observes(BattleEvent::ModifierRemoved));
        let links = update_unit && self.has_status_links();
        let record_ids = report || links;
        #[cfg(feature = "diagnostics")]
        let record_ids = record_ids || self.trace;
        for recipient in recipients {
            #[cfg(feature = "diagnostics")]
            let weakness_before = (self.trace && !self.rules().modifier_weaknesses.is_empty())
                .then(|| self.attached_mask(recipient));
            let mut changes: Entries<_> = Entries::Empty;
            let mut refund = false;
            let record = |m: &ModifierInstance<'_>| {
                let old = RemovedModifier::of(m);
                let grants_energy = !deferred && old.energy > 0;
                refund |= grants_energy;
                if record_ids || grants_energy {
                    changes.push(old);
                }
            };
            let book = self.effect_modifiers(recipient, summon);
            let (removed, tracks_hp) = match removal {
                Removal::LocalSerial(serial) | Removal::Expired(serial) => {
                    book.remove_local(serial, record)
                }
                Removal::Dispelled(serial) => book.remove_dispelled(serial, record),
                Removal::DispelledGroup(key) => book.remove(key, None, record),
                Removal::BySource(key, source) => book.remove(key, source, record),
                Removal::Protection(key) => book.remove(key, Some(actor), record),
                Removal::Dots => book.remove_dots(record),
            };
            if removed == 0 {
                continue;
            }
            total += removed;
            if links {
                for group in changes.as_slice().chunk_by(|a, b| a.key == b.key) {
                    self.sync_shared_links(recipient, group[0].key, &[])?;
                }
            }
            // 压轴持有者可能只持有共享镜像。先完成撤销，再让回能和移除监听读取好活。
            if update_unit && self.modifier_index.promotion.is_some() {
                self.sync_banger_caps();
            }
            if !deferred && tracks_hp {
                self.refresh_modified_hp(recipient)?;
            }
            if refund && !grouped {
                // 显式移除逐个目标结算，生命上限可能依赖移除后的速度。
                self.sync_speeds()?;
                if self.full_hp_at_removal(recipient) {
                    self.refund_removed_modifiers(recipient, changes.as_slice())?;
                }
            }
            #[cfg(feature = "diagnostics")]
            if self.trace {
                for old in &changes {
                    if matches!(removal, Removal::Expired(_)) {
                        let owner = self.trace_actor(recipient, summon);
                        self.emit(
                            "modifier_expired",
                            owner,
                            Some(owner),
                            Some(self.modifier_index[old.key].name),
                            TraceData::Value(None),
                        );
                    } else {
                        self.trace_modifier_change(actor, recipient, summon, old.key, None);
                    }
                }
                if let Some(before) = weakness_before {
                    let name = changes
                        .iter()
                        .find(|old| !self.modifier_index[old.key].weaknesses.is_empty())
                        .map(|old| self.modifier_index[old.key].name.into());
                    self.record_weakness_change(recipient, before, name);
                }
            }
            if grouped {
                pending.push((recipient, changes, refund));
            } else if report {
                for old in &changes {
                    if dispelled {
                        let context = EventContext::for_unit(
                            old.source,
                            recipient,
                            EventResult::RemovedModifier(old.key),
                        );
                        self.modifier_event(BattleEvent::ModifierDispelled, None, context)?;
                    }
                    self.notify_modifier_removed(recipient, old.key, old.source)?;
                }
            }
        }
        // 整组保护撤下后再判定满血，防止前一人的回能或移除回调改写后一人的资格。
        if pending.iter().any(|&(_, _, refund)| refund) {
            self.sync_speeds()?;
            for (recipient, _, refund) in &mut pending {
                *refund = *refund && self.full_hp_at_removal(*recipient);
            }
        }
        for (recipient, changes, refund) in pending {
            // 同一持有者可能有多个独立实例。沿用先结清该持有者回能、再逐个通知的顺序。
            if refund {
                self.refund_removed_modifiers(recipient, changes.as_slice())?;
            }
            if report {
                for old in &changes {
                    self.notify_modifier_removed(recipient, old.key, old.source)?;
                }
            }
        }
        Ok(total)
    }

    #[cfg(feature = "diagnostics")]
    fn trace_modifier_change(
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
            self.trace_actor(actor, self.modifier_summon(Target::SelfUnit)),
            Some(self.trace_actor(recipient, summon)),
            Some(self.modifier_index[key].name),
            TraceData::Value(stacks.map(f64::from)),
        );
    }
}
