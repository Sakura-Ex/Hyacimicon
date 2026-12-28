//! 状态施加与显式移除。单次效果共用来源数值，逐个目标判定免疫、命中和快照。
use super::*;
use crate::{
    dynamic_scope::DynamicScope,
    entries::Entries,
    expression::Expression,
    modifiers::{ModifierDefinition, ModifierInstance, RemovedModifier},
};

#[derive(Clone, Copy)]
enum Removal {
    BySource(ModifierId, Option<UnitId>),
    Protection(ModifierId),
    Dots,
    /// 替换和转移只摘下本地实例。调用方装好新件后一起更新链接、上限和回调。
    LocalSerial(u64),
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 敌方光环只给存活实例。撤销光环、转移唯一标记和清理变量时，还要处理
    /// 等待转阶段的零血实例，因为下一阶段可以保留原实例的状态。
    pub(super) fn enemy_field(&self, actor: UnitId, include_pending: bool) -> Targets {
        self.field
            .side(!self.units[actor.index()].ally)
            .iter()
            .copied()
            .filter(|&i| {
                self.units[i.index()].alive() || include_pending && self.pending_phases.contains(&i)
            })
            .collect()
    }

    /// 全队光环按参战名单覆盖倒下的角色，再补入在场的临时形态和已登记忆灵。
    /// 这两种光环的配置均包含不可选队友，界外站位本身不赋予受益资格。
    pub(in crate::engine) fn team_aura_recipients(&self) -> Targets {
        let sprites = &self.input.mechanics.memosprites;
        self.input
            .participants()
            .map(|(_, unit)| unit.id)
            .chain(self.living_allies().filter(|&i| {
                let unit = &self.units[i.index()];
                i.index() >= self.input.allies.len()
                    && (unit.form_owner.is_some()
                        || sprites.iter().any(|s| s.unit.id == unit.spec.rule_id))
            }))
            .collect()
    }

    pub(super) fn dispatch_status(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        recipient: UnitId,
        key: ModifierId,
        defense_down: bool,
    ) -> Result<(), String> {
        // 监听器可以立即按行动轴选人，外层效果结束时才同步会读到旧速度。
        if self.listeners.observes(event) {
            self.sync_speeds()?;
        }
        self.dispatch_event(
            event,
            Some(recipient.into()),
            Some(action),
            None,
            EventContext {
                source: Some(actor.into()),
                target: Some(recipient),
                change: EventResult::AppliedModifier { key, defense_down },
            },
        )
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
            None => &mut self.units[recipient.index()].modifiers,
        }
    }

    /// 实时转化在读取属性时求值，持续伤害在目标首次获得该来源的实例时取快照。
    fn modifier_values(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        id: &str,
        definition: &ModifierDefinition,
    ) -> Result<crate::modifiers::ModifierValues, String> {
        definition
            .properties
            .iter()
            .filter(|p| {
                !matches!(
                    p.property,
                    Property::HitBonus { .. }
                        | Property::Conversion { .. }
                        | Property::HolderConversion(_)
                ) && p.property.periodic_element().is_none()
            })
            .map(|property| {
                let value = self.effect_value(actor, action, &property.value)?;
                if matches!(
                    property.property,
                    Property::Restrict(_) | Property::Immunity(_)
                ) && value != 1.0
                {
                    return Err(format!("permission and immunity markers require 1 in {id}"));
                }
                if property.property == Property::RecoverableHpReduction
                    && !(0.0..=1.0).contains(&value)
                {
                    return Err(format!(
                        "recoverable HP reduction in modifier {id:?} must be in [0, 1]"
                    ));
                }
                if matches!(
                    property.property,
                    Property::DamageReduction | Property::Fatigue
                ) && !(0.0..=1.0).contains(&value)
                {
                    return Err(format!(
                        "damage reduction per stack in modifier {id:?} must be in [0, 1]"
                    ));
                }
                Ok((property.property, value))
            })
            .collect()
    }

    fn can_apply_modifier(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        _id: &str,
        recipient: UnitId,
        summon: Option<SummonId>,
        rule: StatusRule,
    ) -> Result<bool, String> {
        let immune = match summon {
            Some(_) => self.effect_modifiers(recipient, summon).immune(rule.kind),
            None => self.block_incoming_status(actor, recipient, rule.kind)?,
        };
        if immune {
            trace!(
                self,
                "effect_immune",
                actor,
                Some(recipient),
                Some(_id),
                None,
                None
            );
            return Ok(false);
        }
        match rule.chance {
            Some(chance) => self.check_chance(
                actor,
                action,
                recipient,
                chance,
                rule.kind == StatusKind::Control,
            ),
            None => Ok(true),
        }
    }

    pub(in crate::engine) fn add_modifier(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        key: ModifierId,
        stacks: &Expression,
        target: Target,
    ) -> Result<(), String> {
        let entry = self.modifier_index[key];
        let id = entry.name;
        let definition = entry
            .definition
            .ok_or_else(|| format!("unknown modifier definition {id}"))?;
        if self
            .spent_death_guards
            .iter()
            .any(|&(source, spent)| source == actor && spent == key)
        {
            return Ok(());
        }
        let count = self.effect_value(actor, action, stacks)?;
        if count < 1.0 || count > 10_000.0 || count.fract() != 0.0 {
            return Err("modifier stacks must be an integer in 1..10000".into());
        }
        let tracks_speed = definition.tracks_speed();
        let tracks_hp = definition.tracks_hp();
        let summon = self.modifier_summon(target);
        if tracks_hp && summon.is_some() {
            return Err("summon axis cannot own HP limits".into());
        }
        let mut values = self.modifier_values(actor, action, id, definition)?;
        use crate::modifiers::{HealingTrigger, StackMode};
        let mut healing = None;
        let mut delay = None;
        for &(property, base) in &values {
            let trigger = match property {
                Property::Imprisonment
                    if base != 1.
                        || !entry.status.is_some_and(|r| r.kind == StatusKind::Control) =>
                {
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
                    if !definition.lifetime.as_ref().is_some_and(|life| {
                        life.event == BattleEvent::NormalTurnStartEnd
                            && life.unit == crate::modifiers::TickUnit::Owner
                            && life.ticks > 0
                    }) {
                        return Err(format!("invalid periodic healing definition {id}"));
                    }
                    HealingTrigger::Turn { ticked: false }
                }
                Property::HealingOnHit => HealingTrigger::Hit {
                    remaining: None,
                    full_hp_energy: 0,
                },
                Property::LimitedHealingOnHit {
                    hits,
                    full_hp_energy,
                } if hits > 0 => HealingTrigger::Hit {
                    remaining: Some(hits),
                    full_hp_energy,
                },
                Property::LimitedHealingOnHit { .. } => {
                    return Err(format!("zero hit count for {id}"))
                }
                _ => continue,
            };
            if healing.is_some() || summon.is_some() {
                return Err(format!("invalid healing definition {id}"));
            }
            healing = Some((self.capture_healing(actor, base)?, trigger));
        }
        let dot = definition.dot_spec(id)?;
        let rule = entry.status;
        let notify_debuff =
            summon.is_none() && rule.map_or(dot.is_some(), |r| StatusKind::Debuff.includes(r.kind));
        #[cfg(feature = "diagnostics")]
        let track_weakness = self.trace && !self.modifier_index[key].weaknesses.is_empty();
        let mut recipients = if target == Target::EnemyAuraRecipients {
            self.enemy_field(actor, false)
        } else if target == Target::TeamAuraRecipients {
            self.team_aura_recipients()
        } else if target == Target::ParticipantRoster {
            self.input
                .participants()
                .map(|(_, unit)| unit.id)
                .collect::<Targets>()
        } else {
            self.state_targets(actor, action, target)?
        };
        let recipients = recipients.as_mut_slice();
        let linked = self.is_linked_actor(actor);
        let buff = summon.is_none() && rule.is_some_and(|r| r.kind == StatusKind::Buff);
        for (index, &recipient) in recipients.iter().enumerate() {
            if linked && !self.can_act(actor) {
                break;
            }
            // 前一名接收者的回调可能收回后续忆灵。名单光环仍覆盖倒下的参战角色。
            let roster_member = matches!(
                target,
                Target::ParticipantRoster | Target::TeamAuraRecipients
            ) && recipient.index() < self.input.allies.len();
            if index > 0 && !roster_member && !self.units[recipient.index()].alive() {
                continue;
            }
            if definition.stack_mode == StackMode::ExtendBySource {
                let book = self.effect_modifiers(recipient, summon);
                if let Some(existing) = book
                    .instances
                    .iter_mut()
                    .find(|m| m.state.id == key && m.state.source == actor && m.link.is_none())
                {
                    let ticks = existing
                        .state
                        .remaining_ticks
                        .as_mut()
                        .ok_or_else(|| format!("cannot extend permanent modifier {id}"))?;
                    *ticks = ticks.saturating_add(1);
                    if buff {
                        if self.has_status_links() {
                            self.sync_shared_links(recipient, key, &[])?;
                        }
                        self.dispatch_status(
                            BattleEvent::BuffApplied,
                            actor,
                            action,
                            recipient,
                            key,
                            false,
                        )?;
                    }
                    continue;
                }
            }
            if let Some(&rule) = rule {
                if !self.can_apply_modifier(actor, action, id, recipient, summon, rule)? {
                    continue;
                }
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
                let refresh = matches!(
                    change.value,
                    Expression::ScopedVariable {
                        scope: DynamicScope::TaskTemplate,
                        ..
                    }
                );
                Some(match prior {
                    Some(snapshot) if !refresh || snapshot.attacker.is_none() => snapshot,
                    _ if matches!(change.property, Property::BaseDamageDot(_)) => {
                        let value = self.effect_value(actor, action, &change.value)?;
                        if !value.is_finite() || value < 0. {
                            return Err("invalid base DOT damage".into());
                        }
                        crate::modifiers::DotSnapshot {
                            source: actor,
                            element,
                            base: crate::modifiers::DotBase::Fixed(value),
                            attacker: None,
                        }
                    }
                    Some(mut snapshot) => {
                        if let Some(attacker) = &snapshot.attacker {
                            snapshot.base = Self::dot_base(
                                element,
                                attacker,
                                self.effect_value(actor, action, &change.value)?,
                                change.property,
                            )?;
                        }
                        snapshot
                    }
                    None => {
                        let ratio = self.effect_value(actor, action, &change.value)?;
                        self.capture_status_dot(actor, element, ratio, change.property)?
                    }
                })
            } else {
                None
            };
            if summon.is_none()
                && contributions
                    .iter()
                    .any(|&(p, _)| p == Property::SummonSpeedAddedRatio)
            {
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
            let (instance, global) = self.effect_modifiers(recipient, summon).apply(
                key,
                actor,
                count as u32,
                definition,
                contributions,
                snapshot,
            );
            // 后续回调可能替换或移除状态，先保留本次实际写入的属性。
            let defense_down = notify_debuff && instance.defense_down();
            instance.damage_snapshot = damage_snapshot;
            instance.healing = healing.map(|(snapshot, trigger)| {
                Box::new(crate::modifiers::ActiveHealing { snapshot, trigger })
            });
            let serial = instance.serial;
            let _count = instance.state.stacks;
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
                    self.trace_modifier_change(
                        "modifier_removed",
                        actor,
                        recipient,
                        summon,
                        id,
                        None,
                    );
                }
                self.trace_modifier_change(
                    "modifier_applied",
                    actor,
                    recipient,
                    summon,
                    id,
                    Some(f64::from(_count)),
                );
                if let Some(before) = weakness_before {
                    self.record_weakness_change(recipient, before, Some(id.into()));
                }
            }
            self.finish_replacement(recipient, summon, displaced.or(global))?;
            if summon.is_none()
                && !entry.weaknesses.is_empty()
                && self.listeners.observes(BattleEvent::WeaknessApplied)
            {
                self.sync_speeds()?;
                self.dispatch_event(
                    BattleEvent::WeaknessApplied,
                    Some(recipient.into()),
                    Some(action),
                    None,
                    EventContext {
                        source: Some(actor.into()),
                        target: Some(recipient),
                        change: EventResult::None,
                    },
                )?;
            }
            if notify_debuff {
                self.dispatch_status(
                    BattleEvent::DebuffApplied,
                    actor,
                    action,
                    recipient,
                    key,
                    defense_down,
                )?;
                if rule.is_some_and(|r| r.kind == StatusKind::Control) {
                    self.control_applied(actor, recipient, action)?;
                }
            } else if buff {
                self.dispatch_status(
                    BattleEvent::BuffApplied,
                    actor,
                    action,
                    recipient,
                    key,
                    false,
                )?;
            }
        }
        Ok(())
    }

    /// 先固定存活持有者和原层数，再按强度、当前生命分配。
    /// 仅处理同来源的常驻叠层标记，独立来源和关联副本保留各自的层数。
    pub(super) fn redistribute_modifier(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
        if definition.lifetime.is_some()
            || definition.stack_mode != crate::modifiers::StackMode::AddBySource
        {
            return Err(format!("expected a permanent stacking mark: {id}"));
        }
        let enemies = self.targets(actor, action, Target::AllEnemies)?;
        let stacks = |i: UnitId| {
            self.units[i.index()]
                .modifiers
                .instances
                .iter()
                .find(|m| m.state.id == key && m.state.source == actor && !m.shared())
                .map(|m| m.state.stacks)
        };
        let mut holders: Vec<_> = enemies
            .filter_map(|i| stacks(i).map(|count| (i, count)))
            .collect();
        holders.sort_by(|&(a, _), &(b, _)| {
            self.enemy_rank(b).cmp(&self.enemy_rank(a)).then_with(|| {
                self.units[b.index()]
                    .hp
                    .total_cmp(&self.units[a.index()].hp)
            })
        });
        let mut counts: Vec<_> = holders.iter().map(|&(_, count)| count).collect();
        if from_exit {
            let Some(mut remaining) = self.event.target.and_then(stacks) else {
                return Ok(());
            };
            for count in &mut counts {
                let give = remaining.min(definition.max_stacks - *count);
                remaining -= give;
                *count += give;
            }
            self.remove_modifier_from_targets(
                actor,
                key,
                Some(actor),
                None,
                Targets::One(self.event.target),
            )?;
        } else {
            counts.sort_unstable_by(|a, b| b.cmp(a));
        }
        for ((i, old), count) in holders.into_iter().zip(counts) {
            if old == count {
                continue;
            }
            self.with_target_scope(i, self.target_scope(self.bound_target, 1), |state| {
                state.remove_modifier_from_targets(
                    actor,
                    key,
                    Some(actor),
                    None,
                    Targets::One(Some(i)),
                )?;
                state.add_modifier(
                    actor,
                    action,
                    key,
                    &Expression::Constant {
                        value: f64::from(count),
                    },
                    Target::ContextTarget,
                )
            })?;
        }
        Ok(())
    }

    /// 转移已有状态快照，不重算层数、剩余寿命或属性值。
    pub(super) fn transfer_modifier(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
        let Some(instance) = self.units[from.index()]
            .modifiers
            .instances
            .iter()
            .find(|m| m.state.id == key && m.state.source == actor && m.link.is_none())
            .cloned()
        else {
            return Ok(());
        };
        if instance.dot.is_some() || instance.break_tick.is_some() || instance.healing.is_some() {
            return Err("cannot transfer periodic or break snapshots".into());
        }
        let mut targets = self.targets(actor, action, target)?;
        let Some(to) = targets.next() else {
            return Ok(());
        };
        if targets.next().is_some() {
            return Err("modifier transfer requires a single recipient".into());
        }
        let definition = instance.definition;
        let destination = &self.units[to.index()].modifiers;
        let occupied = match definition.stack_mode {
            crate::modifiers::StackMode::ReplaceGroup(group) => destination
                .group(group)
                .is_some_and(|m| m.state.id == key && m.state.source == actor),
            _ => destination.contains(key),
        };
        if from == to || occupied {
            return Ok(());
        }
        if let Some(rule) = self.modifier_index[key].status {
            if self.block_incoming_status(actor, to, rule.kind)? {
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
            Targets::One(Some(from)),
        )?;
        let displaced = self.replace_group_member(actor, key, definition.stack_mode, to, None)?;
        #[cfg(feature = "diagnostics")]
        let stacks = instance.state.stacks;
        let (serial, _) = self.units[to.index()].modifiers.install(None, instance);
        self.sync_replacement(to, key, serial, displaced, Some(from))?;
        #[cfg(feature = "diagnostics")]
        self.trace_modifier_change(
            "modifier_applied",
            actor,
            to,
            None,
            id,
            Some(f64::from(stacks)),
        );
        self.finish_replacement(to, None, displaced)?;
        self.notify_modifier_removed(from, key, actor)?;
        if self.modifier_index[key]
            .status
            .is_some_and(|r| r.kind == StatusKind::Control)
        {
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
        action: crate::engine::EffectOrigin<'_>,
        id: &str,
        from_any_source: bool,
        target: Target,
    ) -> Result<(), String> {
        let summon = self.modifier_summon(target);
        let key = self.modifier_index.resolve(id);
        let source = (!from_any_source).then_some(actor);
        // 转移全队唯一状态时，原持有者可能无法选中或等待复活。
        let recipients = if target == Target::EnemyAuraRecipients {
            self.enemy_field(actor, true)
        } else if target == Target::SelfUnit && self.pending_responder(actor) {
            Targets::One(Some(actor))
        } else if target == Target::EventTarget
            && self
                .event
                .target
                .is_some_and(|i| self.pending_phases.contains(&i))
        {
            // 原施放已经耗尽标记，切换阶段时即使保留状态也不能带到下一条生命。
            Targets::One(self.event.target)
        } else if target == Target::DefeatedSelf {
            Targets::One(self.event.target.filter(|&i| {
                i == actor && self.units[i.index()].hp == 0. && !self.units[i.index()].pending_zero
            }))
        } else if target == Target::ParticipantRoster
            || target == Target::AllAllies && key.is_some_and(|k| self.clears_roster(actor, k))
        {
            self.input
                .participants()
                .map(|(_, unit)| unit.id)
                .collect::<Targets>()
        } else {
            self.targets_with_away_self(actor, action, target)?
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
        mode: crate::modifiers::StackMode,
        recipient: UnitId,
        summon: Option<SummonId>,
    ) -> Result<Option<RemovedModifier>, String> {
        let crate::modifiers::StackMode::ReplaceGroup(group) = mode else {
            return Ok(None);
        };
        let Some(old) = self.effect_modifiers(recipient, summon).group(group) else {
            return Ok(None);
        };
        if old.state.id == key && old.state.source == actor {
            return Ok(None);
        }
        let serial = old.serial;
        let displaced = RemovedModifier::of(old);
        self.remove_instances(
            actor,
            Removal::LocalSerial(serial),
            summon,
            Targets::One(Some(recipient)),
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
        if !self.listeners.observes(BattleEvent::ModifierRemoved) {
            return Ok(());
        }
        // 回调内可能立刻按行动顺序选人。
        self.sync_speeds()?;
        self.dispatch_event(
            BattleEvent::ModifierRemoved,
            Some(recipient.into()),
            None,
            None,
            EventContext {
                source: Some(source.into()),
                target: Some(recipient),
                change: EventResult::RemovedModifier(key),
            },
        )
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
    }

    pub(super) fn remove_dots(&mut self, actor: UnitId, recipient: UnitId) -> Result<(), String> {
        self.remove_instances(actor, Removal::Dots, None, Targets::One(Some(recipient)))
    }

    /// 先清除整组保护，再按持有者顺序结算回能和移除通知，保留回调重施的新实例。
    pub(super) fn remove_protection(
        &mut self,
        source: UnitId,
        key: ModifierId,
        holders: Targets,
    ) -> Result<(), String> {
        self.remove_instances(source, Removal::Protection(key), None, holders)
    }

    fn remove_instances(
        &mut self,
        actor: UnitId,
        removal: Removal,
        summon: Option<SummonId>,
        recipients: Targets,
    ) -> Result<(), String> {
        // 互斥替换和转移由 sync_replacement 在新实例安装后处理链接和上限。
        let deferred = matches!(removal, Removal::LocalSerial(_));
        let grouped = matches!(removal, Removal::Protection(_));
        let mut pending = Vec::new();
        let report =
            !deferred && summon.is_none() && self.listeners.observes(BattleEvent::ModifierRemoved);
        let links = !deferred && summon.is_none() && self.has_status_links();
        let record_ids = report || links;
        #[cfg(feature = "diagnostics")]
        let record_ids = record_ids || self.trace;
        for recipient in recipients {
            #[cfg(feature = "diagnostics")]
            let weakness_before = (self.trace
                && !self.input.mechanics.modifier_weaknesses.is_empty())
            .then(|| self.attached_mask(recipient));
            let mut changes = crate::entries::Entries::Empty;
            let record = |m: &ModifierInstance<'_>| {
                let old = RemovedModifier::of(m);
                if record_ids || (!deferred && old.energy > 0) {
                    changes.push(old);
                }
            };
            let book = self.effect_modifiers(recipient, summon);
            let (removed, tracks_hp) = match removal {
                Removal::LocalSerial(serial) => book.remove_local(serial, record),
                Removal::BySource(key, source) => book.remove(key, source, record),
                Removal::Protection(key) => book.remove(key, Some(actor), record),
                Removal::Dots => book.remove_dots(record),
            };
            if removed == 0 {
                continue;
            }
            if links {
                for group in changes.as_slice().chunk_by(|a, b| a.key == b.key) {
                    self.sync_shared_links(recipient, group[0].key, &[])?;
                }
            }
            // 压轴持有者可能只持有共享镜像。先完成撤销，再让回能和移除监听读取好活。
            if !deferred && summon.is_none() && self.modifier_index.promotion.is_some() {
                self.sync_banger_caps();
            }
            if !deferred && tracks_hp {
                self.refresh_modified_hp(recipient)?;
            }
            let refund = !deferred && changes.iter().any(|old| old.energy > 0);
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
                    self.trace_modifier_change(
                        "modifier_removed",
                        actor,
                        recipient,
                        summon,
                        self.modifier_index[old.key].name,
                        None,
                    );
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
        Ok(())
    }

    #[cfg(feature = "diagnostics")]
    fn trace_modifier_change(
        &mut self,
        kind: &str,
        actor: UnitId,
        recipient: UnitId,
        summon: Option<SummonId>,
        id: &str,
        stacks: Option<f64>,
    ) {
        self.emit(
            kind,
            self.trace_actor(actor, self.current_summon.filter(|_| self.event_depth > 0)),
            Some(self.trace_actor(recipient, summon)),
            Some(id),
            stacks,
            None,
        );
    }
}
