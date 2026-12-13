//! 按输入顺序执行效果树并限制递归和工作量。
mod context;
mod control;
mod health;
pub(super) use context::{DamageReport, EventContext, EventLimits, EventResult};
mod events;
mod values;
pub(super) use events::Source;

use super::*;

impl<'a, F: DamageFormula> State<'a, F> {
    fn shift_axis(
        &mut self,
        _actor: usize,
        _action: &str,
        axis: usize,
        fraction: f64,
        next: bool,
        _summon: Option<SummonId>,
    ) -> Result<(), String> {
        if next {
            self.axes[axis].next_shift += DISTANCE * fraction;
        } else if self.turn.map(state::NaturalTurn::axis) != Some(axis) {
            let bar = &self.axes[axis];
            let distance = (bar.remaining - DISTANCE * fraction).max(0.0);
            self.check_enemy_spawn_axis(bar.unit(), distance, bar.speed)?;
            self.axes[axis].remaining = distance;
        }
        #[cfg(feature = "diagnostics")]
        self.emit(
            "advance",
            self.trace_actor(_actor, _summon),
            Some(TraceAxis(axis)),
            Some(_action),
            Some(self.axes[axis].remaining),
            None,
        );
        Ok(())
    }

    fn self_summon(&self, target: Target) -> Option<SummonId> {
        self.current_summon.filter(|_| target == Target::SelfUnit)
    }
    fn effect_axis(&self, recipient: usize, target: Target) -> Option<usize> {
        self.self_summon(target)
            .map(|i| self.summons[i.0].axis)
            .or(self.units[recipient].axis)
    }
    fn effect_modifiers(&mut self, recipient: usize, target: Target) -> &mut ModifierBook<'a> {
        // 轴位监听器拥有自己的标记。固定动作产生的战斗效果归主人。
        if self.event_depth > 0 {
            if let Some(i) = self.self_summon(target) {
                return &mut self.summons[i.0].modifiers;
            }
        }
        &mut self.units[recipient].modifiers
    }
    /// 顺序执行每个子效果，保留单效果入口的计数和递归限制。
    pub(super) fn apply_effects(
        &mut self,
        actor: usize,
        action: &str,
        effects: &[Effect],
    ) -> Result<(), String> {
        effects
            .iter()
            .try_for_each(|effect| self.apply_effect(actor, action, effect))
    }

    /// Run the sequence with one target and restore the previous scope on return.
    fn apply_to_context_target(
        &mut self,
        actor: usize,
        action: &str,
        target: usize,
        effects: &[Effect],
    ) -> Result<(), String> {
        let saved = self.context_target.replace(target);
        let result = self.apply_effects(actor, action, effects);
        self.context_target = saved;
        result
    }

    /// 执行一个效果节点并维护当前递归深度和执行量。
    pub(super) fn apply_effect(
        &mut self,
        actor: usize,
        action: &str,
        effect: &Effect,
    ) -> Result<(), String> {
        if self.effect_depth == 0 {
            self.effect_steps = 0;
        }
        if self.effect_depth >= 64 || self.effect_steps >= 100_000 {
            return Err("runtime effect budget exceeded".into());
        }
        self.effect_depth += 1;
        self.effect_steps += 1;
        let result = self.apply_effect_inner(actor, action, effect);
        self.effect_depth -= 1;
        result?;
        if !self.speed_targets.is_empty()
            && matches!(
                effect,
                Effect::AddModifier { .. }
                    | Effect::RemoveModifier { .. }
                    | Effect::ResetHpLoss { .. }
                    | Effect::Speed { .. }
                    | Effect::SetDynamicValue { .. }
                    | Effect::SetScopedDynamicValue { .. }
                    | Effect::WithDynamicScope { .. }
            )
        {
            self.sync_speeds()?;
        }
        Ok(())
    }

    /// 损血归零到判定无法战斗之间，本人仍可记录本次损失和状态。
    fn state_targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
    ) -> Result<Vec<usize>, String> {
        if target == Target::SelfUnit
            && self.units[actor].pending_zero
            && self.event.target == Some(actor)
        {
            return Ok(vec![actor]);
        }
        self.targets(actor, action, target)
    }

    /// 按效果分支修改资源、属性、变量或排队请求。
    pub(super) fn apply_effect_inner(
        &mut self,
        actor: usize,
        action: &str,
        effect: &Effect,
    ) -> Result<(), String> {
        match *effect {
            Effect::Chance {
                chance,
                target,
                ref effects,
            } => {
                chance.validate()?;
                for recipient in self.targets(actor, action, target)? {
                    if self.units[recipient].alive()
                        && self.check_chance(actor, action, recipient, chance, false)?
                    {
                        self.apply_to_context_target(actor, action, recipient, effects)?;
                    }
                }
            }
            Effect::Dispel {
                kind,
                count,
                target,
            } => {
                if count == Some(0) {
                    return Err("dispel requires a positive count".into());
                }
                for recipient in self.targets(actor, action, target)? {
                    self.dispel(actor, action, recipient, target, kind, count)?;
                }
            }
            Effect::ShackleCoffin { stars } => {
                let (duration, limit) = match stars {
                    1 => (25.0, 2),
                    2 => (25.0, 3),
                    3 => (999.0, 1),
                    _ => return Err("shackle coffin requires 1 to 3 stars".into()),
                };
                if !self.shackle_coffin.active() && self.shackle_coffin.activations < limit {
                    self.shackle_coffin.activations += 1;
                    self.shackle_coffin.remaining_av = duration;
                    trace!(
                        self,
                        "shackle_coffin_start",
                        actor,
                        None,
                        Some(action),
                        Some(duration),
                        None
                    );
                }
            }
            Effect::WithDynamicScope { scope, ref effects } => {
                self.dynamic_scopes.push(actor, scope);
                trace!(
                    self,
                    &format!("{}_scope_enter", scope.name()),
                    actor,
                    Some(actor),
                    Some(action),
                    None,
                    None,
                );
                let result = self.apply_effects(actor, action, effects);
                self.dynamic_scopes.pop();
                trace!(
                    self,
                    &format!("{}_scope_exit", scope.name()),
                    actor,
                    Some(actor),
                    Some(action),
                    None,
                    None,
                );
                result?;
            }
            Effect::SetScopedDynamicValue {
                scope,
                ref key,
                ref value,
            } => {
                let amount = self.evaluate(actor, value)?;
                self.dynamic_scopes.set(actor, scope, key, amount)?;
                trace!(
                    self,
                    &format!("{}_dynamic_value", scope.name()),
                    actor,
                    Some(actor),
                    Some(key),
                    Some(amount),
                    None,
                );
            }
            Effect::ElementalDamage {
                scale,
                ref ratio,
                ref flat,
                element,
                attack_type,
                can_crit,
                target,
            } => {
                if attack_type == AttackType::Dot {
                    return Err("DOT damage must be scheduled by a Burn modifier".into());
                }
                if attack_type == AttackType::TrueDamage {
                    return Err(
                        "ordinary elemental damage cannot use the true damage classification"
                            .into(),
                    );
                }
                let ratio = self.evaluate(actor, ratio)?;
                let flat = self.evaluate(actor, flat)?;
                if ratio < 0.0 || flat < 0.0 {
                    return Err("negative dynamic damage coefficient".into());
                }
                let element = match element {
                    DamageElement::Fixed { element } => element,
                    DamageElement::RandomAll => {
                        #[cfg(feature = "diagnostics")]
                        if self.recorded_random.is_some() {
                            return Err(format!("recorded replay does not yet support random elements in {action:?}"));
                        }
                        Element::ALL[(uniform(&mut self.elements) * 7.0) as usize]
                    }
                };
                trace!(
                    self,
                    &format!("damage_element_{}", element.name()),
                    actor,
                    self.context_target,
                    Some(action),
                    None,
                    None,
                );
                let saved = self.damage_element.replace(element);
                let saved_attack_type = self.damage_attack_type.replace(attack_type);
                let result = self.apply_effect(
                    actor,
                    action,
                    &Effect::Damage {
                        scale,
                        ratio,
                        flat,
                        hits: 1,
                        can_crit,
                        target,
                    },
                );
                self.damage_element = saved;
                self.damage_attack_type = saved_attack_type;
                result?;
            }
            Effect::AttackFinish => {
                if self.attack_owner != Some(actor) {
                    return self.dispatch(BattleEvent::AfterAttack, Some(actor), Some(action));
                }
                let saved_recipients = self
                    .finished_attack_targets
                    .replace(self.attack_targets.clone());
                let segment = self.attack_segment_targets.as_mut().map(std::mem::take);
                let result = self.dispatch(BattleEvent::AfterAttack, Some(actor), Some(action));
                self.finished_attack_targets = saved_recipients;
                let result = result.and_then(|()| {
                    for recipient in segment.into_iter().flatten() {
                        if self.units[recipient].alive() {
                            self.dispatch_received_attack(actor.into(), recipient, action)?;
                        }
                    }
                    Ok(())
                });
                // Any unclosed listener hits belong to the callback, not the
                // attack segment that starts when the caller resumes.
                if let Some(segment) = &mut self.attack_segment_targets {
                    segment.clear();
                }
                result?;
            }
            Effect::WithAttackScope { ref effects } => {
                let saved_owner = self.attack_owner.replace(actor);
                let saved_targets = std::mem::take(&mut self.attack_targets);
                let saved_segment = self.attack_segment_targets.as_mut().map(std::mem::take);
                let saved_recipients = self.finished_attack_targets.take();
                let result = self.apply_effects(actor, action, effects);
                self.attack_owner = saved_owner;
                self.attack_targets = saved_targets;
                self.attack_segment_targets = saved_segment;
                self.finished_attack_targets = saved_recipients;
                result?;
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
                if self.attack_owner != Some(actor) {
                    return Err("attack target list does not belong to callback owner".into());
                }
                // Callbacks may add new hits or defeat a target. Keep this visit's
                // membership fixed and recheck each recipient's liveness.
                let recipients = self
                    .finished_attack_targets
                    .as_ref()
                    .unwrap_or(&self.attack_targets);
                for target in recipients.clone() {
                    if self.units[target].alive() {
                        self.apply_to_context_target(actor, action, target, effects)?;
                    }
                }
            }
            Effect::WithTargets {
                selection,
                ref effects,
            } => {
                for target in self.select_group(actor, action, selection)? {
                    if self.units[target].alive() {
                        self.apply_to_context_target(actor, action, target, effects)?;
                    }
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
                for target in self.targets(actor, action, selector)? {
                    if self.units[target].alive() {
                        self.apply_to_context_target(actor, action, target, effects)?;
                    }
                }
            }
            Effect::RetargetAttackRandom {
                ref effects,
                ref empty_effects,
            } => {
                if self.attack_owner != Some(actor) {
                    return Err("attack target list does not belong to callback owner".into());
                }
                let choices: Vec<_> = self
                    .attack_targets
                    .iter()
                    .copied()
                    .filter(|&i| self.units[i].alive())
                    .collect();
                if choices.is_empty() {
                    self.apply_effects(actor, action, empty_effects)?;
                } else {
                    let selected =
                        self.draw_target(actor, action, &choices, rng::TargetDraw::HitRetarget)?;
                    self.apply_to_context_target(actor, action, selected, effects)?;
                }
            }
            Effect::AddModifier {
                ref id,
                ref stacks,
                target,
            } => {
                let definition = self
                    .input
                    .mechanics
                    .modifier_definitions
                    .get(id)
                    .ok_or_else(|| format!("unknown modifier definition {id}"))?;
                let count = self.evaluate(actor, stacks)?;
                if count < 1.0 || count > 10_000.0 || count.fract() != 0.0 {
                    return Err("modifier stacks must be an integer in 1..10000".into());
                }
                let tracks_speed = definition.tracks_speed();
                let tracks_hp = definition.tracks_hp();
                if tracks_hp && self.event_depth > 0 && self.self_summon(target).is_some() {
                    return Err("summon axis cannot own HP limits".into());
                }
                let values = definition
                    .properties
                    .iter()
                    .filter(|p| !matches!(p.property, Property::Conversion { .. }))
                    .map(|property| {
                        let value = self.evaluate(actor, &property.value)?;
                        if matches!(
                            property.property,
                            Property::Restrict(_) | Property::Immunity(_)
                        ) && value != 1.0
                        {
                            return Err(format!(
                                "permission and immunity markers require 1 in {id}"
                            ));
                        }
                        if property.property == Property::RecoverableHpReduction
                            && !(0.0..=1.0).contains(&value)
                        {
                            return Err(format!(
                                "recoverable HP reduction in modifier {id:?} must be in [0, 1]"
                            ));
                        }
                        if property.property == Property::DamageReduction
                            && !(0.0..=1.0).contains(&value)
                        {
                            return Err(format!(
                                "damage reduction per stack in modifier {id:?} must be in [0, 1]"
                            ));
                        }
                        Ok((property.property, value))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let source = self.units[actor].spec.id;
                if definition.burn_ratio.is_some() {
                    if !definition.lifetime.as_ref().is_some_and(|life| {
                        life.event == BattleEvent::NormalTurnStartEnd
                            && life.unit == crate::modifiers::TickUnit::Owner
                            && life.ticks > 0
                    }) {
                        return Err(
                            "Burn requires a positive owner normal_turn_start_end lifetime".into(),
                        );
                    }
                    if definition.max_stacks == 0 {
                        return Err("Burn requires a positive stack cap".into());
                    }
                }
                for recipient in self.state_targets(actor, action, target)? {
                    if let Some(&rule) = self.input.mechanics.status_rules.get(id) {
                        if self.effect_modifiers(recipient, target).immune(rule.kind) {
                            trace!(
                                self,
                                "effect_immune",
                                actor,
                                Some(recipient),
                                Some(id),
                                None,
                                None
                            );
                            continue;
                        }
                        if let Some(chance) = rule.chance {
                            if !self.check_chance(
                                actor,
                                action,
                                recipient,
                                chance,
                                rule.kind == StatusKind::Control,
                            )? {
                                continue;
                            }
                        }
                    }
                    let mut contributions = values.clone();
                    if tracks_speed {
                        if self.event_depth > 0 && self.self_summon(target).is_some() {
                            return Err("summon axis speed must use a direct speed effect".into());
                        }
                        self.prepare_speed(recipient, &mut contributions)?;
                    }
                    let burn = match &definition.burn_ratio {
                        Some(ratio) => {
                            match self
                                .effect_modifiers(recipient, target)
                                .burn_snapshot(id, actor)
                            {
                                Some(snapshot) => Some(snapshot.clone()),
                                None => Some(self.capture_burn(actor, ratio)?),
                            }
                        }
                        None => None,
                    };
                    #[cfg(feature = "diagnostics")]
                    let weakness_before = self.trace.then(|| self.weakness_state(recipient));
                    let _count = self.effect_modifiers(recipient, target).apply(
                        id,
                        (actor, source),
                        count as u32,
                        definition,
                        contributions,
                        burn,
                    );
                    if tracks_hp {
                        self.units[recipient].refresh_hp_limits()?;
                    }
                    #[cfg(feature = "diagnostics")]
                    self.emit(
                        "modifier_applied",
                        self.trace_actor(
                            actor,
                            self.current_summon.filter(|_| self.event_depth > 0),
                        ),
                        Some(self.trace_actor(
                            recipient,
                            self.self_summon(target).filter(|_| self.event_depth > 0),
                        )),
                        Some(id),
                        Some(f64::from(_count)),
                        None,
                    );
                    #[cfg(feature = "diagnostics")]
                    if let Some(before) = weakness_before {
                        self.record_weakness_change(recipient, before, Some(id));
                    }
                }
            }
            Effect::RemoveModifier {
                ref id,
                from_any_source,
                target,
            } => {
                let source = self.units[actor].spec.id;
                for recipient in self.targets(actor, action, target)? {
                    #[cfg(feature = "diagnostics")]
                    let weakness_before = self.trace.then(|| self.weakness_state(recipient));
                    let _removed = self.effect_modifiers(recipient, target).remove(
                        id,
                        if from_any_source {
                            None
                        } else {
                            Some((actor, source))
                        },
                    );
                    if _removed > 0
                        && self
                            .input
                            .mechanics
                            .modifier_definitions
                            .get(id)
                            .is_some_and(|d| d.tracks_hp())
                    {
                        self.units[recipient].refresh_hp_limits()?;
                    }
                    #[cfg(feature = "diagnostics")]
                    if self.trace {
                        for _ in 0.._removed {
                            #[cfg(feature = "diagnostics")]
                            self.emit(
                                "modifier_removed",
                                self.trace_actor(
                                    actor,
                                    self.current_summon.filter(|_| self.event_depth > 0),
                                ),
                                Some(self.trace_actor(
                                    recipient,
                                    self.self_summon(target).filter(|_| self.event_depth > 0),
                                )),
                                Some(id),
                                None,
                                None,
                            );
                        }
                    }
                    #[cfg(feature = "diagnostics")]
                    if let Some(before) = weakness_before {
                        self.record_weakness_change(recipient, before, Some(id));
                    }
                }
            }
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
                for _ in 0..count as u32 {
                    self.apply_effects(actor, action, effects)?;
                }
            }
            Effect::SetDynamicValue {
                ref key,
                ref value,
                target,
            } => {
                for recipient in self.state_targets(actor, action, target)? {
                    let amount = self.evaluate(recipient, value)?;
                    self.units[recipient]
                        .dynamic_values
                        .insert(key.clone(), amount);
                    trace!(
                        self,
                        "dynamic_value",
                        actor,
                        Some(recipient),
                        Some(key),
                        Some(amount),
                        None,
                    );
                }
            }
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
                let base = finite(self.scale(actor, scale)? * ratio + flat, "base damage")?;
                self.damage_hits(actor, action, base, hits, can_crit, target)?;
            }
            Effect::ResetHpLoss { target } => {
                for recipient in self.targets(actor, action, target)? {
                    self.units[recipient].health.accumulated_hp_loss = 0.0;
                }
            }
            Effect::RestoreEventHp { fraction } => {
                let Some(Reaction::HpLoss { recipient }) = self.reaction else {
                    return Err("restore_event_hp requires HP loss or prevention event".into());
                };
                if !(fraction > 0.0 && fraction <= 1.0) {
                    return Err("restored HP fraction must be in (0, 1]".into());
                }
                let unit = &mut self.units[recipient];
                if !unit.alive() && !unit.pending_zero {
                    return Ok(());
                }
                let hp = (unit.health.max_hp * fraction)
                    .min(unit.health.recoverable_hp_cap)
                    .max(unit.hp);
                let _restored = hp - unit.hp;
                unit.hp = hp;
                unit.pending_zero = false;
                trace!(
                    self,
                    "restore_hp",
                    actor,
                    Some(recipient),
                    Some(action),
                    Some(_restored),
                    None
                );
            }
            Effect::Heal {
                scale,
                ratio,
                flat,
                target,
            } => {
                let base = finite(self.scale(actor, scale)? * ratio + flat, "base healing")?;
                self.heal_targets(actor, action, target, base)?;
            }
            Effect::DynamicHeal { ref amount, target } => {
                let base = self.evaluate(actor, amount)?;
                self.heal_targets(actor, action, target, base)?;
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
            Effect::LayeredShield {
                key,
                mode,
                ref amount,
                max_total,
                duration_turns,
                target,
            } => {
                let amount = self.evaluate(actor, amount)?;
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
                self.energy_targets(
                    actor,
                    action,
                    target,
                    base,
                    resources::ResourceOrigin::RegularEffect,
                )?;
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
            Effect::Advance { fraction, target } | Effect::AdvanceNext { fraction, target } => {
                for recipient in self.targets(actor, action, target)? {
                    let Some(axis) = self.effect_axis(recipient, target) else {
                        continue;
                    };
                    self.shift_axis(
                        actor,
                        action,
                        axis,
                        fraction,
                        matches!(effect, Effect::AdvanceNext { .. }),
                        self.self_summon(target),
                    )?;
                }
            }
            Effect::AdvanceAxes {
                fraction,
                target,
                scope,
            } => {
                for recipient in self.targets(actor, action, target)? {
                    if scope != AxisScope::Summons {
                        if let Some(axis) = self.units[recipient].axis {
                            self.shift_axis(actor, action, axis, fraction, false, None)?;
                        }
                    }
                    if scope != AxisScope::Primary {
                        for i in 0..self.summons.len() {
                            let axis = self.summons[i].axis;
                            if self.axes[axis].unit() == recipient {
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
                    self.check_enemy_spawn_axis(recipient, self.axes[axis].remaining, value)?;
                    let unit = &mut self.axes[axis];
                    if unit.summon().is_some() && (!value.is_finite() || value <= 0.0) {
                        return Err(format!(
                            "traditional summon {} needs finite positive speed",
                            unit.id
                        ));
                    }
                    if unit.summon().is_none() {
                        self.units[recipient].unmodified_speed = value;
                        self.units[recipient].modifiers.speed_dirty = true;
                    }
                    unit.speed = value;
                    #[cfg(feature = "diagnostics")]
                    self.emit(
                        "speed",
                        self.trace_actor(actor, self.self_summon(target)),
                        Some(TraceAxis(axis)),
                        Some(action),
                        Some(value),
                        None,
                    );
                }
            }
            Effect::Toughness { amount, target } => {
                self.reduce_toughness(actor, action, amount, target, None)?;
            }
            Effect::ImaginaryToughness {
                amount,
                break_damage,
                target,
            } => {
                if !amount.is_finite() || amount < 0.0 {
                    return Err("imaginary toughness damage must be finite and non-negative".into());
                }
                self.reduce_toughness(actor, action, amount, target, Some(break_damage))?;
            }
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
                                Some(i) => std::slice::from_ref(self.summons[i.0].action),
                                None => self.units[recipient].spec.actions,
                            }
                            .iter()
                            .position(|a| &a.id == id)
                            .ok_or_else(|| format!("unknown requested action {id}"))
                        })
                        .transpose()?;
                    self.enqueue(Pending {
                        summon,
                        actor: recipient,
                        kind,
                        action: selected,
                        primary_enemy: None,
                        is_counter: false,
                    })?;
                }
            }
            Effect::RequestCounter {
                action: ref requested_action,
            } => {
                let attacker = match self.reaction {
                    Some(Reaction::Received { recipient, source }) if recipient == actor => source,
                    _ => {
                        return Err(
                            "request_counter requires the recipient's after_being_attacked event"
                                .into(),
                        )
                    }
                };
                let Source::Unit(attacker) = attacker else {
                    return Ok(());
                };
                let selected = self.units[actor]
                    .spec
                    .actions
                    .iter()
                    .position(|action| {
                        action.kind == ActionKind::FollowUp && action.id == *requested_action
                    })
                    .ok_or_else(|| format!("unknown counter follow-up {requested_action:?}"))?;
                if self
                    .primary_enemy_candidates(actor, selected)?
                    .any(|(candidate, _)| candidate == attacker)
                {
                    self.enqueue(Pending {
                        summon: None,
                        actor,
                        kind: RequestKind::FollowUp,
                        action: Some(selected),
                        primary_enemy: Some(attacker),
                        is_counter: true,
                    })?;
                }
            }
            Effect::RequestDeathRattle {
                action: ref requested_action,
            } => match self.reaction {
                Some(Reaction::DeathRattle { recipient, source }) if recipient == actor => {
                    if let Source::Unit(unit) = source {
                        self.enqueue_death_rattle(actor, unit, requested_action)?;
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
                    )
                }
            },
        }
        Ok(())
    }

    /// 扣除韧性，只有当活着的目标韧性从正数降到零时产生击破。
    fn reduce_toughness(
        &mut self,
        actor: usize,
        action: &str,
        amount: f64,
        target: Target,
        imaginary: Option<ImaginaryBreakDamage>,
    ) -> Result<(), String> {
        for recipient in self.targets(actor, action, target)? {
            if !self.units[recipient].alive() {
                continue;
            }
            let before = self.units[recipient].toughness;
            let break_input = if let Some(profile) = imaginary {
                let id = self.units[recipient].spec.id;
                let max = self.input.mechanics.max_toughness.get(id).copied();
                if !before.is_finite() || before < 0.0 {
                    return Err(format!(
                        "imaginary break target {id} current toughness must be finite and non-negative"
                    ));
                }
                if let Some(max) = max {
                    if !max.is_finite() || max <= 0.0 {
                        return Err(format!(
                            "imaginary break target {id} max_toughness must be finite and positive"
                        ));
                    }
                    if before > max {
                        return Err(format!(
                            "imaginary break target {id} current toughness {before} exceeds max_toughness {max}"
                        ));
                    }
                }
                Some((profile, max))
            } else {
                None
            };
            let after = (before - amount).max(0.0);
            if !(before > 0.0 && after == 0.0) {
                self.units[recipient].toughness = after;
                continue;
            }

            let damage = break_input
                .map(|(profile, max)| {
                    let id = self.units[recipient].spec.id;
                    let max = max.ok_or_else(|| {
                        format!("missing max_toughness for imaginary break target {id}")
                    })?;
                    self.imaginary_break_amount(actor, recipient, action, max, profile)
                })
                .transpose()?;
            let revivals_left = self.units[recipient].revivals_left;
            self.units[recipient].toughness = after;
            self.units[recipient].toughness_broken = true;
            trace!(
                self,
                "break",
                actor,
                Some(recipient),
                Some(action),
                None,
                None
            );
            let mut context = EventContext {
                source: Some(actor.into()),
                target: Some(recipient),
                change: EventResult::None,
            };
            self.dispatch_event(
                BattleEvent::Break,
                Some(recipient.into()),
                Some(action),
                None,
                context,
            )?;
            // Break listeners can kill the target or end its current life by reviving it.
            if let Some(amount) = damage.filter(|_| {
                self.units[recipient].alive()
                    && self.units[recipient].revivals_left == revivals_left
            }) {
                let (report, broken) = self.apply_damage(
                    HitKind::Break,
                    actor.into(),
                    recipient,
                    action,
                    DamageResult::plain(amount),
                )?;
                context.change = EventResult::Damage(report);
                self.settle_hp_loss(recipient, context, action, &broken)?;
            }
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
